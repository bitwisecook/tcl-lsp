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

//! Shared call-resolution inputs for document and workspace queries.

use crate::namespace_import::NamespaceExportOracle;

/// Common URI for points in a document-only query. Sharing the key lets
/// [`crate::source_graph::RunOrder`] apply the single-document order.
pub const IN_DOCUMENT_URI: &str = "";

/// Whole-program export knowledge, paired with the URI of the document being
/// resolved.
///
/// The two travel together because neither is usable alone: the oracle ranks
/// the workspace's `namespace export` events against the *importing* statement,
/// and that statement is a byte offset in a named document. Handed the wrong
/// URI — or the placeholder one the document-only tier uses — an export
/// written **after** the import in this very file becomes unrankable, which
/// [`crate::namespace_import::exported_at_import_site`] reads as "in effect",
/// silently reversing the per-import-site export rule. Pairing them
/// structurally makes that unrepresentable.
#[derive(Clone, Copy)]
pub struct ProgramExports<'a> {
    /// The document being resolved, spelled as the workspace index knows it.
    pub uri: &'a str,
    /// The workspace's export-record oracle.
    pub oracle: &'a dyn NamespaceExportOracle,
}

/// Request-local compatibility context for resolving a call.
/// The optional Registry protects builtin bindings. Without a program export
/// oracle, in-document export records decide; absence is evidence only when
/// this document records an export for that namespace.
#[derive(Clone, Copy, Default)]
pub struct CallResolution<'a> {
    /// The dialect's command registry, when the caller has one.
    pub registry: Option<tcl_registry::facts::FactView<'a>>,
    /// Whole-program export knowledge, when the caller has a workspace index.
    pub program: Option<ProgramExports<'a>>,
}

impl<'a> CallResolution<'a> {
    /// The document-only context: no registry, no oracle.
    #[must_use]
    pub const fn document_only() -> Self {
        Self {
            registry: None,
            program: None,
        }
    }

    /// This context with `registry` installed — how the providers add the
    /// builtin gate to whatever whole-program view their caller handed them.
    #[must_use]
    pub const fn with_registry(self, registry: tcl_registry::facts::FactView<'a>) -> Self {
        Self {
            registry: Some(registry),
            ..self
        }
    }

    /// This context with whole-program export knowledge installed.
    #[must_use]
    pub const fn in_program(self, program: ProgramExports<'a>) -> Self {
        Self {
            program: Some(program),
            ..self
        }
    }

    /// The URI to stamp on this document's own run points — the real one when
    /// a workspace view is attached, else the placeholder
    /// [`IN_DOCUMENT_URI`].
    #[must_use]
    pub const fn uri(self) -> &'a str {
        match self.program {
            Some(p) => p.uri,
            None => IN_DOCUMENT_URI,
        }
    }
}
