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

//! Materialized names under a Logical declaration: horizons, realms and refused owners.

use super::*;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

#[test]
fn original_logical_materialized_root_keeps_its_actual_source_lookup_point() {
    crate::install_surfaces();
    // naming.diagnostic.original-materialized-write-footprint
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-materialized-write-footprint.md
    // The root source point supplies conditional schema and MAY names;
    // it is distinct from an unentered suffix and grants no handler/store.
    let context = logical_script_context();
    let source = "run-script {set x VALUE}";
    let (_analysis, tokens) = logical_original_tokens(source, &context);
    let binding = tokens.source_binding().unwrap();
    assert_eq!(
        binding.runtime_reachability(),
        tcl_compiler::command_binding::SourceRuntimeReachability::Conditional
    );
    assert!(binding.proved_execution_target().is_none());
    assert!(binding.proved_handler_target().is_none());
}
