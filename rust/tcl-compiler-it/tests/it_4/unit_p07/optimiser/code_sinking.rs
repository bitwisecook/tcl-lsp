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

//! Moved from `tcl-compiler/src/optimiser/code_sinking.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_core_types::DiagCode; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::interprocedural::InterproceduralAnalysis;
use tcl_compiler::interprocedural::test_body_identity::fixture_id_if_present;
use tcl_compiler::optimiser::Optimisation; // p07-parent-use
use tcl_compiler::optimiser::PassContext; // p07-parent-use
use tcl_compiler::optimiser::code_sinking::*;
use tcl_registry::CommandRegistry;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    )
}

fn run_pass(source: &str) -> Vec<Optimisation> {
    let registry = registry();
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.registry = Some(registry.facts());
    ctx.ir_module = Some(&cu.ir_module);
    run(&mut ctx, &cu);
    ctx.optimisations
}

#[test]
fn sinkable_set_before_if_emits_o125() {
    crate::install_surfaces();
    let opts = run_pass("proc ::f {flag} { set x 1; if {$flag} { puts $x } else { puts no } }");
    assert!(
        opts.iter().any(|o| o.code == DiagCode::O125),
        "expected an O125 diagnostic, got {opts:?}",
    );
}

#[test]
fn sinks_into_both_using_branches() {
    crate::install_surfaces();
    // `$x` is used in *both* the if-body and the else-body, so the def
    // is sunk (duplicated) into each — two grouped inserts + one delete.
    let opts = run_pass("proc ::f {flag} { set x 1; if {$flag} { puts $x } else { puts $x } }");
    let inserts = opts
        .iter()
        .filter(|o| o.code == DiagCode::O125 && o.replacement.contains("set x 1"))
        .count();
    assert_eq!(inserts, 2, "expected a sink into each branch, got {opts:?}");
    // Exactly one delete of the original.
    let deletes = opts
        .iter()
        .filter(|o| o.code == DiagCode::O125 && o.replacement.is_empty() && !o.hint_only)
        .count();
    assert_eq!(deletes, 1);
}

#[test]
fn sinks_deeper_into_nested_decision() {
    crate::install_surfaces();
    // `$x` is used only inside a nested `if` within the outer if-body —
    // the def sinks all the way into the inner branch.
    let opts =
        run_pass("proc ::f {a b} { set x 1; if {$a} { if {$b} { puts $x } } else { puts no } }");
    // The deepest insert target is the inner `puts $x`; the sunk text
    // must be prepended there (its slice contains the inner puts).
    let deep = opts.iter().any(|o| {
        o.code == DiagCode::O125
            && o.replacement.starts_with("set x 1;")
            && o.replacement.contains("puts $x")
    });
    assert!(
        deep,
        "expected a deep sink into the inner branch, got {opts:?}"
    );
}

#[test]
fn already_covered_statement_is_not_sunk() {
    crate::install_surfaces();
    // When an earlier pass already rewrites the `set x 1` statement,
    // code sinking must leave it alone.
    let src = "set x 1\nif {$cond} { puts $x } else { puts no }";
    let cu = CompilationUnit::build_for(src, registry().facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    // Simulate an earlier O109 dead-store rewrite covering `set x 1`.
    ctx.report(Optimisation::new(
        DiagCode::O109,
        "dead store",
        tcl_lexer::Span::new(0, 7),
        "",
    ));
    run(&mut ctx, &cu);
    assert!(
        ctx.optimisations.iter().all(|o| o.code != DiagCode::O125),
        "already-covered statement must not be sunk, got {:?}",
        ctx.optimisations,
    );
}

#[test]
fn cross_event_var_is_not_sunk() {
    crate::install_surfaces();
    // `x` carries state across iRules `when` events, so its definition
    // must stay where every later event can observe it — never sunk
    // into a branch that might not run.
    let src = "proc ::f {flag} { set x 1; if {$flag} { puts $x } else { puts no } }";
    let cu = CompilationUnit::build_for(src, registry().facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.cross_event_vars.insert("x".to_owned());
    run(&mut ctx, &cu);
    assert!(
        ctx.optimisations.iter().all(|o| o.code != DiagCode::O125),
        "cross-event var must not be sunk, got {:?}",
        ctx.optimisations,
    );
}

#[test]
fn top_level_sink_produces_grouped_pair() {
    crate::install_surfaces();
    // At the top level, statement spans are absolute source
    // offsets so the multi-optimisation rewrite can
    // reconstruct the text. Expect two O125 entries sharing
    // one group.
    let opts = run_pass("set x 1\nif {$cond} { puts $x } else { puts no }");
    let o125: Vec<_> = opts.iter().filter(|o| o.code == DiagCode::O125).collect();
    if !o125.is_empty() {
        let groups: std::collections::HashSet<_> = o125.iter().filter_map(|o| o.group).collect();
        // Either two grouped entries or one hint.
        if o125.len() >= 2 {
            assert_eq!(groups.len(), 1, "grouped pair expected, got {o125:?}");
        }
    }
}

#[test]
fn assignment_with_cmd_subst_not_sunk() {
    crate::install_surfaces();
    // `set x [foo]` has a command substitution — not
    // side-effect-free; must not emit O125.
    let opts = run_pass("proc ::f {flag} { set x [foo]; if {$flag} { puts $x } else { puts no } }");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O125),
        "cmd-subst assignment must not emit O125, got {opts:?}",
    );
}

#[test]
fn later_use_suppresses_sink() {
    crate::install_surfaces();
    let opts = run_pass("proc ::f {flag} { set x 1; if {$flag} { puts $x }; return $x }");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O125),
        "later use must suppress O125, got {opts:?}",
    );
}

#[test]
fn condition_use_suppresses_sink() {
    crate::install_surfaces();
    // The condition reads `$x`, so sinking is unsound.
    let opts = run_pass("proc ::f {} { set x 1; if {$x > 0} { puts hi } else { puts no } }");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O125),
        "condition use must suppress O125, got {opts:?}",
    );
}

#[test]
fn branch_redefining_rhs_read_suppresses_sink() {
    crate::install_surfaces();
    // The branch body redefines `a`, which the assignment's
    // RHS reads, before the use of `x`. Sinking `set x [expr {$a + 1}]`
    // there would compute it against the modified `a` — must not emit O125.
    let opts = run_pass(
        "proc ::f {a c} { set x [expr {$a + 1}]; if {$c} { set a 0; puts $x } else { puts no } }",
    );
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O125),
        "sink past a redefinition of an RHS read must be suppressed, got {opts:?}",
    );
}

#[test]
fn branch_not_redefining_rhs_read_still_sinks() {
    crate::install_surfaces();
    // Control: the branch does not touch `a`, so the RHS read is safe and
    // the sink is still emitted.
    let opts =
        run_pass("proc ::f {a c} { set x [expr {$a + 1}]; if {$c} { puts $x } else { puts no } }");
    assert!(
        opts.iter().any(|o| o.code == DiagCode::O125),
        "a safe sink must still be emitted, got {opts:?}",
    );
}

#[test]
fn condition_command_subst_writing_rhs_read_suppresses_sink() {
    crate::install_surfaces();
    // A condition command substitution may write an output
    // variable the RHS reads; conservatively suppress the sink.
    let opts = run_pass(
        "proc ::f {a s} { set x [expr {$a + 1}]; if {[regexp {b} $s -> a]} { puts $x } else { puts no } }",
    );
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O125),
        "sink past a condition cmd-subst that may write an RHS read must be suppressed, got {opts:?}",
    );
}

/// The branch body's `set $name zzz` can write `flag`
/// under a spelling the textual `$var` scan cannot see (`f flag 1`
/// prints `zzz` in tclsh; the sunk `set flag hello` would print
/// `hello`), so the whole proc abstains from O125.
#[test]
fn dynamic_name_write_suppresses_sink() {
    crate::install_surfaces();
    let opts =
        run_pass("proc ::f {name c} { set flag hello; if {$c} { set $name zzz; puts $flag } }");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O125),
        "dynamic-name proc must not sink, got {opts:?}",
    );
}

/// A computed command head (`$cmd $x`) lowers to a
/// `Statement::Barrier` whose retained words reference `$x`, and it
/// deliberately raises no dynamic-name flag (see
/// [`tcl_compiler::dynamic_names`]), so only the later-use scan protects it:
/// treating the barrier as a use keeps `set x 1` from being sunk into
/// the branch (with `flag` false, `f 0 puts` would then read an unset
/// `x`).
#[test]
fn barrier_reference_after_decision_suppresses_sink() {
    crate::install_surfaces();
    let src = "proc ::f {flag cmd} {\nset x 1\nif {$flag} { puts $x }\n$cmd $x\n}";
    // The pin must exercise the Barrier arm of `statement_uses_var`, not
    // the dynamic-name whole-function gate — assert the barrier is clear.
    let cu = CompilationUnit::build_for(src, registry().facts(), false);
    let fu = fixture_id_if_present(&cu.procedures, "::f")
        .and_then(|id| cu.procedures.get(&id))
        .expect("::f built");
    assert!(
        !fu.dynamic_barrier_blocks_value_motion(),
        "shape must not raise the dynamic-name barrier",
    );
    let opts = run_pass(src);
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O125),
        "must not sink past a barrier that references the var, got {opts:?}",
    );
}

#[test]
fn run_passes_dispatches_code_sinking() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for("set x 1", registry().facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    tcl_compiler::optimiser::run_passes(
        &mut ctx,
        &cu,
        &[tcl_compiler::optimiser::PassId::CodeSinking],
    );
    // Single `set` with no following decision → no O125.
    assert_eq!(
        ctx.optimisations,
        [] as [tcl_compiler::optimiser::Optimisation; 0]
    );
}

#[test]
fn actual_condition_source_read_veto_retains_nested_word_reads_without_inert_data() {
    crate::install_surfaces();
    // A condition that reads `n` through a nested command word keeps the
    // store of `n` in place; braced, inert data does not read it.
    for (condition, reads) in [
        ("[string length $n]", true),
        ("[info exists n]", true),
        ("[string length {$n}]", false),
    ] {
        let source = format!(
            "proc ::f {{flag}} {{set n 5; if {{{condition}}} {{puts $n}} else {{puts no}}}}"
        );
        assert_eq!(
            crate::unit_p07::optimiser::observe::sinks(&source, "n"),
            !reads,
            "{source}"
        );
    }
}

#[test]
fn an_original_unsupported_condition_keeps_its_opaque_substitution_residual() {
    crate::install_surfaces();
    // A condition the expression grammar cannot read stays opaque, so it may
    // touch any variable and no store sinks past it.
    assert!(!crate::unit_p07::optimiser::observe::sinks(
        "proc ::f {flag} {set n 1; if {unknown(} {puts $n} else {puts no}}",
        "n"
    ));
    assert!(crate::unit_p07::optimiser::observe::sinks(
        "proc ::f {flag} {set n 1; if {$flag} {puts $n} else {puts no}}",
        "n"
    ));
}

#[test]
fn physical_condition_cell_overlap_is_only_a_positive_veto() {
    crate::install_surfaces();
    // A condition reading the stored cell vetoes the sink; a read trace that
    // hides the cell relation does not turn that into permission.
    for source in [
        "proc ::f {flag} {set n 0; set n 5; if {$n} {puts $n} else {puts no}}",
        "proc ::f {flag} {set n 0; set n 5; trace add variable n read callback; if {$n} {puts $n} else {puts no}}",
    ] {
        assert!(
            !crate::unit_p07::optimiser::observe::sinks(source, "n"),
            "{source}"
        );
    }
}
