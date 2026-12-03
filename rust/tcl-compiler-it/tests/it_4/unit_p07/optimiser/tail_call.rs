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

//! Moved from `tcl-compiler/src/optimiser/tail_call.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_core_types::DiagCode; // p07-parent-use // p07-parent-use
// p07-parent-use
use tcl_compiler::interprocedural::InterproceduralAnalysis;
use tcl_compiler::optimiser::Optimisation; // p07-parent-use
use tcl_compiler::optimiser::PassContext; // p07-parent-use
use tcl_compiler::optimiser::tail_call::*;
use tcl_registry::CommandRegistry;

fn registry() -> &'static CommandRegistry {
    tcl_registry::model::ingress::static_context_for("tcl8.6")
        .commands()
        .as_ref()
}

fn run_pass(source: &str) -> Vec<Optimisation> {
    let reg = registry();
    let cu = CompilationUnit::build_for_dialect(source, reg.facts(), false, "tcl8.6");
    let mut ctx = PassContext::with_dialect(
        &cu.source,
        InterproceduralAnalysis::default(),
        reg.profile(),
    );
    ctx.registry = Some(reg.facts());
    ctx.ir_module = Some(&cu.ir_module);
    run(&mut ctx, &cu);
    ctx.optimisations
}

fn run_pass_with_dialect(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<Optimisation> {
    let reg = tcl_registry::model::ingress::static_context_for(dialect.name)
        .commands()
        .clone();
    let cu = CompilationUnit::build_for_profile(source, reg.facts(), false, dialect);
    let mut ctx = PassContext::with_dialect(
        &cu.source,
        InterproceduralAnalysis::default(),
        Some(dialect),
    );
    ctx.registry = Some(reg.facts());
    ctx.ir_module = Some(&cu.ir_module);
    run(&mut ctx, &cu);
    ctx.optimisations
}

/// `collect_tail_sites` and the
/// mutually-recursive `non_tail_self_call_in_expression`/
/// `non_tail_in_stmt` pair recurse once per nested `if`/`for`/`while`/
/// `foreach`/`catch`/`try`/`switch` body, and carry their own depth
/// cap. Transitively bounded to `MAX_LOWER_NEST_DEPTH`
/// (256) by the lowering pass today, so this is defence-in-depth /
/// consistency with every other full-tree walker in this crate, not a
/// currently-reproducible crash. 1000 levels of source nesting is
/// comfortably past that cap; the assertion is that `run_pass`
/// returns at all, not what it returns. Spawns its own big-stack
/// thread since the lexer/CST/segmenter stages upstream of the
/// lowering cap still walk the full un-truncated source nesting before
/// that cap trims it — same rationale as
/// `codegen::structured::tests::deeply_nested_if_survives_structured_walk`.
#[test]
fn deeply_nested_if_survives_tail_call_scan() {
    const DEPTH: usize = 1000;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    crate::install_surfaces();
    let mut src = "proc f {n} {\n".to_owned();
    for _ in 0..DEPTH {
        src.push_str("if {1} {\n");
    }
    src.push_str("f $n\n");
    for _ in 0..DEPTH {
        src.push_str("}\n");
    }
    src.push_str("}\n");
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let _ = run_pass(&src);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn unrelated_short_name_is_not_the_original_procedure() {
    crate::install_surfaces();
    let source = "namespace eval other {proc f {n} {return OTHER}}; namespace eval here {proc f {n} {::other::f $n}}";
    assert!(
        run_pass(source)
            .iter()
            .all(|item| !matches!(item.code, DiagCode::O121 | DiagCode::O122))
    );
}

#[test]
fn original_allocation_and_grouped_names_control_tail_rewrites() {
    crate::install_surfaces();
    // Implementation contract: naming.optimiser.original-tail-call-inventory
    // docs/design/analysis/name-resolution-proofs/original-tail-call-inventory.md
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let profile = tcl_registry::model::ingress::static_context_for(dialect)
            .commands()
            .profile()
            .unwrap();
        for source in [
            "proc \"f name\" {n} {\"f name\" $n}",
            "proc {f😀} {n} {{f😀} $n}",
        ] {
            let options = run_pass_with_dialect(source, profile);
            let loop_rewrite = options
                .iter()
                .find(|option| option.code == DiagCode::O122)
                .unwrap_or_else(|| {
                    panic!("{dialect}: exact original scalar self call {options:?}")
                });
            assert!(
                loop_rewrite
                    .replacement
                    .starts_with(source.split(" {n}").next().unwrap())
            );
            assert!(loop_rewrite.replacement.contains("continue"));
        }
        for source in [
            "proc f {n} {rename f g; proc f {n} {return REPLACED}; f $n}",
            "namespace eval other {proc f {n} {return OTHER}}; proc f {n} {::other::f $n}",
            "proc f {args} {f {*}$args}",
        ] {
            assert!(
                run_pass_with_dialect(source, profile)
                    .iter()
                    .all(|option| option.code != DiagCode::O122),
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn produced_expression_commands_retain_readonly_self_identity() {
    crate::install_surfaces();
    // Implementation contract: naming.optimiser.original-tail-call-inventory
    // docs/design/analysis/name-resolution-proofs/original-tail-call-inventory.md
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let profile = tcl_registry::model::ingress::static_context_for(dialect)
            .commands()
            .profile()
            .unwrap();
        for source in [
            r#"proc f {n} {expr "\[f 0\]"; f $n}"#,
            r#"interp alias {} a {} f; proc f {n} {expr "\[a 0\]"; f $n}"#,
        ] {
            assert!(
                run_pass_with_dialect(source, profile)
                    .iter()
                    .all(|option| option.code != DiagCode::O122),
                "{dialect}: readonly non-tail self call"
            );
        }
    }
}

#[test]
fn tail_call_bare_variant_fires() {
    crate::install_surfaces();
    let opts = run_pass("proc ::f {n} {f $n}");
    assert!(
        opts.iter()
            .any(|option| option.code == DiagCode::O121 && option.replacement == "tailcall f $n"),
        "{opts:?}"
    );
}

#[test]
fn o121_suppressed_on_pre_8_6_dialects() {
    crate::install_surfaces();
    // `tailcall` is TIP 327 (Tcl 8.6+); pre-8.6 dialects must NOT
    // emit O121.  The body is a single-recursive self-call —
    // O121 would normally fire — but on tcl8.4 / tcl8.5 / f5-irules
    // / cadence-eda-tcl (8.4-based) the suggestion is incorrect
    // (the dialect can't run `tailcall`).
    let src = "proc ::f {n} {f $n}";
    for dialect in [
        "tcl8.4",
        "tcl8.5",
        "f5-irules",
        "f5-iapps",
        "cadence-eda-tcl",
    ] {
        let opts = run_pass_with_dialect(
            src,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O121),
            "O121 must not fire on {dialect}, got {opts:?}",
        );
    }
}

#[test]
fn o121_fires_on_8_6_plus_dialects() {
    crate::install_surfaces();
    let src = "proc ::f {n} {f $n}";
    for dialect in [
        "tcl8.6",
        "tcl9.0",
        "synopsys-eda-tcl",
        "mentor-eda-tcl",
        "expect",
    ] {
        let opts = run_pass_with_dialect(
            src,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        assert!(
            opts.iter()
                .any(|o| o.code == DiagCode::O121 && o.replacement.contains("tailcall")),
            "O121 expected on {dialect}, got {opts:?}",
        );
    }
}

#[test]
fn o122_loop_conversion_still_fires_pre_8_6_for_single_param() {
    crate::install_surfaces();
    let opts = run_pass_with_dialect(
        "proc ::f {n} {f $n}",
        tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
    );
    let option = opts
        .iter()
        .find(|option| option.code == DiagCode::O122)
        .expect("unchanged scalar root needs no newer assignment worker");
    assert!(option.replacement.contains("continue"));
    assert!(!option.replacement.contains("set "));
}

#[test]
fn o122_loop_conversion_suppressed_on_tcl8_4_multi_param() {
    crate::install_surfaces();
    // tcl8.4 doesn't have `lassign` (TIP 57, 8.5+); a multi-param
    // body's O122 rewrite would need `lassign` so it must be
    // suppressed on tcl8.4.
    let src = "proc ::f {a b} {\n    if {$a <= 0} { return 1 }\n    f [expr {$a - 1}] $b\n}";
    let opts = run_pass_with_dialect(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
    );
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O122),
        "O122 must not fire on tcl8.4 multi-param body, got {opts:?}",
    );
}

#[test]
fn non_tail_call_is_not_reported() {
    crate::install_surfaces();
    // The self-call is NOT the last statement — puts follows.
    let opts = run_pass("proc ::f {n} {\n    f $n\n    puts \"done\"\n}");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O121),
        "non-tail call should not fire, got {opts:?}",
    );
}

#[test]
fn tail_call_branch_requires_closed_condition_and_frame_release() {
    crate::install_surfaces();
    // Fixed arity and source spelling do not close an unknown incoming object's release.
    let opts = run_pass("proc fact {n} {if {$n <= 1} {return 1} else {fact [expr {$n - 1}]}}");
    assert!(
        opts.iter()
            .all(|option| !matches!(option.code, DiagCode::O121 | DiagCode::O122))
    );
}

#[test]
fn return_substitution_requires_independent_old_frame_release() {
    crate::install_surfaces();
    // Fixed arity and source spelling do not close an unknown incoming object's release.
    let opts = run_pass("proc fact {n} {return [fact [expr {$n - 1}]]}");
    assert!(
        opts.iter()
            .all(|option| !matches!(option.code, DiagCode::O121 | DiagCode::O122))
    );
}

#[test]
fn o122_loop_conversion_rewrite_when_all_self_calls_are_tail() {
    crate::install_surfaces();
    let opts = run_pass("proc ::fact {} {fact}");
    let opt = opts
        .iter()
        .find(|option| option.code == DiagCode::O122)
        .expect("empty frame has no incoming object release");
    assert!(!opt.hint_only);
    assert!(opt.replacement.contains("while {1}") && opt.replacement.contains("continue"));
}

#[test]
fn o122_unchanged_multi_param_roots_omit_stores() {
    crate::install_surfaces();
    let opts = run_pass("proc ::f {a b} {f $a $b}");
    let opt = opts
        .iter()
        .find(|option| option.code == DiagCode::O122)
        .expect("unchanged roots require no stores");
    assert!(opt.replacement.contains("continue"));
    assert!(!opt.replacement.contains("lassign"));
}

#[test]
fn o122_bracketed_return_arguments_require_original_release_owners() {
    crate::install_surfaces();
    // Fixed arity and source spelling do not close an unknown incoming object's release.
    let opts = run_pass("proc fact {n acc} {return [fact [expr {$n - 1}] [expr {$acc * $n}]]}");
    assert!(
        opts.iter()
            .all(|option| !matches!(option.code, DiagCode::O121 | DiagCode::O122))
    );
}

#[test]
fn o122_gcd_arguments_do_not_prove_incoming_object_class() {
    crate::install_surfaces();
    // Fixed arity and source spelling do not close an unknown incoming object's release.
    let opts = run_pass(
        "proc gcd {a b} {if {$b == 0} {return $a} else {return [gcd $b [expr {$a % $b}]]}}",
    );
    assert!(
        opts.iter()
            .all(|option| !matches!(option.code, DiagCode::O121 | DiagCode::O122))
    );
}

#[test]
fn o122_suppressed_when_tail_call_expands_its_args() {
    crate::install_surfaces();
    // `{*}` makes the runtime word count unknown, so the loop
    // conversion and frame elimination require independent object capabilities.
    let opts = run_pass(
        "proc f {a b} {\n    if {$a == 0} { return $b }\n    return [f {*}[list [expr {$a - 1}] $b]]\n}",
    );
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O122),
        "O122 must not fire on a `{{*}}`-expanded tail call, got {opts:?}",
    );
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O121),
        "unknown expanded values cannot prove frame teardown, got {opts:?}",
    );
}

#[test]
fn o122_suppressed_when_a_self_call_sits_in_a_control_condition() {
    crate::install_surfaces();
    // A condition is not a tail position: the loop body still
    // evaluates it, so the recursion inside it would survive the
    // conversion. Every one of these shapes must keep O122 out.
    for src in [
        "proc f {n} {\n    if {[f $n]} {\n        return [f [expr {$n - 1}]]\n    } else {\n        return $n\n    }\n}",
        "proc f {n} {\n    while {[f $n]} {\n        return [f [expr {$n - 1}]]\n    }\n    return $n\n}",
        "proc f {n} {\n    for {set i 0} {[f $n]} {incr i} {\n        return [f [expr {$n - 1}]]\n    }\n    return $n\n}",
        "proc f {n} {\n    switch [f [expr {$n - 1}]] {\n        0 { return 0 }\n        default { return [f [expr {$n - 2}]] }\n    }\n}",
    ] {
        let opts = run_pass(src);
        assert!(
            opts.iter().all(|o| o.code != DiagCode::O122),
            "O122 must not fire with a self-call in a control condition: {src}\ngot {opts:?}",
        );
    }
}

#[test]
fn o122_braced_same_cell_argument_needs_no_reassignment() {
    crate::install_surfaces();
    let options = run_pass("proc f {n} {f ${n}}");
    let replacement = &options
        .iter()
        .find(|option| option.code == DiagCode::O122)
        .expect("exact unchanged braced variable root")
        .replacement;
    assert!(replacement.contains("continue") && !replacement.contains("set "));
}

#[test]
fn o122_hash_leading_argument_does_not_close_old_object_release() {
    crate::install_surfaces();
    // Fixed arity and source spelling do not close an unknown incoming object's release.
    let opts = run_pass("proc h {tag} {h #stop}");
    assert!(
        opts.iter()
            .all(|option| !matches!(option.code, DiagCode::O121 | DiagCode::O122))
    );
}

#[test]
fn unbounded_original_recursion_keeps_tcl_recursion_limit() {
    crate::install_surfaces();
    // Tcl 9.0.4, recursionlimit 20: the original errors with "too many
    // nested evaluations"; a tailcall runs until the command-count limit.
    let profile = tcl_registry::model::ingress::static_context_for("tcl9.0")
        .commands()
        .profile()
        .unwrap();
    for source in ["proc f {x} {f $x}", "proc f {x} {return [f $x]}"] {
        let options = run_pass_with_dialect(source, profile);
        assert!(
            options
                .iter()
                .all(|option| !matches!(option.code, DiagCode::O121 | DiagCode::O122)),
            "{source}: {options:?}"
        );
    }
}

#[test]
fn o121_bare_call_keeps_its_arguments() {
    crate::install_surfaces();
    let opts = run_pass("proc h {a b} {h $a $b}");
    assert_eq!(
        opts.iter()
            .find(|option| option.code == DiagCode::O121)
            .expect("unchanged whole-object arguments")
            .replacement,
        "tailcall h $a $b"
    );
}

#[test]
fn o121_static_argument_spelling_does_not_close_old_frame_release() {
    crate::install_surfaces();
    let opts = run_pass(r#"proc f {a b c} {f {x y} "q r" {*}{MORE}}"#);
    assert!(
        opts.iter().all(|option| option.code != DiagCode::O121),
        "quoted/static expansion values cannot classify released old formal objects: {opts:?}"
    );
}

#[test]
fn original_frame_observation_and_release_obligations_withdraw_tail_rewrites() {
    crate::install_surfaces();
    // Native proof: naming.optimiser.recursive-frame-level
    // docs/design/analysis/name-resolution-proofs/recursive-frame-level.md
    // Native proof: naming.optimiser.recursive-parent-cell
    // docs/design/analysis/name-resolution-proofs/recursive-parent-cell.md
    // Native proof: naming.optimiser.recursive-unset-observer-frame
    // docs/design/analysis/name-resolution-proofs/recursive-unset-observer-frame.md
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let profile = tcl_registry::model::ingress::static_context_for(name)
            .commands()
            .profile()
            .unwrap();
        for source in [
            "proc f {n} {if {$n <= 0} {return [info level]}; f [expr {$n - 1}]}; f 2",
            "set n 99; proc f {n} {if {$n <= 0} {upvar 1 n parent; return $parent}; f [expr {$n - 1}]}; f 2",
            "proc watch args {}; proc f {} {trace add variable shell unset watch; f}",
            "proc f {} {set shell VALUE; f}",
            "proc watch args {}; proc f {n} {f $n}; trace add execution f enter watch; f 2",
        ] {
            let options = run_pass_with_dialect(source, profile);
            assert!(
                options
                    .iter()
                    .all(|option| !matches!(option.code, DiagCode::O121 | DiagCode::O122)),
                "{name}: frame reach, local shells and observers require independent closure: {source}: {options:?}"
            );
        }
    }
}

#[test]
fn original_changed_formal_objects_require_complete_release_evidence() {
    crate::install_surfaces();
    // Native proof: naming.optimiser.recursive-argument-release-order
    // docs/design/analysis/name-resolution-proofs/recursive-argument-release-order.md
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let profile = tcl_registry::model::ingress::static_context_for(name)
            .commands()
            .profile()
            .unwrap();
        for source in [
            "proc f {n value} {if {$n <= 0} {return DONE}; f [expr {$n - 1}] [make]}; f 2 INITIAL",
            "proc f {value} {f CHANGED}",
            "proc f {n} {if {$n <= 0} {return DONE}; f [expr {$n - 1}]}",
        ] {
            let options = run_pass_with_dialect(source, profile);
            assert!(
                options
                    .iter()
                    .all(|option| !matches!(option.code, DiagCode::O121 | DiagCode::O122)),
                "{name}: known bytes and fixed arity do not prove ordinary release of an incoming object: {source}: {options:?}"
            );
        }
    }
}

#[test]
fn unchanged_original_formal_objects_continue_without_releasing_or_rendering_them() {
    crate::install_surfaces();
    // Implementation contract: naming.optimiser.original-tail-call-inventory
    // docs/design/analysis/name-resolution-proofs/original-tail-call-inventory.md
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let profile = tcl_registry::model::ingress::static_context_for(name)
            .commands()
            .profile()
            .unwrap();
        for source in [
            "proc f {} {f}",
            "proc f {n} {f $n}",
            "proc f {a b} {f $a $b}",
        ] {
            let options = run_pass_with_dialect(source, profile);
            let replacement = &options
                .iter()
                .find(|option| option.code == DiagCode::O122)
                .unwrap_or_else(|| {
                    panic!("{name}: complete unchanged-root transfer: {source}: {options:?}")
                })
                .replacement;
            assert!(replacement.contains("continue"));
            assert!(
                !replacement.contains("lassign") && !replacement.contains("set \""),
                "{name}: unchanged formal objects need no synthetic store: {replacement}"
            );
        }
    }
}

#[test]
fn original_unknown_expansion_cannot_preserve_the_callee() {
    crate::install_surfaces();
    let opts = run_pass("proc f {rest} { f {*}$rest }");
    assert!(
        opts.iter()
            .all(|opt| !matches!(opt.code, DiagCode::O121 | DiagCode::O122))
    );
}

#[test]
fn original_unknown_string_conversion_cannot_preserve_the_callee() {
    crate::install_surfaces();
    let opts = run_pass("proc h {tag} { if {$tag eq \"stop\"} { return $tag }; h #stop }");
    assert!(
        opts.iter()
            .all(|opt| !matches!(opt.code, DiagCode::O121 | DiagCode::O122))
    );
}

#[test]
fn original_rewrite_helpers_require_their_positioned_registry_implementations() {
    crate::install_surfaces();
    for helper in ["while", "return", "continue"] {
        let source = format!(
            "namespace eval N {{ proc {helper} {{args}} {{ error SHADOW }}; proc f {{n}} {{ f $n }} }}"
        );
        let opts = run_pass(&source);
        assert!(
            opts.iter().all(|opt| opt.code != DiagCode::O122),
            "shadowed {helper}: {opts:?}"
        );
    }
    for helper in ["list", "lassign"] {
        let source = format!(
            "namespace eval N {{ proc {helper} {{args}} {{ error SHADOW }}; proc f {{a b}} {{ f $a $b }} }}"
        );
        let opts = run_pass(&source);
        assert!(
            opts.iter().any(|opt| opt.code == DiagCode::O122),
            "unused assignment helper {helper}: {opts:?}"
        );
    }
    let opts =
        run_pass("namespace eval N { proc tailcall {args} {error SHADOW}; proc f {n} {f $n} }");
    assert!(
        opts.iter().all(|opt| opt.code != DiagCode::O121),
        "shadowed tailcall: {opts:?}"
    );
}

#[test]
fn bare_and_return_subst_changed_arguments_need_the_same_release_obligation() {
    crate::install_surfaces();
    for source in [
        r#"proc f {a b c} {f {x y} "q r" $c}"#,
        r#"proc f {a b c} {return [f {x y} "q r" $c]}"#,
    ] {
        let opts = run_pass(source);
        assert!(opts.iter().all(|option| option.code != DiagCode::O122));
    }
}

#[test]
fn o122_skipped_when_arity_mismatch() {
    crate::install_surfaces();
    // Tail-call passes wrong number of args → fold refused.
    let opts = run_pass("proc ::f {a b} { if {$a <= 0} { return 0 } else { f 1 } }");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O122),
        "arity mismatch should suppress O122, got {opts:?}",
    );
}

#[test]
fn o123_accumulator_hint_when_self_call_embedded_in_expr() {
    crate::install_surfaces();
    // Classic accumulator pattern: `return [expr {$n * [fact
    // [expr {$n - 1}]]}]` — the recursive call is nested
    // inside an expression, not in the tail position.
    let opts = run_pass(
        "proc ::fact {n} { if {$n <= 1} { return 1 } else { return [expr {$n * [fact [expr {$n - 1}]]}] } }",
    );
    assert!(
        opts.iter().any(|o| o.code == DiagCode::O123 && o.hint_only),
        "expected O123 accumulator hint, got {opts:?}",
    );
}

#[test]
fn o123_does_not_fire_on_tree_recursion() {
    crate::install_surfaces();
    // `fib` has TWO self-calls in the expression, so it is not a
    // simple accumulator pattern — O123 must not fire.
    let opts = run_pass(
        "proc ::fib {n} { if {$n < 2} { return $n } else { return [expr {[fib [expr {$n - 1}]] + [fib [expr {$n - 2}]]}] } }",
    );
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O123),
        "tree recursion must not emit O123, got {opts:?}",
    );
}

#[test]
fn o123_requires_associative_operator() {
    crate::install_surfaces();
    // A single embedded self-call with no `+`/`*` operator is not an
    // accumulator candidate (e.g. a wrapping `[expr {-[f $n]}]`).
    let opts = run_pass(
        "proc ::g {n} { if {$n <= 0} { return 0 } else { return [expr {-[g [expr {$n - 1}]]}] } }",
    );
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O123),
        "non-associative wrapper must not emit O123, got {opts:?}",
    );
}

#[test]
fn run_passes_dispatches_tail_call() {
    crate::install_surfaces();
    let reg = registry();
    let cu = CompilationUnit::build_for_dialect("proc ::f {} { f }", reg.facts(), false, "tcl8.6");
    let mut ctx = PassContext::with_dialect(
        &cu.source,
        InterproceduralAnalysis::default(),
        reg.profile(),
    );
    ctx.registry = Some(reg.facts());
    ctx.ir_module = Some(&cu.ir_module);
    tcl_compiler::optimiser::run_passes(
        &mut ctx,
        &cu,
        &[tcl_compiler::optimiser::PassId::TailCall],
    );
    assert!(
        ctx.optimisations.iter().any(|o| o.code == DiagCode::O121),
        "expected O121 via run_passes, got {:?}",
        ctx.optimisations,
    );
}

#[test]
fn o122_bracketed_word_geometry_does_not_close_changed_formal_release() {
    crate::install_surfaces();
    let source = "proc ::f {a b} {f [expr {$a - 1}] [expr {$b + $a}]}";
    assert!(
        run_pass(source)
            .iter()
            .all(|option| option.code != DiagCode::O122)
    );
}

#[test]
fn o122_grouped_word_geometry_remains_separate_from_release() {
    crate::install_surfaces();
    let opts = run_pass(r#"proc f {a b c} {f {x y} "q r" $c}"#);
    assert!(opts.iter().all(|option| option.code != DiagCode::O122));
}
