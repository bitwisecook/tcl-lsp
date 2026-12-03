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

//! Moved from `tcl-compiler/src/optimiser/expr_simplify.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_core_types::DiagCode; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::interprocedural::InterproceduralAnalysis;
use tcl_compiler::optimiser::Optimisation; // p07-parent-use
use tcl_compiler::optimiser::PassContext; // p07-parent-use
use tcl_compiler::optimiser::expr_simplify::*;
use tcl_registry::CommandRegistry;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
}

fn run_pass(source: &str) -> Vec<Optimisation> {
    let registry = registry();
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.dialect = registry.profile();
    ctx.registry = Some(registry.facts());
    ctx.ir_module = Some(&cu.ir_module);
    run(&mut ctx, &cu);
    ctx.optimisations
}

/// Like [`run_pass`] but populates `ctx.command_mutations` from the
/// whole module, the way the real pipeline (`manager::optimise_unit_raw`)
/// does — needed to exercise the `expr`-redefinition trust gate, since
/// a bare `PassContext::new` defaults to "trusts everything".
fn run_pass_with_mutations(source: &str) -> Vec<Optimisation> {
    let reg = registry();
    let cu = CompilationUnit::build_for(source, reg.facts(), false);
    let mut ctx = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    ctx.dialect = reg.profile();
    ctx.registry = Some(reg.facts());
    ctx.ir_module = Some(&cu.ir_module);
    ctx.command_mutations =
        tcl_compiler::command_binding::scan_module_command_mutations(&cu.ir_module, reg.facts());
    run(&mut ctx, &cu);
    ctx.optimisations
}

#[test]
fn original_expression_candidates_follow_consumed_source_without_native_edits() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let registry = context.commands();
    let unit = CompilationUnit::build_with_analysis_input(
        "set result [expr {2 + 0}]",
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    let statement = unit.ir_module.top_level.statements.last().unwrap();
    assert!(matches!(statement, Statement::AssignExpr { .. }));
    assert!(statement.tokens().is_none());
    assert!(
        unit.ir_module
            .top_level
            .retained_source_tokens_for_statement(statement)
            .is_some()
    );
    assert!(unit.ir_module.source_entry().native_entry.is_none());
    let collect = |unit: &CompilationUnit| {
        let mut ctx = PassContext::with_dialect(
            &unit.source,
            tcl_compiler::interprocedural::InterproceduralAnalysis::default(),
            Some(profile),
        );
        ctx.registry = Some(registry.facts());
        ctx.ir_module = Some(&unit.ir_module);
        run(&mut ctx, unit);
        ctx.optimisations
            .into_iter()
            .filter(|row| row.code == DiagCode::O110)
            .collect::<Vec<_>>()
    };
    let candidates = collect(&unit);
    assert!(
        !candidates.is_empty(),
        "consumed Logical source keeps its candidate"
    );
    assert!(
        candidates
            .iter()
            .all(|row| row.hint_only && row.replacement.is_empty())
    );
    let mut missing = unit.clone();
    missing.ir_module.source_metadata_input = None;
    assert_eq!(collect(&missing).len(), 0);
}

#[test]
fn constant_expr_folds_to_literal() {
    crate::install_surfaces();
    let opts = run_pass("expr {1 + 2}");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O101 && o.replacement == "3"),
        "expected O101 fold, got {opts:?}",
    );
}

#[test]
fn nested_expr_unwrap() {
    crate::install_surfaces();
    // `expr {[expr {$x + 1}]}` — the outer expr body is
    // `[expr {$x + 1}]`, which is a redundant wrapper.
    let opts = run_pass("expr {[expr {$x + 1}]}");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O115 && o.replacement.contains("$x + 1")),
        "expected O115 unwrap, got {opts:?}",
    );
}

#[test]
fn scoped_standalone_nested_expr_uses_original_normalisation_receipt() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    let source = "proc f {x} {expr {[expr {$x * 2}]}}";
    assert!(run_pass_with_mutations(source).iter().any(|optimisation| {
        optimisation.code == DiagCode::O115
            && !optimisation.hint_only
            && optimisation.replacement == "expr {$x * 2}"
    }));
    for suffix in [
        "; set ::auto_index(unknown_future_entry) {source lib.tcl}; unknown_future_entry",
        "; trace add execution expr enter callback",
        "; rename expr saved; proc expr args {return changed}",
    ] {
        assert!(
            run_pass_with_mutations(&format!("{source}{suffix}"))
                .iter()
                .all(|optimisation| optimisation.code != DiagCode::O115)
        );
    }
}

#[test]
fn variable_expression_produces_nothing() {
    crate::install_surfaces();
    let opts = run_pass("expr {$x + 1}");
    assert!(
        opts.iter()
            .all(|o| o.code != DiagCode::O101 && o.code != DiagCode::O115),
        "unexpected rewrite: {opts:?}",
    );
}

#[test]
fn renamed_expr_is_not_folded() {
    crate::install_surfaces();
    // FP guard: once `expr` has been renamed anywhere in the module,
    // `expr {1 + 2}` no longer means "evaluate the arithmetic
    // expression" — it means "call whatever `expr` now resolves to"
    // (here, nothing — the builtin was moved to `real_expr`). O101
    // must not fold it as if the builtin were still in place.
    let opts = run_pass_with_mutations("rename expr real_expr\nexpr {1 + 2}");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O101),
        "must not fold a renamed expr: {opts:?}",
    );
}

#[test]
fn ordinary_mathfunc_call_still_folds() {
    crate::install_surfaces();
    // TN/control: no override present — abs(-5) folds as usual.
    let opts = run_pass("expr {abs(-5)}");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O101 && o.replacement == "5"),
        "expected O101 fold of abs(-5), got {opts:?}",
    );
}

#[test]
fn aliased_mathfunc_uses_actual_implicit_dispatch() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = registry().project_for_profile(profile);
    let source = "rename ::tcl::mathfunc::abs saved\ninterp alias {} ::tcl::mathfunc::abs {} list BOX\nexpr {abs(-3)}";
    let cu = CompilationUnit::build_for(source, registry.facts(), false);
    let mut context = PassContext::new(&cu.source, InterproceduralAnalysis::default());
    context.dialect = Some(profile);
    context.registry = Some(registry.facts());
    context.ir_module = Some(&cu.ir_module);
    context.command_mutations = tcl_compiler::command_binding::scan_module_command_mutations(
        &cu.ir_module,
        registry.facts(),
    );
    run(&mut context, &cu);
    assert!(
        context
            .optimisations
            .iter()
            .all(|rewrite| rewrite.code != DiagCode::O101),
        "native implicit call returns BOX -3, not stock abs: {:?}",
        context.optimisations,
    );
}

#[test]
fn native_math_alias_resolves_its_terminal_implementation_before_folding() {
    crate::install_surfaces();
    let source =
        "interp alias {} ::tcl::mathfunc::chosen {} ::tcl::mathfunc::abs; expr {chosen(-3)}";
    let rewrites = run_pass(source);
    assert!(
        rewrites
            .iter()
            .any(|rewrite| rewrite.code == DiagCode::O101 && rewrite.replacement == "3"),
        "the actual native alias call returns 3: {rewrites:?}"
    );
}

#[test]
fn frozen_math_alias_prefix_bytes_do_not_prove_object_coercion_is_unobserved() {
    crate::install_surfaces();
    let source = "set prefix [list -3]; interp alias {} ::tcl::mathfunc::chosen {} ::tcl::mathfunc::abs $prefix; expr {chosen()}";
    let rewrites = run_pass(source);
    assert!(
        rewrites
            .iter()
            .all(|rewrite| rewrite.code != DiagCode::O101)
    );
}

#[test]
fn later_mathfunc_replacement_does_not_poison_the_prior_native_call() {
    crate::install_surfaces();
    let source = "expr {abs(-3)}\nproc ::tcl::mathfunc::abs {x} {return LATER}\nexpr {abs(-3)}";
    let rewrites = run_pass(source);
    let folded = rewrites
        .iter()
        .filter(|rewrite| rewrite.code == DiagCode::O101)
        .collect::<Vec<_>>();
    assert_eq!(
        folded.len(),
        1,
        "only the reached stock invocation folds: {rewrites:?}"
    );
    assert_eq!(folded[0].replacement, "3");
    assert_eq!(folded[0].span.start(), 0);
}

#[test]
fn namespace_mathfunc_override_is_selected_before_folding() {
    crate::install_surfaces();
    let rewrites = run_pass(
        "namespace eval N {namespace eval tcl::mathfunc {}; proc tcl::mathfunc::abs {x} {return LOCAL}; expr {abs(-3)}}",
    );
    assert!(
        rewrites
            .iter()
            .all(|rewrite| rewrite.code != DiagCode::O101),
        "actual local math handler must be preserved: {rewrites:?}"
    );
}

#[test]
fn shadowed_mathfunc_call_is_not_folded() {
    crate::install_surfaces();
    // FP guard: `proc ::tcl::mathfunc::abs` shadows the builtin `abs`
    // math function everywhere in the module — O101 must not fold
    // `abs(-5)` to `5` using builtin semantics that no longer apply.
    let opts = run_pass("proc ::tcl::mathfunc::abs {x} { return 999 }\nexpr {abs(-5)}");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O101),
        "must not fold a shadowed math function: {opts:?}",
    );
}

#[test]
fn shadowed_mathfunc_in_assign_expr_is_not_folded() {
    crate::install_surfaces();
    // Same guard, `set x [expr {…}]` form.
    let opts = run_pass("proc ::tcl::mathfunc::abs {x} { return 999 }\nset v [expr {abs(-5)}]");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O101),
        "must not fold a shadowed math function in AssignExpr: {opts:?}",
    );
}

#[test]
fn ordinary_expr_still_folds_under_mutation_scan() {
    crate::install_surfaces();
    // TN/TP control: a module with *no* rename/alias touching `expr`
    // still folds normally even when `command_mutations` is populated
    // from a real scan (proves the gate isn't over-broad).
    let opts = run_pass_with_mutations("expr {1 + 2}");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O101 && o.replacement == "3"),
        "expected O101 fold under an unrelated mutation scan, got {opts:?}",
    );
}

#[test]
fn renamed_expr_nested_unwrap_is_not_rewritten() {
    crate::install_surfaces();
    // FP guard: the O115 redundant-nested-expr unwrap also assumes
    // both layers of `[expr {…}]` are builtin calls.
    let opts = run_pass_with_mutations("rename expr real_expr\nexpr {[expr {$x + 1}]}");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O115),
        "must not unwrap through a renamed expr: {opts:?}",
    );
}

#[test]
fn run_passes_dispatches_expr_simplify() {
    crate::install_surfaces();
    let registry = registry();
    let cu = CompilationUnit::build_for("expr {1 + 2}", registry.facts(), false);
    let mut ctx = crate::unit_p07::optimiser::pass_context::build_pass_context(
        &cu,
        &registry,
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    );
    tcl_compiler::optimiser::run_passes(
        &mut ctx,
        &cu,
        &[tcl_compiler::optimiser::PassId::ExprSimplify],
    );
    assert!(
        ctx.optimisations.iter().any(|o| o.code == DiagCode::O101),
        "expected O101 via run_passes, got {:?}",
        ctx.optimisations,
    );
}

#[test]
fn full_expression_folds_retain_the_native_result_protocol() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let owner = tcl_registry::model::ingress::static_context_for(dialect);
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        for source in [
            "set result [expr {2+2}]; puts $result",
            "proc f {} {return [expr {2+2}]}; puts [f]",
            "expr {2+2}",
        ] {
            let findings = tcl_compiler::optimiser::optimise_raw_for_profile(
                source,
                owner.commands().facts(),
                Some(profile),
            );
            assert!(
                findings
                    .iter()
                    .all(|finding| finding.code != DiagCode::O101),
                "{dialect}: contents cannot replace native result instructions: {findings:?}"
            );
        }
    }
}

/// Issue #1962: the expression rewriters reached a `set` body but not a
/// `return` one, so `return [expr {$r ** 2}]` was left alone while
/// `set v [expr {$r ** 2}]` became `set v [expr {$r * $r}]`.
///
/// Asserted as an *agreement* between the two statement shapes rather
/// than as a fixed expectation, since that is the property the issue
/// asks for and it cannot drift apart silently.
#[test]
fn return_and_set_bodies_agree_on_expression_rewrites_issue_1962() {
    crate::install_surfaces();
    let codes = |src: &str| -> Vec<String> {
        tcl_compiler::optimiser::optimise_raw_for_profile(
            src,
            tcl_registry::CommandRegistry::build_default().facts(),
            Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        )
        .iter()
        .map(|o| o.code.to_string())
        .collect()
    };

    // Strength reduction, the issue's own example. Both shapes rewrite,
    // and both report the same code.
    assert_eq!(
        codes("proc square {r} {\n    return [expr {$r ** 2}]\n}\n"),
        vec!["O110".to_owned()],
        "return shape",
    );
    assert_eq!(
        codes("proc square {r} {\n    set v [expr {$r ** 2}]\n    return $v\n}\n"),
        vec!["O110".to_owned()],
        "set shape",
    );

    // The type guard is real in both, and permissive-when-absent is the
    // trap: `expr {$x + 0}` raises on a non-numeric `$x` while
    // `expr {$x}` returns the string, so dropping `+ 0` needs a proof.
    assert!(
        codes("proc id {x} {\n    return [expr {$x + 0}]\n}\n").is_empty(),
        "an unproven operand must not lose `+ 0` in a return",
    );
    assert!(
        codes("proc id {x} {\n    set v [expr {$x + 0}]\n    return $v\n}\n").is_empty(),
        "nor in a set",
    );
    // Mathematical numeric contents do not establish an already numeric
    // shared object; a pooled source string still needs its conversion.
    assert_eq!(
        codes("proc n {x} {\n    set x 4\n    return [expr {$x + 0}]\n}\n"),
        [] as [String; 0],
    );
    // Already numeric inputs permit a numeric-result operation rewrite;
    // they do not permit returning the existing operand instead of the
    // separately produced result object.
    let source = "proc n {} {set x [expr {4}]; return [expr {$x ** 2}]}";
    let findings = tcl_compiler::optimiser::optimise_raw_for_profile(
        source,
        tcl_registry::CommandRegistry::build_default().facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    );
    assert!(
        findings.iter().any(|finding| finding.code == DiagCode::O110
            && !finding.hint_only
            && !finding.replacement.is_empty()),
        "native numeric producer must permit the actual edit: {findings:?}"
    );
    let pooled = tcl_compiler::optimiser::optimise_raw_for_profile(
        "proc n {} {set x [expr {2 + 2}]; return [expr {$x ** 2}]}",
        tcl_registry::CommandRegistry::build_default().facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    );
    assert!(
        pooled
            .iter()
            .filter(|finding| finding.code == DiagCode::O110)
            .all(|finding| finding.hint_only && finding.replacement.is_empty())
    );
    assert!(
        codes("set x [expr {2 + 2}]; set result [expr {$x + 0}]; llength $result; puts [tcl::unsupported::representation $x]")
            .iter()
            .all(|code| code != "O110"),
        "numeric input proof cannot introduce result sharing observed by later conversion"
    );
    let unknown = tcl_compiler::optimiser::optimise_raw_for_profile(
        "proc square {r} {return [expr {$r ** 2}]}",
        tcl_registry::CommandRegistry::build_default().facts(),
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
    );
    assert!(
        unknown
            .iter()
            .filter(|finding| finding.code == DiagCode::O110)
            .all(|finding| finding.hint_only && finding.replacement.is_empty())
    );

    // A command substitution may have side effects, so the rewrite must
    // not move around one.
    assert!(
        codes("proc s {x} {\n    return [expr {[llength $x] ** 2}]\n}\n").is_empty(),
        "a command substitution blocks the rewrite",
    );

    // A known constant result retains its native allocation/pool protocol.
    // The nested-wrapper diagnostic remains owned by propagation.
    assert_eq!(
        codes("proc c {} {\n    return [expr {1 + 2}]\n}\n"),
        [] as [String; 0],
        "constant contents do not license replacing the native result",
    );
    assert_eq!(
        codes("proc d {x} {\n    return [expr {[expr {$x * 2}]}]\n}\n"),
        vec!["O115".to_owned()],
        "nested unwrap stays single-reported",
    );
}
