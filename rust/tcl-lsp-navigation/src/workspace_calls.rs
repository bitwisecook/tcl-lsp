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

//! Source-owned workspace call selection used by navigation.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lsp_session::source_inputs::workspace_reporting_context;
use tcl_registry::CommandRegistry;

/// Select a workspace command candidate for navigation through the current
/// Logical reporting context and the caller's workspace index read.
#[must_use]
pub fn settle_call_against_workspace<'a>(
    command_exists: impl Fn(&str, bool) -> bool,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
    inv: &'a tcl_binding::signature_scan::types::SignatureCommandInvocation,
    exports: &dyn tcl_ide_names::namespace_import::NamespaceExportOracle,
    call_off: u32,
) -> Option<&'a str> {
    let context = workspace_reporting_context(analysis, registry)?;
    if tcl_ide_names::call_resolution::forced_import_shadows_call(
        analysis,
        tcl_ide_names::call_resolution::CallResolution::document_only().in_program(
            tcl_ide_names::call_resolution::ProgramExports {
                uri,
                oracle: exports,
            },
        ),
        &inv.name,
        &inv.resolution_candidates,
        call_off,
    ) {
        return None;
    }
    inv.resolution_candidates
        .iter()
        .map(String::as_str)
        .find(|candidate| {
            let has_builtin = context.resolve_command(candidate).is_some();
            if tcl_ide_names::call_resolution::indirection_pending_at(analysis, candidate, call_off)
            {
                return false;
            }
            command_exists(candidate, has_builtin)
        })
}
