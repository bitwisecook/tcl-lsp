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

//! Moved from `tcl-compiler/src/optimiser/mod.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::compilation_unit::CompilationUnit; // p07-parent-use
use tcl_compiler::interprocedural::InterproceduralAnalysis; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::optimiser::*;

#[test]
fn run_passes_empty_source_produces_nothing() {
    use tcl_registry::CommandRegistry;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cu = CompilationUnit::build_for("", registry.facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    run_passes(&mut ctx, &cu, &PassId::all());
    assert_eq!(
        ctx.optimisations,
        [] as [tcl_compiler::optimiser::Optimisation; 0]
    );
}

#[test]
fn run_passes_empty_list_is_noop() {
    use tcl_registry::CommandRegistry;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let cu = CompilationUnit::build_for("set x 1", registry.facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    run_passes(&mut ctx, &cu, &[]);
    assert_eq!(
        ctx.optimisations,
        [] as [tcl_compiler::optimiser::Optimisation; 0]
    );
}
