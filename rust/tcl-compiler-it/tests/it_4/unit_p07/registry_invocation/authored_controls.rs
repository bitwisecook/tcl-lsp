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

//! Moved from `tcl-compiler/src/registry_invocation/authored_controls.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_registry::CommandRegistry; // p07-parent-use
// p07-parent-use

#[test]
fn authored_scalar_ssa_keeps_source_frames_separate_from_cells_and_each_other() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "proc first {} {set value ONE; return $value}\nproc second {} {set value TWO; return $value}\n";
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_with_config(
        source,
        &registry,
        false,
        tcl_lexer::LexerConfig::default(),
    );
    let definitions = source
        .match_indices("set value")
        .map(|(offset, _)| {
            tcl_compiler::ssa::original_analysis_definition_at_unit(
                &unit,
                tcl_lexer::Span::new(
                    u32::try_from(offset).unwrap() + 4,
                    u32::try_from(offset).unwrap() + 9,
                ),
                &registry,
            )
            .expect("retained authored scalar definition")
        })
        .collect::<Vec<_>>();
    assert_eq!(definitions.len(), 2);
    let identities = definitions
        .iter()
        .map(|definition| {
            let ssa = &definition.function().ssa;
            assert!(ssa.cell_key(definition.symbol()).is_none());
            ssa.source_variable_symbol(definition.symbol())
                .expect("source identity")
        })
        .collect::<Vec<_>>();
    assert_ne!(identities[0], identities[1]);
}
