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

//! Moved from `tcl-compiler/src/ssa` (item 264a).

mod cell_resolution_tests;
mod external_mutability_tests;
mod native_source_definition_tests;
mod original_analysis_definition_selector_tests;
mod original_authored_analysis_definition_selector_tests;
mod original_definition_name_tests;
mod original_source_read_selector_tests;
mod retained_host_grammar_tests;
mod tests;
mod unavailable_metadata_value_effect_tests;
