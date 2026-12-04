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

//! Moved from `tcl-compiler/src/execution_region.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_analysis::executable_ir::ExecutableInstruction;
use tcl_analysis::executable_ir::ExecutableTerminator;
use tcl_analysis::executable_ir::evaluated_region_test_fixture;

#[test]
fn executable_graph_captures_phase_return_and_preserves_one_wrapper_boundary() {
    crate::install_surfaces();
    let executable = evaluated_region_test_fixture();
    executable.validate().unwrap();
    let instructions: Vec<_> = executable
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .collect();
    assert_eq!(
        instructions
            .iter()
            .filter(|instruction| matches!(
                instruction,
                ExecutableInstruction::CompleteEvaluatedRegion(_)
            ))
            .count(),
        1
    );
    assert!(executable.blocks.iter().any(|block| matches!(
        block.terminator,
        Some(ExecutableTerminator::RegionChoice { .. })
    )));
    assert!(
        instructions
            .iter()
            .any(|instruction| matches!(instruction, ExecutableInstruction::JoinCompletion { .. }))
    );
    assert!(!instructions.iter().any(|instruction| matches!(instruction, ExecutableInstruction::Invoke(invoke) if invoke.original_words.first().is_some_and(|word| matches!(word, tcl_source::words::WordExpr::Literal { text, .. } if text == "tcltest::test")))));
}
