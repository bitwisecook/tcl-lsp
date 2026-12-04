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

//! Compatibility entry points for code actions.

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_ide_diagnostics::diagnostic_policy::Report;
use tcl_ide_format::formatting::DocstringStyle;
use tcl_ide_model::positions::LspRange;
use tcl_ide_names::call_resolution::ProgramExports;
use tcl_model::input::ResolvedAnalysisInput;

pub use tcl_ide_edit::code_actions::{
    ContextDiagnostic, ContextDiagnosticData, DiagnosticEditSource, PackageRequireSource,
    SPEC_PACK_DIAGNOSTIC_CODE, check_diagnostic_actions, context_diagnostic_actions,
    context_diagnostic_actions_in_analysis, package_require_actions,
    package_require_actions_in_program, package_require_source, profiles_action,
};
pub use tcl_ide_edit::{
    ActionCommand, ActionKind, CodeAction, retarget_newlines, spec_pack_quick_fixes,
};

/// Compute actions for the current source and its policy-filtered diagnostics.
/// Docstring stubs use [`DocstringStyle::Preceding`].
#[must_use]
pub fn code_actions(
    source: &str,
    range: LspRange,
    analysis: Option<&AnalysisResult>,
    report: &Report,
) -> Vec<CodeAction> {
    tcl_ide_edit::code_actions::code_actions(source, range, analysis, report, analyse_after)
}

/// Compute actions with the host's whole-program exports and docstring style.
#[must_use]
pub fn code_actions_in_program(
    source: &str,
    range: LspRange,
    analysis: Option<&AnalysisResult>,
    report: &Report,
    program: Option<ProgramExports<'_>>,
    docstring_style: DocstringStyle,
) -> Vec<CodeAction> {
    tcl_ide_edit::code_actions::code_actions_in_program(
        source,
        range,
        analysis,
        report,
        program,
        docstring_style,
        analyse_after,
    )
}

fn analyse_after(source: &str, input: &ResolvedAnalysisInput) -> AnalysisResult {
    Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, "tcl")
}
