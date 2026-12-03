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
use tcl_compiler::optimiser::PassId;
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
        registry().facts(),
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
        registry.facts(),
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
    let mut cu = CompilationUnit::build_for(source, registry().facts(), false);
    cu.top_level.cfg.terminator_sources.clear();
    let mut ctx = build_ctx(source);
    run(&mut ctx, &cu);
    assert!(
        ctx.optimisations.is_empty(),
        "unknown source ownership must decline: {:?}",
        ctx.optimisations
    );
}

#[test]
fn branch_folding_runs_via_run_passes_dispatch() {
    crate::install_surfaces();
    // Smoke-test the PassId::BranchFolding wiring end-to-end
    // from a real source string using the full pipeline.
    let cu = CompilationUnit::build_for(
        "if {1} { set x 1 } else { set y 2 }",
        registry().facts(),
        false,
    );
    let mut ctx = build_ctx(&cu.source);
    tcl_compiler::optimiser::run_passes(&mut ctx, &cu, &[PassId::BranchFolding]);
    assert!(
        ctx.optimisations
            .iter()
            .any(|o| o.code == DiagCode::O101 && o.replacement.contains('1')),
        "expected an O101 fold via run_passes, got {:?}",
        ctx.optimisations,
    );
}

#[test]
fn branch_condition_redundant_expr_emits_o115() {
    crate::install_surfaces();
    // `if {[expr {$x}]} …` — the condition is a redundant `[expr {…}]`
    // wrapper; it unwraps to `$x`. Exercised at top level (proc bodies
    // with a returning branch collapse to a straight CFG).
    let registry = registry();
    let cu = CompilationUnit::build_for(
        "if {[expr {$x}]} { puts a } else { puts b }",
        registry.facts(),
        false,
    );
    let mut ctx = crate::unit_p07::optimiser::pass_context::build_pass_context(
        &cu,
        &registry,
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    );
    tcl_compiler::optimiser::run_passes(&mut ctx, &cu, &[PassId::BranchFolding]);
    let o115 = ctx
        .optimisations
        .iter()
        .find(|o| o.code == DiagCode::O115)
        .expect("expected an O115 unwrap on the branch condition");
    assert_eq!(o115.replacement, "{$x}");
}

#[test]
fn renamed_expr_blocks_branch_condition_unwrap() {
    crate::install_surfaces();
    // FP guard: `if {[expr {$x}]} …` embeds a genuine command
    // substitution — once `expr` is renamed anywhere in the module,
    // `[expr {$x}]` no longer means "evaluate $x as an expression", so
    // the O115 unwrap must not fire.
    let source = "rename expr real_expr\nif {[expr {$x}]} { puts a } else { puts b }";
    let reg = registry();
    let cu = CompilationUnit::build_for(source, reg.facts(), false);
    let mut ctx = build_ctx(&cu.source);
    ctx.command_mutations =
        tcl_compiler::command_binding::scan_module_command_mutations(&cu.ir_module, reg.facts());
    tcl_compiler::optimiser::run_passes(&mut ctx, &cu, &[PassId::BranchFolding]);
    assert!(
        ctx.optimisations.iter().all(|o| o.code != DiagCode::O115),
        "must not unwrap through a renamed expr: {:?}",
        ctx.optimisations,
    );
}

#[test]
fn plain_branch_condition_fold_unaffected_by_expr_rename() {
    crate::install_surfaces();
    // TN/control: `if`/`while` conditions are evaluated by Tcl's own
    // internal expr engine, never by dispatching a command literally
    // named "expr" — so renaming `expr` elsewhere in the module must
    // NOT block a plain (no explicit `[expr {…}]` substring) constant
    // branch fold.
    let source = "rename expr real_expr\nif {2 + 2 == 4} { puts a } else { puts b }";
    let reg = registry();
    let cu = CompilationUnit::build_for(source, reg.facts(), false);
    let mut ctx = build_ctx(&cu.source);
    ctx.command_mutations =
        tcl_compiler::command_binding::scan_module_command_mutations(&cu.ir_module, reg.facts());
    tcl_compiler::optimiser::run_passes(&mut ctx, &cu, &PassId::all());
    assert!(
        ctx.optimisations
            .iter()
            .any(|o| o.code == DiagCode::O101 || o.code == DiagCode::O112),
        "plain condition fold must be unaffected by an unrelated expr rename: {:?}",
        ctx.optimisations,
    );
}

#[test]
fn branch_child_projection_uses_actual_selected_operation_and_operand() {
    crate::install_surfaces();
    // An emptiness test written as a string length comparison folds to a
    // string comparison of the written operand, unless `string` is redefined.
    for (source, expected) in [
        (
            "if {[::string length $s] == 0} {puts yes}",
            Some("$s eq \"\""),
        ),
        (
            "if {0 != [string length {two words}]} {puts yes}",
            Some("{two words} ne \"\""),
        ),
        (
            "proc string args {return 0}; if {[string length $s] == 0} {puts yes}",
            None,
        ),
    ] {
        let opts = crate::unit_p07::optimiser::observe::pass(
            source,
            "tcl8.6",
            tcl_compiler::optimiser::PassId::BranchFolding,
        );
        let folded = opts
            .iter()
            .find(|o| o.replacement.contains(" eq \"\"") || o.replacement.contains(" ne \"\""));
        assert_eq!(
            folded.map(|o| o.replacement.trim_matches(|c| c == '{' || c == '}')),
            expected,
            "{source}: {opts:?}"
        );
    }
}
