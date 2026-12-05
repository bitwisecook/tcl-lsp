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
//! Lexical scope records: the scope kinds, the variables a scope declares
//! and the lightweight named definitions registry symbol-definers introduce.

use tcl_lexer::Span;

use crate::receipts::Receipts;

/// Lexical scope kind — the scope kinds the analyser ever creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScopeKind {
    /// The top-level ``::`` global scope.
    Global,
    /// A ``namespace eval`` scope.
    Namespace,
    /// A ``proc`` body scope.
    Proc,
    /// An ``uplevel #0 { … }`` body scope.  The script runs in the
    /// global frame, so this scope's locals belong to a global-rooted
    /// frame rather than the enclosing proc — completion / definition
    /// see globals + this scope's locals, not the proc's locals.
    Uplevel,
    /// A `TclOO` `method` / `constructor` / `destructor` body scope.
    /// Like [`Self::Proc`] but the body runs as an object method: its
    /// formal parameters and the class's instance ``variable``s are
    /// pre-bound, and ``$self`` / ``my`` self-dispatch is recognised.
    Method,
}

impl ScopeKind {
    /// Stable lower-case wire form (`"global"`, `"namespace"`,
    /// `"proc"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Namespace => "namespace",
            Self::Proc => "proc",
            Self::Uplevel => "uplevel",
            Self::Method => "method",
        }
    }
}

/// Variable definition record.
///
/// Populated by the analyser every time it
/// processes a ``set`` / ``variable`` / ``upvar`` / loop binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarDef {
    /// Variable name (no leading ``$``).
    pub name: String,
    /// Source span of the defining occurrence.
    pub definition_span: Span,
    /// Spans of every read site that resolves to this definition.
    pub references: Vec<Span>,
    /// True when an unused-var warning should still fire even if
    /// the var is exported via a known mechanism (e.g. ``upvar``).
    pub warn_if_unused: bool,
    /// Array element indices observed for this variable (`set arr(name) …`
    /// / `$arr(name)`).  Used by completion to offer `$arr(name)`.
    pub array_indices: std::collections::BTreeSet<String>,
    /// For a local that aliases a namespace/global cell (`global v`,
    /// `variable v`, `namespace upvar ns v local`), the qualified name of that
    /// cell (`::v`, `::ns::v`, …).  Every alias of the same cell — across
    /// procs, and the namespace-level declaration itself — carries the same
    /// target, so Find-References / Rename can unify them into one variable
    /// (the analyser analogue of Tcl's `VAR_LINK`).  `None` for an ordinary
    /// local or a directly-defined variable.
    pub link_target: Option<String>,
    /// Span of the source word that **names** [`Self::link_target`] — the
    /// word a rename of that cell must rewrite.
    ///
    /// For `variable v` and `global ::ns::v` this is the declaration word
    /// itself, so it equals [`Self::definition_span`]: the local alias name
    /// *is* the cell's (tail) name, and renaming the cell renames the local
    /// spelling with it.
    ///
    /// For `namespace upvar ::ns v local` and `upvar #0 ::ns::v local` it is
    /// a **different** word from the declaration: the cell is named by
    /// `otherVar` (`v` / `::ns::v`), while `local` is an independent local
    /// spelling that the cell's name does not determine.  Renaming the cell
    /// must rewrite `otherVar` and leave `local` alone — rewriting `local`
    /// instead re-points the alias at a cell that no longer exists (tclsh
    /// 9.0.4 / 8.6.16 alike: `can't read "total": no such variable`).
    ///
    /// `None` whenever [`Self::link_target`] is `None`.
    pub link_target_span: Option<Span>,
}

impl VarDef {
    /// Record `span` as a read site, ignoring a span already present.
    ///
    /// A byte span is one source location, so the same location can never be
    /// two reads of the same cell: a repeat means two recorders saw the same
    /// word.  That is expected now that the registry `VarRead` role records
    /// name words generically *and* a handful of commands still
    /// record their own read through a dedicated handler (`set`'s one-argument
    /// form).  Deduping at the sink keeps both recorders honest instead of
    /// making one of them conditional on the other.
    pub fn push_reference(&mut self, span: Span) {
        if !self.references.contains(&span) {
            self.references.push(span);
        }
    }
}

/// A lightweight *named definition* introduced by a registry
/// symbol-definer command (a `tcltest::test NAME …` case, …).
///
/// Unlike [`ProcDef`](crate::procedure::ProcDef) / [`ClassDef`](crate::class_def::ClassDef) these carry no parameter list or member
/// table — just enough to list the name in the document / workspace outline and
/// jump to it.  The analyser records one per call to a command whose registry
/// spec declares a [`tcl_registry::SymbolDef`]; the argument index and category
/// come from that descriptor, so no command name is hardcoded here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinedSymbol<R: Receipts> {
    /// Independently produced original name under positioned Registry advice.
    /// None belongs only to explicitly logical declaration reporting; this is
    /// neither a command publication nor an editable computed name.
    pub original_name_input: Option<R::NameInput>,
    /// Definition name as resolved (constant-propagated from the name
    /// argument).  For a test this is the test-case label (`foo-1.1`).
    pub name: String,
    /// Fully-qualified name with leading ``::`` (the enclosing namespace
    /// applied), for workspace-symbol container grouping.
    pub qualified_name: String,
    /// The outline category, straight from the registry descriptor.
    pub kind: tcl_registry::DefinedSymbolKind,
    /// Source span of the name argument's token — the outline selection range.
    pub name_span: Span,
    /// Source span covering the whole call (name token through the last
    /// argument), used as the outline entry's fold range.
    pub full_span: Span,
    /// Short description harvested from the descriptor's detail argument when
    /// it resolves to a constant, else `None`.
    pub detail: Option<String>,
}
