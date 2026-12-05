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

//! Counted original class metadata: the initial-body method inventory a
//! counted class retains beside its `ClassDef`.

use tcl_model::class_members::MemberSide;

/// A method declaration written in a counted class's initial source body.
/// This is syntax inventory, not method installation, availability or dispatch.
/// Consumers must rejoin its enclosing class body to the current source and
/// context; a cloned declaration alone cannot establish that correspondence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalCountedBodyMethod {
    pub(in super::super) name: tcl_names::word::SignatureSourceNameKey,
    pub(in super::super) worker_word: tcl_lexer::NativeWord,
    pub(in super::super) site: tcl_names::command::CommandAllocationSite,
    pub(in super::super) side: MemberSide,
    pub(in super::super) parameters: Option<tcl_lexer::NativeWord>,
    pub(in super::super) body: Option<tcl_lexer::NativeWord>,
}

impl OriginalCountedBodyMethod {
    /// Exact original static naming units.
    #[must_use]
    pub const fn original_name_input(&self) -> &tcl_names::word::SignatureSourceNameKey {
        &self.name
    }
    /// Actual original naming operand, never an edit recipe for a derived value.
    #[must_use]
    pub const fn original_word(&self) -> &tcl_lexer::NativeWord {
        &self.worker_word
    }
    /// Whole original declaring command site.
    #[must_use]
    pub const fn site(&self) -> &tcl_names::command::CommandAllocationSite {
        &self.site
    }
    /// Source declaration side selected by the definition grammar.
    #[must_use]
    pub const fn side(&self) -> MemberSide {
        self.side
    }
    /// Original parameter-list role, without parameter binding authority.
    #[must_use]
    pub const fn parameters_word(&self) -> Option<&tcl_lexer::NativeWord> {
        self.parameters.as_ref()
    }
    /// Original script-body role, without entry or execution authority.
    #[must_use]
    pub const fn body_word(&self) -> Option<&tcl_lexer::NativeWord> {
        self.body.as_ref()
    }
}

/// Counted original class metadata with no reporting-name projection.
/// This source-only receipt establishes neither runtime installation nor member coverage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalCountedClass {
    pub(in super::super) body:
        std::sync::Arc<tcl_binding::registry_invocation::OriginalSourceScriptBody>,
    pub(in super::super) initial_methods: Option<Vec<OriginalCountedBodyMethod>>,
}

impl OriginalCountedClass {
    /// Authenticated original definition body; no entry is implied.
    #[must_use]
    pub fn body(&self) -> &tcl_binding::registry_invocation::OriginalSourceScriptBody {
        &self.body
    }
    /// Declarations in the initial written body only. Neither absence nor current members follow.
    #[must_use]
    pub fn initial_method_declarations(&self) -> Option<&[OriginalCountedBodyMethod]> {
        self.initial_methods.as_deref()
    }
}
