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

mod authored_profileless_sink_owner_tests;
mod authored_script_read_ownership_tests;
mod boolean_result_controls;
mod original_script_contents_coverage_tests;
mod source_context;
mod source_warnings;
mod tests;

/// Taint report codes `find_taint_warnings_for_cu` gives for `unit`.
pub(crate) fn taint_codes(
    unit: &tcl_compiler::compilation_unit::CompilationUnit,
    registry: &tcl_registry::CommandRegistry,
) -> Vec<tcl_core_types::DiagCode> {
    tcl_compiler::taint::find_taint_warnings_for_cu(unit, registry.facts(), None)
        .into_iter()
        .map(|warning| warning.code)
        .collect()
}
