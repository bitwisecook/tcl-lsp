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

//! Receivers known by declaration when the command table issues no receipt.
//!
//! A class body the table cannot close (a `self method`, a mixin, a
//! `private` member) leaves every later use of the class unproved, though
//! the document says plainly which class it is. These answers are weaker
//! than a receipt, so any other claim on the name abstains.

use crate::analyser::state::Analyser;
use rustc_hash::FxHashMap;
use tcl_registry::definer::DefinerFamily;

/// Where this document calls the `TclOO` classes it declares.
#[derive(Default)]
pub(super) struct DeclaredClasses {
    called_at: FxHashMap<u32, String>,
    destroyed_at: FxHashMap<String, u32>,
}

impl DeclaredClasses {
    /// The class the command written at `off` names.
    pub(super) fn called_at(&self, off: u32) -> Option<&str> {
        self.called_at.get(&off).map(String::as_str)
    }
}

impl Analyser {
    pub(super) fn declared_classes(&self) -> DeclaredClasses {
        let mut declared = DeclaredClasses::default();
        if self.result.all_classes.is_empty() {
            return declared;
        }
        for invocation in &self.result.command_invocations {
            let Some(class_q) = invocation
                .resolved_qualified_name
                .as_ref()
                .filter(|name| self.result.all_classes.contains_key(*name))
            else {
                continue;
            };
            let off = invocation.range.start();
            let destroys = self
                .head_identities
                .invocation_at_source("", off)
                .original_recorded_command()
                .is_some_and(|(command, _)| {
                    command.texts.get(1).is_some_and(|method| {
                        self.registry
                            .as_deref()
                            .is_some_and(|registry| registry.is_destructive_object_method(method))
                    })
                });
            if destroys {
                declared
                    .destroyed_at
                    .entry(class_q.clone())
                    .and_modify(|first| *first = off.min(*first))
                    .or_insert(off);
            }
            declared.called_at.insert(off, class_q.clone());
        }
        declared
    }

    /// `class_q` when it is a `TclOO` class this document declares before
    /// `off` (or `off` runs later, inside a body) and nothing in the
    /// document rebinds the name or has destroyed the class by then.
    pub(super) fn declared_class_at(
        &self,
        declared: &DeclaredClasses,
        class_q: &str,
        off: u32,
    ) -> Option<&str> {
        let (class_q, class) = self.result.all_classes.get_key_value(class_q)?;
        let in_body = self.result.offset_is_inside_any_definition_body(off);
        ((in_body || class.name_span.start() < off)
            && declared
                .destroyed_at
                .get(class_q)
                .is_none_or(|destroyed| !in_body && off < *destroyed)
            && self
                .class_definer_grammar(class_q)
                .is_some_and(|grammar| grammar.family == DefinerFamily::TclOo)
            && !self.command_name_disturbed(class_q)
            && !self.site_in_child_interp(off))
        .then_some(class_q)
    }

    /// Whether this document renames, aliases, deletes or defines a proc
    /// over the command `name` anywhere.
    fn command_name_disturbed(&self, name: &str) -> bool {
        let bare = name.trim_start_matches("::");
        let qualified = format!("::{bare}");
        [bare, qualified.as_str()].iter().any(|name| {
            self.command_aliases.contains_key(*name)
                || self.renamed_commands.contains_key(*name)
                || self.renamed_commands.values().any(|old| old == *name)
                || self.deleted_commands.contains_key(*name)
                || self.result.all_procs.contains_key(*name)
        })
    }
}
