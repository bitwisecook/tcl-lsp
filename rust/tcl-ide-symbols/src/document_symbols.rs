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

//! Document outline values shared by Tcl and domain adapters.

/// LSP `SymbolKind` values used by the document-symbol provider.
///
/// The wire form ([`Self::as_str`]) is the LSP enum's identifier
/// (`"Function"`, `"Method"`, …) rather than its numeric value: the
/// string is easier to read in dumps and tests than `12`, and it is
/// mapped to the numeric value on the way out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    /// `proc` definition.
    Function,
    /// `method` / `classmethod` / destructor inside a class.
    Method,
    /// `oo::class create` / `oo::define` definition.
    Class,
    /// `property` declaration in an OO class.
    Property,
    /// `constructor` inside a class.
    Constructor,
    /// `namespace eval` body.
    Namespace,
    /// Top-level `set` / `variable` definition at global / namespace
    /// scope.
    Variable,
    /// A named definition from a registry symbol-definer command — a
    /// `tcltest::test` case.  Surfaced with the LSP
    /// `Function` wire kind: an editor has no dedicated "test" kind, and a
    /// named, runnable unit reads naturally as function-like in the outline
    /// (matching how other language servers list test definitions).
    Test,
    /// A named `tcltest::testConstraint` — a boolean test condition.  Surfaced
    /// as the LSP `Constant` kind (a named, immutable condition).
    Constant,
    /// A named `tcltest::customMatch` mode — a custom result-comparison
    /// strategy.  Surfaced as the LSP `Operator` kind.
    Operator,
    /// A BIG-IP tmsh module folder (`ltm`, `net`, `sys`, …) — the
    /// top level of the BIG-IP config outline.
    Module,
    /// An event handler bound by a registry event-handler command — a
    /// `when EVENT { … }` block in an iRule.  Surfaced with the LSP `Event`
    /// wire kind, which editors render with their event glyph.
    Event,
}

impl SymbolKind {
    /// Identifier name of the LSP `SymbolKind` enum member.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            // A test case has no dedicated editor kind; it shares the
            // `Function` wire form (see the `Test` variant docs).
            Self::Function | Self::Test => "Function",
            Self::Method => "Method",
            Self::Class => "Class",
            Self::Property => "Property",
            Self::Constructor => "Constructor",
            Self::Namespace => "Namespace",
            Self::Variable => "Variable",
            Self::Constant => "Constant",
            Self::Operator => "Operator",
            Self::Module => "Module",
            Self::Event => "Event",
        }
    }
}

impl From<tcl_registry::DefinedSymbolKind> for SymbolKind {
    /// Map a registry outline category to the LSP symbol kind the provider
    /// emits.  Centralises the "which editor kind" decision on the provider
    /// side of the wire contract, keeping the registry LSP-agnostic.
    fn from(kind: tcl_registry::DefinedSymbolKind) -> Self {
        match kind {
            tcl_registry::DefinedSymbolKind::Test => Self::Test,
            tcl_registry::DefinedSymbolKind::Constraint => Self::Constant,
            tcl_registry::DefinedSymbolKind::Matcher => Self::Operator,
            tcl_registry::DefinedSymbolKind::Event => Self::Event,
        }
    }
}

/// Line-and-character range as the LSP wire shape expects.
///
/// `start` and `end` are byte-column positions; both are
/// 0-based and the range is half-open (`end` is exclusive),
/// matching the LSP `Range` contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRange {
    /// Line of the start position (0-based).
    pub start_line: u32,
    /// Byte column of the start position on `start_line` (0-based).
    pub start_character: u32,
    /// Line of the end position (0-based).
    pub end_line: u32,
    /// Byte column of the end position on `end_line` (0-based, with
    /// the overall end position exclusive — `(end_line,
    /// end_character)` is the first position *after* the range).
    pub end_character: u32,
}

/// One node in the document-symbol tree.
///
/// A labelled, ranged outline entry that may carry nested children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentSymbol {
    /// Display name (proc / class / namespace / property name).
    pub name: String,
    /// Optional one-line detail (parameter list, metaclass, …).
    /// `None` when there is no detail to show.
    pub detail: Option<String>,
    /// LSP symbol kind.
    pub kind: SymbolKind,
    /// Outer range of the symbol — the merged span over name +
    /// body.  Used by editors for click-to-fold.
    pub range: LineRange,
    /// Selection range — the name token, used for the
    /// breadcrumb / outline highlight.
    pub selection_range: LineRange,
    /// Nested symbols (proc-local definitions, class members,
    /// nested namespaces).  Empty when there are none.
    pub children: Vec<DocumentSymbol>,
}
