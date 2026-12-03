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
use tcl_compiler::command_binding::cfg::BlockId;
use tcl_compiler::executable_ir::ExecutableBlockId;
use tcl_compiler::executable_ir::ExecutableFunction;
use tcl_compiler::executable_ir::ExecutableInstruction;
use tcl_compiler::executable_ir::ExecutableTerminator;
use tcl_compiler::state_ssa::CfgStatePosition;
use tcl_compiler::state_ssa::StateOp;
use tcl_compiler::state_ssa::StateSite;
use tcl_core_types::Code as CompletionCode;
use tcl_registry::CommandRegistry;
use tcl_registry::model::semantic::SemanticContext;

fn test_context() -> SemanticContext {
    SemanticContext::for_environment("tcl8.6")
}
use tcl_compiler::executable_ir::CompletionCase;
use tcl_compiler::executable_ir::ExecutableBlock;
use tcl_compiler::executable_ir::ExecutableFunctionId;
use tcl_compiler::executable_ir::build_linear_executable_ir;
use tcl_compiler::lowering::lower_to_ir;
use tcl_compiler::state_ssa::CfgStateSite;
use tcl_compiler::world_state_ssa::*;

fn compiled_function(source: &str, id: usize) -> ExecutableFunction {
    let registry = CommandRegistry::build_default();
    let module = lower_to_ir(source, registry.facts());
    build_linear_executable_ir(
        registry.facts(),
        Some(test_context()),
        ExecutableFunctionId::new(id),
        &module.top_level,
    )
    .expect("fixture source builds valid executable IR")
}

fn invoke_block_indices(function: &ExecutableFunction) -> Vec<usize> {
    function
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(index, block)| {
            block
                .instructions
                .iter()
                .any(|instruction| matches!(instruction, ExecutableInstruction::Invoke(_)))
                .then_some(index)
        })
        .collect()
}

#[test]
fn entry_backedge_merges_the_implicit_initial_world_state() {
    crate::install_surfaces();
    let mut function = compiled_function("rename old new\n", 72);
    let invoke = invoke_block_indices(&function)[0];
    let entry = function.entry;
    let ExecutableInstruction::Invoke(generic) = &function.blocks[invoke].instructions[0] else {
        panic!("fixture invocation block contains an invoke");
    };
    let completion = generic.completion;
    let abrupt = ExecutableBlockId::new(function.id, function.blocks.len());
    function.blocks[invoke].terminator = Some(ExecutableTerminator::CompletionSwitch {
        completion,
        cases: vec![CompletionCase {
            code: CompletionCode::Ok,
            target: entry,
        }],
        default: abrupt,
    });
    function.blocks.push(ExecutableBlock {
        id: abrupt,
        instructions: Vec::new(),
        terminator: Some(ExecutableTerminator::ReturnCompletion(completion)),
    });
    let invoke_block = BlockId(
        invoke
            .try_into()
            .expect("fixture block index fits shared BlockId"),
    );

    let world = build_executable_world_state_ssa(&function)
        .expect("entry backedge has a representable state merge");
    assert!(world.state.operations().iter().any(|operation| matches!(
        operation,
        StateOp::Phi(phi)
            if phi.includes_initial()
                && matches!(&phi.site, StateSite::Cfg(CfgStateSite {
                    block: BlockId(0),
                    position: CfgStatePosition::Phi { .. },
                }))
                && phi.incoming.contains_key(&invoke_block)
    )));
}
