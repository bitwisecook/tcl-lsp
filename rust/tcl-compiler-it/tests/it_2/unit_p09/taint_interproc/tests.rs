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

use self::src_scope::*;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
mod src_scope {
    pub use std::collections::{HashMap, HashSet};
    pub use tcl_binding::command_binding::cfg::Terminator;

    pub use tcl_binding::command_binding::ir::ProcedureId;

    pub use tcl_compiler::taint::TaintLattice;
    pub use tcl_compiler::taint_interproc::*;
}
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_core_types::DiagCode;
use tcl_registry::CommandRegistry;

fn warnings(src: &str) -> Vec<tcl_compiler::taint::TaintWarning> {
    let reg = CommandRegistry::build_default();
    let cu =
        CompilationUnit::build_for(src, reg.facts(), false).with_interprocedural(reg.facts(), None);
    tcl_compiler::taint::find_taint_warnings_for_cu(&cu, reg.facts(), None)
}

#[test]
fn dynamic_original_head_retains_all_actual_summary_dependencies() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = context.commands().profile().unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let source = "proc target {} {return VALUE}\nproc other {} {return OTHER}\nproc caller {command x} {$command $x}\n";
    let cu = CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    assert!(cu.ir_module.source_entry().native_entry.is_none());
    let known = cu
        .ir_module
        .original_source_procedure_bodies()
        .map(|(id, _)| *id)
        .collect::<HashSet<_>>();
    assert_eq!(known.len(), 3);
    let caller = fixture_body(&cu, "::caller");
    let function = cu.function_for_body(Some(caller)).unwrap();
    assert!(
        function
            .cfg
            .blocks
            .values()
            .flat_map(|block| block.statements.iter())
            .any(|statement| {
                statement.tokens().is_some_and(|tokens| {
                    tokens
                        .words()
                        .first()
                        .is_some_and(|head| head.legacy_text().contains("$command"))
                })
            })
    );
    let actual = resolved_callees(&cu, Some(caller), &known, context.commands().facts())
        .into_iter()
        .collect::<HashSet<_>>();
    assert_eq!(actual, known);
}

#[test]
fn summary_dependencies_read_original_static_heads_under_source_grammar() {
    crate::install_surfaces();
    // naming.compiler.original-summary-dependency-source-heads
    // docs/design/analysis/name-resolution-proofs/compiler-original-summary-dependency-source-heads.md
    // Lexical memo dependencies supply no selected command or execution.
    let known: HashSet<_> = ["::foo", "::café", "::ns::local", "::unused"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let config = tcl_lexer::LexerConfig::for_profile(tcl_dialect::DialectProfile::find("tcl8.6"));
    let dependencies = command_subst_callees_with_config(
        r#"return ["foo"] [{café}] [\u0066oo] [local]"#,
        "::ns::caller",
        &known,
        config,
    );
    assert_eq!(dependencies, ["::café", "::foo", "::ns::local"]);
    assert_eq!(
        command_subst_callees_with_config("return [foo; café]", "::ns::caller", &known, config),
        ["::café", "::foo"],
    );
    assert_eq!(
        command_subst_callees_with_config("return []", "::ns::caller", &known, config),
        [] as [std::string::String; 0]
    );
}

#[test]
fn summary_dependencies_keep_original_bracket_data_inert() {
    crate::install_surfaces();
    let known = HashSet::from(["::foo".to_owned(), "::unused".to_owned()]);
    let config = tcl_lexer::LexerConfig::for_profile(tcl_dialect::DialectProfile::find("tcl8.6"));
    assert_eq!(
        command_subst_callees_with_config(
            "while {$value} {incr value}",
            "::caller",
            &known,
            config,
        ),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        command_subst_callees_with_config(
            "puts {[foo]}; return {[unused]}",
            "::caller",
            &known,
            config,
        ),
        [] as [std::string::String; 0]
    );
}

#[test]
fn summary_dependencies_keep_unresolved_and_dialect_residuals() {
    crate::install_surfaces();
    // naming.compiler.original-summary-dependency-source-heads
    // docs/design/analysis/name-resolution-proofs/compiler-original-summary-dependency-source-heads.md
    let known: HashSet<_> = ["::foo", "::other"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let config = tcl_lexer::LexerConfig::for_profile(tcl_dialect::DialectProfile::find("tcl8.6"));
    for source in ["return [$head]", "return [installed_alias]", "return [foo"] {
        assert_eq!(
            command_subst_callees_with_config(source, "::caller", &known, config),
            ["::foo", "::other"],
            "unresolved source dependency: {source}",
        );
    }
    assert_eq!(
        command_subst_callees_with_config(r"return [\U00000066oo]", "::caller", &known, config),
        ["::foo"],
    );
    let older = tcl_lexer::LexerConfig::for_profile(tcl_dialect::DialectProfile::find("tcl8.4"));
    assert_eq!(
        command_subst_callees_with_config(r"return [\U00000066oo]", "::caller", &known, older),
        ["::foo", "::other"],
    );
}

#[test]
fn cross_proc_entry_taint_into_sink_warns() {
    crate::install_surfaces();
    // A tainted argument flowing into a proc parameter and then into a
    // sink inside that proc is reported (cross-proc entry-taint) — the
    // gap interprocedural taint solving closes.
    let src = "proc s {v} { eval $v }\nset x [gets stdin]\ns $x\n";
    let w = warnings(src);
    assert_eq!(w.len(), 1, "expected one cross-proc sink warning: {w:?}");
    assert_eq!(w[0].code, DiagCode::T100);
    assert_eq!(w[0].variable, "v");
    assert_eq!(w[0].sink_command, "eval");
}

#[test]
fn clean_argument_into_proc_does_not_warn() {
    crate::install_surfaces();
    // A clean (literal) argument flowing into the same proc must NOT warn,
    // with or without a release profile; a tainted one must.
    let src = "proc s {v} { eval $v }\ns hello\n";
    assert_eq!(warnings(src), [] as [tcl_compiler::taint::TaintWarning; 0]);
    let tainted = "proc s {v} { eval $v }\ns [gets stdin]\n";
    for release in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        assert_eq!(
            versioned_warnings(src, release),
            [] as [tcl_compiler::taint::TaintWarning; 0],
            "{release}"
        );
        assert!(
            versioned_warnings(tainted, release)
                .iter()
                .any(|finding| finding.code == DiagCode::T100 && finding.variable == "v"),
            "{release}"
        );
    }
}

fn versioned_warnings(src: &str, release: &str) -> Vec<tcl_compiler::taint::TaintWarning> {
    let registry = tcl_registry::model::ingress::static_context_for(release).commands();
    let profile = tcl_registry::model::ingress::resolve_environment(release).analyser_profile();
    let cu = CompilationUnit::build_for_dialect(src, registry.facts(), false, release)
        .with_interprocedural(registry.facts(), Some(profile));
    tcl_compiler::taint::find_taint_warnings_for_cu(&cu, registry.facts(), Some(profile))
}

#[test]
fn original_return_substitution_flows_arguments_into_the_actual_callee() {
    crate::install_surfaces();
    let source = "proc sink {argument} {eval $argument}\n\
            proc wrapper {value} {return [sink $value]}\n\
            set input [gets stdin]\nwrapper $input\n";
    let findings = warnings(source);
    assert!(
        findings.iter().any(|finding| {
            finding.code == DiagCode::T100
                && finding.variable == "argument"
                && finding.sink_command == "eval"
        }),
        "the original returned invocation must taint its actual callee's parameter: {findings:?}"
    );
}

#[test]
fn return_summary_carries_taint_through_callee() {
    crate::install_surfaces();
    // A proc returning its tainted parameter taints the caller's value,
    // which then reaches a sink: exercises the return-summary half.
    let src = "proc id {v} { return $v }\nset x [gets stdin]\neval [id $x]\n";
    let w = warnings(src);
    assert!(
        w.iter()
            .any(|w| w.code == DiagCode::T100 && w.sink_command == "eval"),
        "expected eval injection via return summary: {w:?}"
    );
}

#[test]
fn original_return_lookup_without_a_target_cannot_supply_a_clean_summary() {
    crate::install_surfaces();
    let (context, cu) = crate::unit_support::builders::logical_completion_unit(
        "proc wrapper {} {return [missing]}",
        "tcl8.6",
    );
    let body = *cu.ir_module.procedures.keys().next().unwrap();
    assert!(cu.procedures[&body].cfg.blocks.values().any(|block| {
        matches!(
            &block.terminator,
            Some(Terminator::Return {
                tokens: Some(_),
                value_word: Some(_),
                ..
            })
        )
    }));
    let summary = infer_proc_summary(
        &cu,
        body,
        context.commands().facts(),
        cu.interproc.as_ref(),
        None,
        &HashSet::from([body]),
        &HashMap::new(),
    )
    .expect("actual original wrapper declaration");
    assert_eq!(summary.return_base, TaintLattice::tainted());
}

#[test]
fn source_summary_reborrows_formals_from_its_actual_module_body() {
    crate::install_surfaces();
    let (context, cu) = crate::unit_support::builders::logical_completion_unit(
        "proc defaulted {{value fallback} args} { return $value }",
        "tcl8.6",
    );
    let registry = context.commands();
    let body = *cu.ir_module.procedures.keys().next().unwrap();
    let summary = infer_proc_summary(
        &cu,
        body,
        registry.facts(),
        cu.interproc.as_ref(),
        None,
        &HashSet::from([body]),
        &HashMap::new(),
    )
    .expect("the Module-owned procedure summary is available");
    let formals = summary
        .source_formals
        .clone()
        .expect("the exact retained source procedure supplies its selected ParamList");
    assert_eq!(formals.len(), 2);
    let tcl_binding::signature_scan::formal_parameters::SourceProcedureFormalTopology::Logical(
        logical,
    ) = &formals
    else {
        panic!("Logical source procedure keeps its separate selected topology");
    };
    assert_eq!(logical.parameters()[0].name, "value");
    assert_eq!(logical.parameters()[0].default.as_deref(), Some("fallback"));
    assert_eq!(logical.parameters()[1].name, "args");
    assert_eq!(formals.argument_count_shape().minimum, 0);
    assert_eq!(formals.argument_count_shape().maximum, None);

    assert!(summary.source_formals_required);
    assert_eq!(
        apply_proc_return_summary(&summary, &[TaintLattice::tainted(), TaintLattice::clean()],),
        TaintLattice::tainted(),
        "the actual first formal carries its tainted argument"
    );
}

#[test]
fn self_recursive_proc_taint_summary_converges() {
    crate::install_surfaces();
    // A directly self-recursive proc — `fib` calling itself inside
    // `[expr {[fib …]}]` — has no self-call edge in `direct_calls` (it is
    // buried in a braced `expr`). A worklist that does not re-queue a proc
    // on its own summary change therefore under-converges the interproc
    // taint fixpoint, the debug-only convergence guard panics, and the LSP
    // diagnostic worker publishes nothing. Re-queueing on a proc's own
    // change is what lets the fixpoint settle and the guard hold.
    let reg = CommandRegistry::build_default();
    let src = "proc fib {n} {\n    if {$n < 2} { return $n }\n    return [expr {[fib [expr {$n - 1}]] + [fib [expr {$n - 2}]]}]\n}\nputs \"fib(10) = [fib 10]\"\n";
    let cu =
        CompilationUnit::build_for(src, reg.facts(), false).with_interprocedural(reg.facts(), None);
    // Exercises `converge_summaries_with` and its debug fixpoint guard.
    let _ = solve_interprocedural_taints(&cu, reg.facts(), None);
    // The full taint pass over the same source must also complete cleanly.
    let _ = warnings(src);
}

fn fixture_body(cu: &CompilationUnit, display: &str) -> ProcedureId {
    *cu.ir_module
        .procedures
        .unique_display(display)
        .expect("fixture has one independently retained declaration")
        .0
}

fn summaries_for_unit(
    cu: &CompilationUnit,
    registry: &CommandRegistry,
) -> HashMap<ProcedureId, ProcTaintSummary> {
    converge_summaries_with(
        cu,
        registry.facts(),
        cu.interproc.as_ref(),
        None,
        &mut |unit, id, interproc, known, summaries| {
            infer_proc_summary(
                unit,
                id,
                registry.facts(),
                interproc,
                None,
                known,
                summaries,
            )
            .expect("actual fixture body")
        },
    )
}

fn command_subst_callees_with_config(
    body: &str,
    caller: &str,
    known: &HashSet<String>,
    config: tcl_lexer::LexerConfig,
) -> Vec<String> {
    use std::fmt::Write as _;
    let mut declarations: Vec<_> = known.iter().collect();
    declarations.sort();
    let mut source = String::from("namespace eval ::ns {}\n");
    for name in declarations {
        let _ = writeln!(source, "proc {name} {{}} {{}}");
    }
    let _ = writeln!(source, "proc {caller} {{}} {{{body}}}");
    let registry = CommandRegistry::build_default();
    let cu = CompilationUnit::build_for_with_config(&source, registry.facts(), false, config);
    let known_ids: HashSet<_> = known
        .iter()
        .filter_map(|name| {
            cu.ir_module
                .procedures
                .unique_display(name)
                .map(|(id, _)| *id)
        })
        .collect();
    assert_eq!(
        known_ids.len(),
        known.len(),
        "every dependency fixture retains its actual declaration"
    );
    let ids = if let Some((id, _)) = cu.ir_module.procedures.unique_display(caller) {
        command_subst_callees(&cu, *id, &known_ids, registry.facts())
    } else {
        known_ids.iter().copied().collect()
    };
    let mut displays: Vec<_> = ids
        .into_iter()
        .map(|id| {
            cu.ir_module
                .procedures
                .get(&id)
                .unwrap()
                .qualified_name
                .clone()
        })
        .collect();
    displays.sort();
    displays
}

/// Build the whole-module summary map the way the solver does, so a test
/// can compare summaries rather than only the diagnostics they produce.
fn summaries_for(src: &str) -> HashMap<String, ProcTaintSummary> {
    let reg = CommandRegistry::build_default();
    let cu =
        CompilationUnit::build_for(src, reg.facts(), false).with_interprocedural(reg.facts(), None);
    let mut shown = HashMap::new();
    for (id, summary) in summaries_for_unit(&cu, &reg) {
        let body = cu
            .ir_module
            .procedures
            .get(&id)
            .expect("actual taint fixture body");
        assert!(
            shown.insert(body.qualified_name.clone(), summary).is_none(),
            "authored taint fixture labels must be unique"
        );
    }
    shown
}

#[test]
fn opaque_native_call_cannot_produce_a_clean_constant_return_summary() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        "proc p {value} {return LITERAL}",
        registry.facts(),
        false,
    );
    let id = fixture_body(&unit, "::p");
    let function = unit.procedures.get_mut(&id).unwrap();
    function
        .cfg
        .blocks
        .get_mut(&function.cfg.entry)
        .unwrap()
        .statements
        .push(tcl_binding::command_binding::ir::native_call_for_test(
            b"opaque \xff",
        ));
    let summary = infer_proc_summary(
        &unit,
        id,
        registry.facts(),
        None,
        registry.profile(),
        &HashSet::from([id]),
        &HashMap::new(),
    )
    .expect("actual fixture body");
    assert_eq!(summary.return_base, TaintLattice::tainted());
    assert_eq!(
        apply_proc_return_summary(&summary, &[TaintLattice::clean()]),
        TaintLattice::tainted()
    );
}

#[test]
fn constant_return_prune_yields_the_untainted_summary() {
    crate::install_surfaces();
    // A procedure whose every executable return value is substitution-free
    // cannot carry taint out, so the whole summary is the clean one — with
    // no dataflow solve run at all.
    let summaries = summaries_for("proc lit {a b} { return ok }\n");
    let s = summaries.get("::lit").expect("::lit summarised");
    assert_eq!(*s, ProcTaintSummary::untainted("::lit", &s.params));
    assert_eq!(s.params, vec!["a".to_owned(), "b".to_owned()]);
}

#[test]
fn unread_parameter_scenarios_equal_the_base_return() {
    crate::install_surfaces();
    // `b` is never read, so seeding it cannot change the return: every one
    // of its 17 basis scenarios is exactly `return_base`.
    let summaries = summaries_for("proc half {a b} { return [string cat $a x] }\n");
    let s = summaries.get("::half").expect("::half summarised");
    let (name, values) = s
        .return_by_param_basis
        .iter()
        .find(|(p, _)| p == "b")
        .expect("parameter b recorded");
    assert_eq!(name, "b");
    assert_ne!(values.as_slice(), []);
    assert!(
        values.iter().all(|v| *v == s.return_base),
        "unread parameter must reproduce the base return, got {values:?}"
    );
}

#[test]
fn pruning_preserves_cross_proc_taint_diagnostics() {
    crate::install_surfaces();
    // The end-to-end guarantee: the diagnostics a user sees are unchanged.
    // A passthrough that must still warn…
    let w = warnings("proc id {v} { return $v }\nset x [gets stdin]\neval [id $x]\n");
    assert!(
        w.iter()
            .any(|w| w.code == DiagCode::T100 && w.sink_command == "eval"),
        "passthrough taint must survive the prunes: {w:?}"
    );
    // …and a procedure the constant-return prune skips *entirely* (zero
    // solves) must still produce exactly what the unpruned solver did.
    // The original `eval` operand contains only the selected procedure's
    // clean result. An input read inside that procedure call cannot supply
    // bytes to the outer sink independently of the returned value.
    let src = "proc lit {v} { return safe }\nset x [gets stdin]\neval [lit $x]\n";
    let w = warnings(src);
    assert!(w.is_empty(), "constant result must remain clean: {w:?}");
    let w = warnings("proc lit {v} { return safe }\nset x [gets stdin]\neval [lit $x]$x\n");
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].code, DiagCode::T100);
    assert_eq!(w[0].variable, "x");
    // The summary itself is the clean one — the prune's actual claim.
    let summaries = summaries_for(src);
    let lit = summaries.get("::lit").expect("::lit summarised");
    assert_eq!(*lit, ProcTaintSummary::untainted("::lit", &lit.params));
}

#[test]
fn untainted_param_summary_is_clean() {
    crate::install_surfaces();
    let reg = CommandRegistry::build_default();
    let summary = ProcTaintSummary::untainted("::p", &["a".to_owned(), "b".to_owned()]);
    let _ = &reg;
    // Untainted args → untainted return.
    let out = apply_proc_return_summary(&summary, &[TaintLattice::clean(), TaintLattice::clean()]);
    assert!(!out.is_tainted());
    // Wrong arity → untainted.
    let out = apply_proc_return_summary(&summary, &[TaintLattice::tainted()]);
    assert!(!out.is_tainted());
}
