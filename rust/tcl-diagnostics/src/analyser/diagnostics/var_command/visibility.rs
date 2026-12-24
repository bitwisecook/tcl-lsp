// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! W308 for a method that exists but is not callable from the site — an
//! unexported method through the object's command, or a Tcl 9 `private`
//! method outside its declaring class (#2604).
//!
//! tclsh 8.6.18 / 9.0.4, for `oo::class create C { method Hidden {} {} }`:
//!
//! ```text
//! [C new] Hidden     ->  unknown method "Hidden": must be destroy
//! ```
//!
//! and on 9.0.4, for `oo::class create A { private method p {} {} }` with
//! `B superclass A`, `my p` in a method of `B` fails the same way while
//! `my p` in a method of `A` runs.
//!
//! Which implementation a dispatch reaches, export state included, is
//! answered by [`ClassHierarchy::dispatch_provider`] — the walk go-to-
//! definition, hover and references use — so the diagnostic and navigation
//! cannot disagree.

use crate::analyser::class_hierarchy::ClassHierarchy;
use crate::analyser::state::Analyser;
use tcl_model::class_members::MemberSide;
use tcl_registry::definer::{DeclaredMemberVisibility, MethodReach};

/// Why a method some class on the receiver's MRO declares is still not
/// callable from the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum HiddenMethod {
    /// Declared, but not exported on the branch the object's command
    /// reaches it through (a name not matching `[a-z]*`, or `unexport`).
    Unexported { class: String },
    /// A Tcl 9 `private` member, reachable only from its own class.
    Private { class: String },
}

impl HiddenMethod {
    /// The message a W308 for this method carries.
    pub(super) fn message(&self, method: &str) -> String {
        match self {
            Self::Unexported { class } => format!(
                "Method '{method}' of class '{class}' is not exported; call it via 'my' or export it"
            ),
            Self::Private { class } => {
                format!("Method '{method}' is private to class '{class}' and not callable here")
            }
        }
    }
}

impl Analyser {
    /// `Some` when `class_q`'s MRO declares `method` on `side` but no
    /// declaration is callable through a dispatch of this `reach` — `None`
    /// when it is callable, or declared nowhere (an ordinary unknown
    /// method, which the caller judges).
    pub(super) fn hidden_method(
        &self,
        class_q: &str,
        method: &str,
        hierarchy: &ClassHierarchy,
        reach: MethodReach,
        side: MemberSide,
    ) -> Option<HiddenMethod> {
        let external = reach == MethodReach::ObjectCommand;
        if hierarchy
            .dispatch_provider(class_q, method, external, side)
            .is_some()
        {
            return None;
        }
        let (provider, md) = hierarchy
            .mro_or_self(class_q)
            .into_iter()
            .find_map(|ancestor| {
                let cd = self.result.all_classes.get(&ancestor)?;
                let md = match side {
                    MemberSide::Instance => cd.methods.get(method),
                    MemberSide::ClassObject => cd
                        .class_methods
                        .get(method)
                        .filter(|md| ancestor == class_q || !md.is_self_method),
                }?;
                Some((ancestor, md.visibility.clone()))
            })?;
        Some(if md == DeclaredMemberVisibility::Private.as_str() {
            HiddenMethod::Private { class: provider }
        } else {
            HiddenMethod::Unexported { class: provider }
        })
    }
}
