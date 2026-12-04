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

//! Compatibility entry points for Tcl refactorings.

pub use tcl_ide_edit::refactor::equality_source;
pub use tcl_ide_edit::refactor::source_subject::{
    OriginalExactCaseSource, OriginalExactSwitchSource, OriginalScalarVariableSubject,
    ScalarVariableSourceSyntax, original_exact_case_source_at_analysis,
    original_exact_switch_source_at_analysis, scalar_variable_source_syntax,
};
pub use tcl_ide_edit::refactor::{
    DataGroupDefinition, RefactorEdit, Refactoring, brace_expr, data_group_tcl, extract_proc,
    extract_to_datagroup, extract_to_datagroup_from_if, extract_to_datagroup_from_switch,
    extract_to_datagroup_with_analysis, extract_variable, if_to_switch, inline_proc,
    inline_proc_in_program, inline_variable, line_indent, parenthesise_expression, reindent_body,
    remove_redundant_parens, switch_to_dict,
};
pub use tcl_ide_model::source_command::{find_command_at, find_original_command_at, walk_commands};

/// Source-bound rename continuation for a generated procedure.
#[must_use]
pub fn extract_proc_rename_command_for_analysis(
    refactoring: &Refactoring,
    source: &str,
    analysis: &tcl_compiler::analyser::AnalysisResult,
) -> Option<tcl_ide_edit::ActionCommand> {
    tcl_ide_edit::refactor::extract_proc_rename_command_for_analysis(
        refactoring,
        source,
        analysis,
        |after, input| {
            tcl_compiler::analyser::Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(after, "tcl")
        },
    )
}
