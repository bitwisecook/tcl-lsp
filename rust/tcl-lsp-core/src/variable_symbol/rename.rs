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

//! Host-backed compatibility entry points for variable rename.

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSymbol;
use tcl_ide_model::positions::TextEdit;
use tcl_model::input::ResolvedAnalysisInput;

use crate::rename_safety::RenameRefusal;
pub use tcl_ide_edit::variable_rename::ConditionalVariableRenameEdits;

fn analyse_rename_source(source: &str, input: &ResolvedAnalysisInput) -> AnalysisResult {
    crate::standalone_analysis::analyse_with_input(source, input.clone(), false)
}

/// Plan all source edits for the selected original variable under its retained input.
///
/// # Errors
/// Returns the edit provider's source, coverage or collision refusal.
pub fn original_variable_rename_edits(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    new_tail: &str,
) -> Result<Vec<TextEdit>, RenameRefusal> {
    tcl_ide_edit::variable_rename::original_variable_rename_edits(
        source,
        analysis,
        symbol,
        new_tail,
        &analyse_rename_source,
    )
}

/// Plan conditional source edits and check the complete regenerated source.
///
/// # Errors
/// Returns the edit provider's source, coverage or collision refusal.
pub fn conditional_variable_rename_edits(
    source: &str,
    analysis: &AnalysisResult,
    symbol: &SignatureSourceVariableSymbol,
    new_tail: &str,
) -> Result<ConditionalVariableRenameEdits, RenameRefusal> {
    tcl_ide_edit::variable_rename::conditional_variable_rename_edits(
        source,
        analysis,
        symbol,
        new_tail,
        &analyse_rename_source,
    )
}
