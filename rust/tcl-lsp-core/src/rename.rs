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

//! Compatibility entry points for host-backed rename.

use tcl_compiler::analyser::AnalysisResult;
use tcl_ide_edit::rename as edit;
use tcl_ide_edit::rename::RenameAnalysis;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;

use crate::definition::CallResolution;
use crate::rename_safety::RenameRefusal;

pub use edit::{
    PrepareRename, TextEdit, WorkspaceTextEdit, cross_document_symbol_edits,
    inherited_method_spans_in_document, is_builtin_command_name, is_safe_symbol_name,
    method_rename_target, method_spans_in_document, method_target_with_access,
    method_target_with_access_in_workspace, original_word_prepare_at, prepare_rename,
    prepare_rename_in_program, prepare_rename_refusal, untargeted_member_rename_target,
    word_prepare_at, workspace_symbol_rename_edits,
};

pub(crate) fn analyse_rename_source(source: &str, input: &ResolvedAnalysisInput) -> AnalysisResult {
    crate::standalone_analysis::analyse_with_input(source, input.clone(), false)
}

fn rename_analysis(current: &AnalysisResult) -> RenameAnalysis<'_> {
    RenameAnalysis {
        current,
        analyse: &analyse_rename_source,
    }
}

/// Host-backed form of [`edit::rename`].
#[must_use]
pub fn rename(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    line: u32,
    character: u32,
    new_name: &str,
    analysis: &AnalysisResult,
    registry: Option<FactView<'_>>,
) -> Vec<TextEdit> {
    edit::rename(
        source,
        dialect,
        line,
        character,
        new_name,
        rename_analysis(analysis),
        registry,
    )
}

/// Host-backed form of [`edit::rename_outcome`].
///
/// # Errors
/// Returns the edit provider's refusal for unsafe or inapplicable requests.
pub fn rename_outcome(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    line: u32,
    character: u32,
    new_name: &str,
    analysis: &AnalysisResult,
    registry: Option<FactView<'_>>,
) -> tcl_core_types::EditorOutcome<Vec<TextEdit>, crate::definition::LspRange> {
    edit::rename_outcome(
        source,
        dialect,
        line,
        character,
        new_name,
        rename_analysis(analysis),
        registry,
    )
}

/// Host-backed form of [`edit::rename_with_diagnosis`].
///
/// # Errors
/// Returns the edit provider's refusal for an unsafe rename.
pub fn rename_with_diagnosis(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    line: u32,
    character: u32,
    new_name: &str,
    analysis: &AnalysisResult,
    registry: Option<FactView<'_>>,
) -> Result<Vec<TextEdit>, RenameRefusal> {
    edit::rename_with_diagnosis(
        source,
        dialect,
        line,
        character,
        new_name,
        rename_analysis(analysis),
        registry,
    )
}

/// Host-backed form of [`edit::rename_in_program`].
///
/// # Errors
/// Returns the edit provider's refusal for an unsafe rename.
pub fn rename_in_program(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    line: u32,
    character: u32,
    new_name: &str,
    analysis: &AnalysisResult,
    resolution: CallResolution<'_>,
) -> Result<Vec<TextEdit>, RenameRefusal> {
    edit::rename_in_program(
        source,
        dialect,
        line,
        character,
        new_name,
        rename_analysis(analysis),
        resolution,
    )
}

/// Host-backed form of [`edit::namespace_variable_rename_edits`].
#[must_use]
pub fn namespace_variable_rename_edits(
    source: &str,
    analysis: &AnalysisResult,
    cell: &str,
    new_name: &str,
) -> Vec<TextEdit> {
    edit::namespace_variable_rename_edits(source, rename_analysis(analysis), cell, new_name)
}

/// Host-backed form of [`edit::conditional_variable_rename_with_diagnosis`].
///
/// # Errors
/// Returns the edit provider's refusal for an unprovable conditional proposal.
pub fn conditional_variable_rename_with_diagnosis(
    source: &str,
    line: u32,
    character: u32,
    new_name: &str,
    analysis: &AnalysisResult,
) -> Result<crate::variable_symbol::ConditionalVariableRenameEdits, RenameRefusal> {
    edit::conditional_variable_rename_with_diagnosis(
        source,
        line,
        character,
        new_name,
        rename_analysis(analysis),
    )
}

/// Host-backed form of [`edit::prepare_conditional_variable_rename`].
#[must_use]
pub fn prepare_conditional_variable_rename(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Option<PrepareRename> {
    edit::prepare_conditional_variable_rename(source, line, character, rename_analysis(analysis))
}
