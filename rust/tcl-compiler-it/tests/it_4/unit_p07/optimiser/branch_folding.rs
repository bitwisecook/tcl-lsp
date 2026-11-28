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

//! Moved from `tcl-compiler/src/optimiser/branch_folding.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
use tcl_compiler::compilation_unit::CompilationUnit; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_core_types::DiagCode; // p07-parent-use // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::interprocedural::InterproceduralAnalysis;
use tcl_compiler::optimiser::PassContext; // p07-parent-use
use tcl_compiler::optimiser::branch_folding::run;
use tcl_registry::CommandRegistry;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    )
}

fn build_ctx(source: &str) -> PassContext<'_> {
    PassContext::new(source, InterproceduralAnalysis::default())
}

#[test]
fn branch_proc_calls_propagates_constant_into_non_folded_branch() {
    crate::install_surfaces();
    // `$cond` is Overdefined (written two different values
    // in branches of an outer if); the inner `if {$cond}` is
    // therefore not a SCCP constant branch. The branch-
    // proc-calls pass should attempt substitution and — since
    // $cond is Overdefined — emit nothing. This test exercises
    // the "no constant available" code path.
    let cu = CompilationUnit::build_for(
        "set cond 1\nif {$flag} { set cond 2 }\nif {$cond} { set x 1 }",
        &registry(),
        false,
    );
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    run(&mut ctx, &cu);
    // No O100 because $cond is not a single constant across
    // all tracked versions.
    assert!(
        !ctx.optimisations.iter().any(|o| o.code == DiagCode::O100),
        "unexpected O100 for Overdefined variable: {:?}",
        ctx.optimisations,
    );
}

#[test]
fn branch_proc_calls_emits_o100_when_const_propagates() {
    crate::install_surfaces();
    // `set x 5` makes $x constant; `if {$x < $y}` has one
    // tracked version of $x, which SCCP collapses. The
    // branch condition `$x < $y` is not a SCCP constant
    // branch (because $y is Unknown), so substituting $x → 5
    // is the only rewrite. Expect an O100.
    let registry = registry();
    let cu = CompilationUnit::build_for(
        "set y [gets stdin]\nset x 5\nif {$x < $y} { set z 1 }",
        &registry,
        false,
    );
    let mut ctx = crate::unit_p07::optimiser::pass_context::build_pass_context(
        &cu,
        &registry,
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    );
    run(&mut ctx, &cu);
    let got = ctx
        .optimisations
        .iter()
        .find(|o| o.code == DiagCode::O100 && o.message.contains("branch"));
    assert!(
        got.is_some(),
        "expected O100 propagating x=5 into branch, got {:?}",
        ctx.optimisations,
    );
    let opt = got.unwrap();
    assert!(
        opt.replacement.contains('5'),
        "replacement should contain the propagated value, got {:?}",
        opt.replacement,
    );
}

#[test]
fn missing_terminator_source_owner_declines_source_rewrite() {
    crate::install_surfaces();
    let source = "if {2 + 2 == 4} { puts a } else { puts b }";
    let mut cu = CompilationUnit::build_for(source, &registry(), false);
    cu.top_level.cfg.terminator_sources.clear();
    let mut ctx = build_ctx(source);
    run(&mut ctx, &cu);
    assert!(
        ctx.optimisations.is_empty(),
        "unknown source ownership must decline: {:?}",
        ctx.optimisations
    );
}
