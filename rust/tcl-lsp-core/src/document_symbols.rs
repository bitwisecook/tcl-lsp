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

//! Standalone outline compatibility for current analysis hosts.

use tcl_compiler::analyser::Analyser;

pub use tcl_ide_symbols::document_symbols::{
    DocumentSymbol, LineRange, SymbolKind, declaration_symbols, declaration_symbols_from_analysis,
    document_symbols_from_analysis,
};

/// Compute document symbols for a Tcl source document.
///
/// Runs the Rust analyser internally and walks its scope tree.
#[must_use]
pub fn document_symbols(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<DocumentSymbol> {
    if source.is_empty() {
        return Vec::new();
    }

    let mut analyser = Analyser::new();
    let analysis = analyser.analyse(source, dialect.name);
    document_symbols_from_analysis(source, &analysis)
}
