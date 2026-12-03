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

//! Moved from `tcl-compiler/src/optimiser/pattern_recognition.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_core_types::DiagCode; // p07-parent-use // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::optimiser::Optimisation; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::interprocedural::InterproceduralAnalysis;
use tcl_compiler::optimiser::pattern_recognition::*;
use tcl_registry::CommandRegistry;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
}

fn run_pass(source: &str) -> Vec<Optimisation> {
    let registry = registry();
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let mut ctx =
        crate::unit_p07::optimiser::pass_context::build_pass_context(&cu, &registry, Some(profile));
    run(&mut ctx, &cu);
    ctx.optimisations
}

// end-to-end tests

/// A computed variable name in the proc means the packed
/// `set`s' targets are not provably distinct from whatever `set $name …`
/// touches, so O119 abstains for the whole function. The in-place O114
/// rewrite is unaffected (covered by the tests below).
#[test]
fn dynamic_name_write_blocks_multi_set_packing() {
    crate::install_surfaces();
    let opts = run_pass("proc ::f {name} { set $name q\nset a 1\nset b 2\nset c 3 }");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O119),
        "dynamic-name proc must not pack, got {opts:?}",
    );
}

/// Control for the gate above: the same run of `set`s without the
/// dynamic write still packs.
#[test]
fn multi_set_packing_still_fires_without_dynamic_name() {
    crate::install_surfaces();
    let opts = run_pass("proc ::f {} { set a 1\nset b 2\nset c 3 }");
    assert!(
        opts.iter().any(|o| o.code == DiagCode::O119),
        "control: clean proc must still pack, got {opts:?}",
    );
}

#[test]
fn set_expr_plus_one_rewrites_to_incr() {
    crate::install_surfaces();
    for (normalise, expected) in [
        ("llength $x\n", "expr {+$x}; incr x"),
        ("incr x 0\n", "incr x"),
    ] {
        let opts = run_pass(&format!("set x 0\n{normalise}set x [expr {{$x + 1}}]"));
        let edit = opts
            .iter()
            .find(|edit| edit.code == DiagCode::O114)
            .expect("the closed source update still supplies an edit");
        assert!(!edit.hint_only);
        assert_eq!(edit.replacement, expected);
    }
}

#[test]
fn set_expr_plus_n_carries_the_amount() {
    crate::install_surfaces();
    for (normalise, expected) in [
        ("llength $x\n", "expr {+$x}; incr x [expr {5}]"),
        ("incr x 0\n", "incr x [expr {5}]"),
    ] {
        let opts = run_pass(&format!("set x 0\n{normalise}set x [expr {{$x + 5}}]"));
        let edit = opts
            .iter()
            .find(|edit| edit.code == DiagCode::O114)
            .expect("the original amount conversion remains executed");
        assert!(!edit.hint_only);
        assert_eq!(edit.replacement, expected);
    }
}

#[test]
fn increment_rewrite_retains_original_nonunit_literal_conversion() {
    crate::install_surfaces();
    for (normalise, expected) in [
        ("llength $x\n", "expr {+$x}; incr x [expr {- [expr {5}]}]"),
        ("incr x 0\n", "incr x [expr {- [expr {5}]}]"),
    ] {
        let opts = run_pass(&format!(
            "set held 5\nset x 9\n{normalise}set x [expr {{$x - 5}}]"
        ));
        let edit = opts
            .iter()
            .find(|edit| edit.code == DiagCode::O114)
            .expect("closed integer update still supplies an applied edit");
        assert!(!edit.hint_only);
        assert_eq!(edit.replacement, expected);
    }
}

#[test]
fn unknown_stock_cache_cannot_authorise_increment_conversion() {
    crate::install_surfaces();
    for source in [
        "set x 0; set x [expr {$x+1}]",
        "set x 0; set x [expr {$x+5}]",
        "set x 9; set x [expr {$x-5}]",
        "set x 5; set x [expr {$x-1}]",
        "set x 0; set x [expr {1+$x}]",
    ] {
        let edits = run_pass(source);
        assert!(
            edits.iter().all(|edit| edit.code != DiagCode::O114),
            "{source}: {edits:?}"
        );
    }
}

#[test]
fn increment_rewrite_requires_original_handlers_and_unobserved_physical_schedule() {
    crate::install_surfaces();
    for source in [
        "proc observer {args} {}; set x 0; trace add variable x read observer; set x [expr {$x+1}]",
        "proc observer {args} {}; set x 0; trace add variable x write observer; set x [expr {$x+1}]",
        "proc observer {args} {}; set x 0; trace add execution expr enter observer; set x [expr {$x+1}]",
        "proc incr {args} {return WRONG}; set x 0; set x [expr {$x+1}]",
        "rename incr original_incr; interp alias {} incr {} original_incr other; set x 0; set x [expr {$x+1}]",
        "set a(k) 0; set a(j) [expr {$a(k)+1}]",
    ] {
        let edits = run_pass(source);
        assert!(
            edits.iter().all(|edit| edit.code != DiagCode::O114),
            "{source}: {edits:?}"
        );
    }
}

#[test]
fn set_expr_minus_one_becomes_incr_negative_one() {
    crate::install_surfaces();
    for (normalise, expected) in [
        ("llength $x\n", "expr {+$x}; incr x -1"),
        ("incr x 0\n", "incr x -1"),
    ] {
        let opts = run_pass(&format!("set x 5\n{normalise}set x [expr {{$x - 1}}]"));
        let edit = opts
            .iter()
            .find(|edit| edit.code == DiagCode::O114)
            .expect("the closed subtraction still supplies an edit");
        assert!(!edit.hint_only);
        assert_eq!(edit.replacement, expected);
    }
}

#[test]
fn set_expr_on_float_var_is_not_incr() {
    crate::install_surfaces();
    // `x` is DOUBLE here, so `expr {$x + 1}` promotes to a
    // float while `incr` would error — the rewrite must not fire.
    let opts = run_pass("set x 1.5\nset x [expr {$x + 1}]");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O114),
        "float var must not be rewritten to incr, got {opts:?}",
    );
}

#[test]
fn set_expr_on_untyped_var_is_not_incr() {
    crate::install_surfaces();
    // No prior definition → `x` is not provably INT at the use point;
    // the unsound rewrite is suppressed.
    let opts = run_pass("set x [expr {$x + 1}]");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O114),
        "untyped var must not be rewritten to incr, got {opts:?}",
    );
}

#[test]
fn set_expr_other_var_is_not_incr() {
    crate::install_surfaces();
    let opts = run_pass("set x [expr {$y + 1}]");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O114),
        "different variable should not be recognised, got {opts:?}",
    );
}

#[test]
fn set_expr_not_add_or_sub_is_ignored() {
    crate::install_surfaces();
    let opts = run_pass("set x [expr {$x * 2}]");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O114),
        "multiplication should not be recognised, got {opts:?}",
    );
}

#[test]
fn commutative_add_accepts_literal_on_left() {
    crate::install_surfaces();
    for (normalise, expected) in [
        ("llength $x\n", "expr {+$x}; incr x"),
        ("incr x 0\n", "incr x"),
    ] {
        let opts = run_pass(&format!("set x 0\n{normalise}set x [expr {{1 + $x}}]"));
        let edit = opts
            .iter()
            .find(|edit| edit.code == DiagCode::O114)
            .expect("commutative addition retains its single physical read");
        assert!(!edit.hint_only);
        assert_eq!(edit.replacement, expected);
    }
}

#[test]
fn multi_set_packing_keeps_unproved_final_result_as_a_hint() {
    crate::install_surfaces();
    // Actual C8.6 selects lassign, whose empty result differs from final set3.
    let opts = run_pass("set a 1\nset b 2\nset c 3");
    let pack = opts
        .iter()
        .find(|o| o.code == DiagCode::O119 && !o.replacement.is_empty())
        .expect("expected an O119 candidate");
    assert_eq!(pack.replacement, "lassign {1 2 3} a b c");
    assert!(pack.hint_only);
    assert!(pack.message.contains("final command result would change"));
    // One pack + two deletions, one group.
    let o119: Vec<_> = opts.iter().filter(|o| o.code == DiagCode::O119).collect();
    assert_eq!(o119.len(), 3);
    assert!(o119.iter().all(|suggestion| suggestion.hint_only));
}

#[test]
fn multi_set_packing_uses_lassign_on_tcl86() {
    crate::install_surfaces();
    let cu = CompilationUnit::build_for("set a 1\nset b 2\nset c 3", registry().facts(), false);
    let mut ctx = tcl_compiler::optimiser::PassContext::with_dialect(
        &cu.source,
        InterproceduralAnalysis::default(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    );
    run(&mut ctx, &cu);
    assert!(
        ctx.optimisations
            .iter()
            .any(|o| o.code == DiagCode::O119 && o.replacement == "lassign {1 2 3} a b c"),
        "expected lassign pack on 8.6, got {:?}",
        ctx.optimisations,
    );
}

#[test]
fn multi_set_packing_skipped_on_tcl9() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let selected = CommandRegistry::build_default().project_for_profile(profile);
    let cu = CompilationUnit::build_for_profile(
        "set a 1\nset b 2\nset c 3",
        selected.facts(),
        false,
        profile,
    );
    let mut ctx = tcl_compiler::optimiser::PassContext::with_dialect(
        &cu.source,
        InterproceduralAnalysis::default(),
        Some(profile),
    );
    run(&mut ctx, &cu);
    assert!(
        ctx.optimisations.iter().all(|o| o.code != DiagCode::O119),
        "Tcl 9.0 must not pack sets, got {:?}",
        ctx.optimisations,
    );
}

#[test]
fn discarded_result_does_not_prove_grouped_store_schedule() {
    crate::install_surfaces();
    let opts = run_pass("set a 1\nset b 2\nset c 3\nputs $c");
    let candidate = opts
        .iter()
        .find(|item| item.code == DiagCode::O119 && !item.replacement.is_empty())
        .expect("native candidate");
    assert!(candidate.hint_only);
    assert!(
        candidate
            .message
            .contains("store schedule equivalence is unproved")
    );
}

#[test]
fn replaced_packing_handler_cannot_donate_a_native_candidate() {
    crate::install_surfaces();
    let opts = run_pass("proc lassign {args} {return CUSTOM}; set a 1; set b 2; set c 3");
    assert!(opts.iter().all(|item| item.code != DiagCode::O119));
}

#[test]
fn multi_set_packing_ignores_non_literal_values() {
    crate::install_surfaces();
    // Mix of literal + dynamic values — not a pack candidate.
    let opts = run_pass("set a 1\nset b $x\nset c 3");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O119),
        "expected no O119 for mixed run, got {opts:?}",
    );
}

#[test]
fn string_build_chain_folds_via_pattern_recognition() {
    crate::install_surfaces();
    // The pass now emits an *applied* O104 fold (not hint-only) — the
    // detailed behaviour lives in `chain_fold`'s own tests.
    let opts = run_pass("set s {}\nappend s foo\nappend s bar");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O104 && !o.hint_only && o.replacement == "set s foobar"),
        "expected applied O104 fold, got {opts:?}",
    );
}

#[test]
fn run_passes_dispatches_pattern_recognition() {
    crate::install_surfaces();
    let registry = registry();
    let cu = CompilationUnit::build_for("set x 0\nset x [expr {$x + 1}]", registry.facts(), false);
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let mut ctx =
        crate::unit_p07::optimiser::pass_context::build_pass_context(&cu, &registry, Some(profile));
    tcl_compiler::optimiser::run_passes(
        &mut ctx,
        &cu,
        &[tcl_compiler::optimiser::PassId::PatternRecognition],
    );
    assert!(
        ctx.optimisations.iter().any(|o| o.code == DiagCode::O114),
        "expected O114 via run_passes, got {:?}",
        ctx.optimisations,
    );
}
