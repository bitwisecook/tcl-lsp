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

//! Current-source selection for OO body grammars.

pub use tcl_ide_model::oo_body::*;

/// Current selected source grammar from the shared original body inventory.
/// Standalone root authoring, ordinary script positions and unavailable nested
/// traversal remain different purposes; no rendered head reselects a handler.
pub(crate) fn definition_grammar_from_analysis(
    source: &str,
    analysis: &tcl_compiler::analyser::AnalysisResult,
    offset: u32,
) -> crate::source_structure::SourceDefinitionGrammar {
    crate::source_structure::SourceStructure::definition_grammar_at(source, analysis, offset)
}
