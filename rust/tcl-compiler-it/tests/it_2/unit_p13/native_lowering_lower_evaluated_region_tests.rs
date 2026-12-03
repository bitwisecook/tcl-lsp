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

//! Moved from `tcl-compiler/src/native_lowering/lower/evaluated_region_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::BTreeMap;
use tcl_compiler::command_binding::ModuleCommandMutations;
use tcl_compiler::command_binding::ir::Module;
use tcl_compiler::dispatch_proof::DispatchEntryAssumption;
use tcl_compiler::native_lowering::{FunctionDecline, LoweringInput, lower_function};
use tcl_compiler::semantic_optimisation::{SemanticOptimisationConfig, SemanticOptimisationPassId};
use tcl_registry::CommandRegistry;

#[test]
fn evaluated_wrapper_is_rejected_before_native_operations_are_emitted() {
    crate::install_surfaces();
    let function = tcl_compiler::execution_region::evaluated_region_test_fixture();
    function.validate().unwrap();
    let registry = CommandRegistry::build_default();
    let mutations = ModuleCommandMutations::default();
    let hints = BTreeMap::new();
    let module = Module::default();
    let input = LoweringInput {
        registry: registry.facts(),
        context: None,
        function: &function,
        source: "",
        module: &module,
        mutations: &mutations,
        config: SemanticOptimisationConfig::new()
            .with_enabled(SemanticOptimisationPassId::NativeLowering),
        escape: None,
        top_level: false,
        line_origin: 0,
        entry_assumption: DispatchEntryAssumption::UnknownWorld,
        type_hints: &hints,
    };
    assert!(matches!(
        lower_function(&input),
        Err(FunctionDecline::UnloweredInstruction(
            "evaluated-body-region"
        ))
    ));
}
