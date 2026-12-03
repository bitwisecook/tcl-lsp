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

//! Standalone selection range compatibility for the current analysis hosts.

use tcl_compiler::analyser::AnalysisResult;

pub use tcl_ide_symbols::selection_range::SelectionRange;

/// Compute the selection-range chain for a position.
///
/// The returned vector lists every link in the chain ordered
/// innermost first.  Parent links are wired so each child's
/// `parent_index` points to the next outward link in the
/// chain.  The server is responsible for materialising the
/// recursive `ls_types::SelectionRange` tree from
/// this flat representation.
///
/// Chain order (each link strictly contains the next):
///
/// 1. Word at cursor — when the cursor sits on an identifier.
/// 2. Segmented command — when distinct from the enclosing line.
/// 3. Enclosing line.
/// 4. Enclosing proc / class bodies — one link per containing
///    body, innermost first.  Only present when `analysis`
///    is `Some`.
/// 5. Entire document.
#[must_use]
pub fn selection_range(
    source: &str,
    line: u32,
    character: u32,
    analysis: Option<&AnalysisResult>,
) -> Vec<SelectionRange> {
    selection_range_for_dialect(
        source,
        line,
        character,
        analysis,
        analysis
            .and_then(AnalysisResult::resolved_profile)
            .unwrap_or_else(|| crate::profile_for_dialect("tcl9.0")),
    )
}

/// Compute selection ranges using the supplied analysis, or analyse a
/// standalone document under its selected dialect first.
#[must_use]
pub fn selection_range_for_dialect(
    source: &str,
    line: u32,
    character: u32,
    analysis: Option<&AnalysisResult>,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<SelectionRange> {
    let owned_analysis = analysis.is_none().then(|| {
        crate::standalone_analysis::analyse_document(
            source,
            dialect,
            crate::registry_for_dialect_profile(dialect).facts(),
            tcl_lexer::LexerConfig::for_profile(Some(dialect)),
        )
    });
    tcl_ide_symbols::selection_range::selection_range_for_dialect(
        source,
        line,
        character,
        analysis.or(owned_analysis.as_ref()),
        dialect,
    )
}
