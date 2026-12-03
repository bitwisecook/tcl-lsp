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

//! `tcl-compiler` unit tests that read the command registry and stayed in `src`
//! after item 264a, moved here under item 499 (handover 252).

mod analyser_class_hierarchy_constructed_projection_tests;
mod analyser_scope_original_positioned_reference_tests;
mod analyser_scope_tests_original_variable_occurrences;
mod lambda_literal;
mod lowering_tests_dialect_grammar;
mod signature_scan_formal_parameters;
