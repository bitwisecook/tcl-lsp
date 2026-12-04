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

//! Moved from `tcl-compiler/src/native_integer_proof.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_cmd_core::partial_value::Interval;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_lowering::ssa::SsaSourceView;
use tcl_model::semantic_optimisation::SemanticOptimisationConfig;
use tcl_model::semantic_optimisation::SemanticOptimisationPassId;
use tcl_native_plan::common_aot_plan::CommonAotEnvironment;
use tcl_native_plan::common_aot_plan::CommonAotProofPlan;
use tcl_native_plan::common_aot_plan::DirectProcDecision;
use tcl_native_plan::native_integer_proof::*;
use tcl_registry::CommandRegistry;
use tcl_registry::model::semantic::SemanticContext;

fn prove_native_integer_adds(
    unit: &CompilationUnit,
    function: &str,
    registry: tcl_registry::facts::FactView<'_>,
    optimisations: SemanticOptimisationConfig,
    policy: NativeIntegerPolicy,
    common_plan: &CommonAotProofPlan,
) -> NativeIntegerProof {
    let body_id = unit.function(function).expect("function unit").body_id;
    prove_native_integer_adds_for_body(unit, body_id, registry, optimisations, policy, common_plan)
}

fn native_unit(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> crate::unit_support::native_entry::RetainedNativeUnit {
    let (owner, captured) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(dialect);
    let entry = tcl_binding::command_binding::SourceAnalysisEntry {
        native_entry: Some(std::sync::Arc::new(captured)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(dialect)),
        native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
            mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
            ..Default::default()
        },
        ..tcl_binding::command_binding::SourceAnalysisEntry::default()
    };
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for_profile(dialect)
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        dialect,
        dialect,
        context,
        tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
    );
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
            dialect: Some(dialect),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        &input,
    );
    crate::unit_support::native_entry::RetainedNativeUnit::new(unit, owner)
}

fn prove(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    optimisations: SemanticOptimisationConfig,
    policy: NativeIntegerPolicy,
) -> NativeIntegerProof {
    let registry = tcl_registry::model::ingress::static_context_for_profile(dialect).commands();
    let unit = native_unit(source, dialect, registry);
    let plan = CommonAotProofPlan::build(
        &unit,
        registry.facts(),
        Some(SemanticContext::for_profile(dialect)),
        optimisations,
        CommonAotEnvironment::Hosted,
    );
    prove_native_integer_adds(
        &unit,
        "::add",
        registry.facts(),
        optimisations,
        policy,
        &plan,
    )
}

fn checked_i64() -> NativeIntegerPolicy {
    NativeIntegerPolicy::new(
        NativeIntegerWidth::I64,
        NativeOverflowPolicy::CheckedBoxedFallback,
    )
}

fn enabled() -> SemanticOptimisationConfig {
    SemanticOptimisationConfig::new()
        .with_enabled(SemanticOptimisationPassId::DirectProc)
        .with_enabled(SemanticOptimisationPassId::NativeInteger)
}

fn one_decision(proof: NativeIntegerProof) -> NativeAddDecision {
    let NativeIntegerProof::Analysed(mut decisions) = proof else {
        panic!("expected analysed proof, got {proof:?}");
    };
    assert_eq!(decisions.len(), 1);
    decisions.remove(0)
}

const ADD_BODY: &str = "proc add {b c} { return [expr {$b + $c}] }\n";

#[test]
fn native_integer_consumer_retains_implicit_math_validation_obligation() {
    crate::install_surfaces();
    let dialect = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(dialect).commands();
    let mut unit = native_unit(
        "proc add {b c} {return [expr {$b+$c}]}\nadd 2 4\nexpr {abs(-3)}",
        dialect,
        registry,
    );
    let proof = unit
        .ir_module
        .top_level
        .facts
        .implicit_math_invocations
        .first()
        .unwrap()
        .clone();
    {
        let id = fixture_id(&unit.procedures, "::add");
        unit.procedures.get_mut(&id)
    }
    .unwrap()
    .cfg
    .facts
    .required_math_invocations
    .push(proof);
    let plan = CommonAotProofPlan::build(
        &unit,
        registry.facts(),
        Some(SemanticContext::for_profile(dialect)),
        enabled(),
        CommonAotEnvironment::Hosted,
    );
    assert_eq!(
        prove_native_integer_adds(
            &unit,
            "::add",
            registry.facts(),
            enabled(),
            checked_i64(),
            &plan
        ),
        NativeIntegerProof::MathBindingPrerequisiteRequired,
    );
    let direct = plan.direct_calls().collect::<Vec<_>>();
    assert_eq!(direct.len(), 1);
    assert!(direct.into_iter().all(|(_, decision)| matches!(
        decision,
        DirectProcDecision::Declined(
            tcl_native_plan::common_aot_plan::DirectProcDecline::MathBindingPrerequisiteRequired
        )
    )));
}

#[test]
fn proof_is_default_off() {
    crate::install_surfaces();
    let proof = prove(
        &format!("{ADD_BODY}set d 20\nset e 22\nadd $d $e\n"),
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        SemanticOptimisationConfig::new().with_enabled(SemanticOptimisationPassId::DirectProc),
        NativeIntegerPolicy::default(),
    );
    assert_eq!(proof, NativeIntegerProof::Disabled);
}

#[test]
fn def_use_physical_queries_use_the_actual_native_function_inventory() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let unit = native_unit(&format!("{ADD_BODY}add 2 4\n"), profile, registry);
    assert!(unit.ir_module.source_entry().native_entry.is_some());
    let id = fixture_id(&unit.procedures, "::add");
    let function = unit.function_for_body(Some(id)).unwrap();
    let return_blocks = function
        .cfg
        .blocks
        .iter()
        .filter(|(_, block)| {
            matches!(
                block.terminator,
                Some(tcl_binding::command_binding::cfg::Terminator::Return { .. })
            )
        })
        .map(|(id, _)| *id)
        .collect::<Vec<_>>();
    assert_eq!(
        return_blocks.len(),
        1,
        "one actual return frame for the fixture"
    );
    let symbol = function
        .ssa
        .var_symbol_at_terminator(return_blocks[0], "b")
        .unwrap();
    let cell = function.ssa.cell_key(symbol).unwrap();
    let graph_chain = function.def_use.chain_for(symbol, 0).unwrap();
    let physical_chain = function
        .def_use
        .chain_for_cell(&function.ssa, cell, 0)
        .unwrap();
    assert!(std::ptr::eq(graph_chain, physical_chain));
    assert_eq!(function.def_use.cell_key(&function.ssa, symbol), Some(cell));
    let shared = function.def_use.clone();
    assert!(std::sync::Arc::ptr_eq(&function.def_use, &shared));
    assert_eq!(
        shared.physical_value_key(&function.ssa, graph_chain.key),
        Some((cell.clone(), 0))
    );
}

#[test]
fn closed_world_add_proves_ssa_ranges_and_no_overflow() {
    crate::install_surfaces();
    let decision = one_decision(prove(
        &format!("{ADD_BODY}set d 2\nset e 4\nputs [add $d $e]\n"),
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    ));
    let NativeAddDecision::Proven(evidence) = decision else {
        panic!("expected proof, got {decision:?}");
    };
    assert_eq!(evidence.left.range, tcl_analysis::intervals::constant(2));
    assert_eq!(evidence.right.range, tcl_analysis::intervals::constant(4));
    assert_eq!(
        evidence.result_interval,
        Some(tcl_analysis::intervals::constant(6))
    );
    assert_eq!(evidence.execution, NativeAddExecution::OverflowImpossible);
    assert_eq!(
        evidence.left.source,
        NativeRangeSource::BindingSafeDirectCaller
    );
    assert_eq!(evidence.site.result, NativeAddResult::FunctionReturn);
    assert_ne!(
        evidence.composition.direct_calls,
        [] as [tcl_native_plan::common_aot_plan::DirectCallSiteId; 0]
    );
    assert!(evidence.composition.requires_frame_plan);
    assert!(
        evidence
            .composition
            .requires_internal_operation_guard_or_sealed_policy
    );
}

fn assert_captured_writer_uses_original_point_tokens(
    caller: &tcl_compiler::compilation_unit::FunctionUnit,
    view: SsaSourceView<'_>,
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    argument: usize,
    config: tcl_lexer::LexerConfig,
    registry: &CommandRegistry,
) {
    let nested = tcl_analysis::value_shapes::command_substitution_tokens(
        &tokens.words()[1],
        Some(tokens),
        config,
    )
    .unwrap();
    let contents = view
        .read_word_contents(&nested[0].words()[argument + 1], registry.facts())
        .unwrap();
    let [(block, index)] = contents.writes.as_slice() else {
        panic!("one original earlier argv-value writer");
    };
    let writer = &caller.ssa.blocks[block].statements[*index];
    assert!(
        writer
            .statement
            .tokens()
            .and_then(|tokens| tokens.source_binding())
            .is_none()
    );
    assert!(
        SsaSourceView::at_statement(&caller.ssa, *block, *index)
            .source_tokens()
            .and_then(|tokens| tokens.source_binding())
            .is_some()
    );
}

#[test]
fn native_integer_does_not_bypass_disabled_direct_proc() {
    crate::install_surfaces();
    let optimisations =
        SemanticOptimisationConfig::new().with_enabled(SemanticOptimisationPassId::NativeInteger);
    let decision = one_decision(prove(
        &format!("{ADD_BODY}set d 2\nset e 4\nputs [add $d $e]\n"),
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        optimisations,
        checked_i64(),
    ));
    assert!(matches!(
        decision,
        NativeAddDecision::Declined {
            reason: NativeIntegerDeclineReason::MissingDirectProcEvidence,
            ..
        }
    ));
}

#[test]
fn multiple_direct_callers_join_ranges_conservatively() {
    crate::install_surfaces();
    let source = format!("{ADD_BODY}set d 1\nset e 2\nadd $d $e\nset d 3\nset e 4\nadd $d $e\n");
    let decision = one_decision(prove(
        &source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    ));
    let NativeAddDecision::Proven(evidence) = decision else {
        panic!("expected joined proof, got {decision:?}");
    };
    assert_eq!(
        evidence.left.range,
        Interval {
            lo: Some(1),
            hi: Some(3)
        }
    );
    assert_eq!(
        evidence.right.range,
        Interval {
            lo: Some(2),
            hi: Some(4)
        }
    );
    assert_eq!(
        evidence.result_interval,
        Some(Interval {
            lo: Some(3),
            hi: Some(7)
        })
    );
    for operand in [&evidence.left, &evidence.right] {
        let NativeOperandIdentity::IncomingSlot(incoming) = &operand.identity else {
            panic!("distinct activations must retain a logical input proof: {operand:?}");
        };
        assert!(incoming.cells.len() >= 2);
    }
}

#[test]
fn native_integer_requires_entry_call_and_selected_expression_handler() {
    crate::install_surfaces();
    let dialect = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(dialect).commands();
    let missing_entry = CompilationUnit::build_for_profile(
        &format!("{ADD_BODY}add 1 2"),
        registry.facts(),
        false,
        dialect,
    );
    let missing_plan = CommonAotProofPlan::build(
        &missing_entry,
        registry.facts(),
        Some(SemanticContext::for_profile(dialect)),
        enabled(),
        CommonAotEnvironment::Hosted,
    );
    let NativeIntegerProof::Analysed(decisions) = prove_native_integer_adds(
        &missing_entry,
        "::add",
        registry.facts(),
        enabled(),
        checked_i64(),
        &missing_plan,
    ) else {
        panic!("expected analysed missing-entry refusal")
    };
    assert!(
        decisions
            .iter()
            .all(|decision| !matches!(decision, NativeAddDecision::Proven(_)))
    );
    for source in [
        ADD_BODY.to_owned(),
        format!("rename expr {{}}; proc expr args {{return CUSTOM}}; {ADD_BODY}add 1 2"),
        format!("{ADD_BODY}set target [mystery]; $target 1 2"),
    ] {
        let NativeIntegerProof::Analysed(decisions) =
            prove(&source, dialect, enabled(), checked_i64())
        else {
            panic!("expected analysed selected-entry refusal: {source}")
        };
        assert!(
            decisions
                .iter()
                .all(|decision| !matches!(decision, NativeAddDecision::Proven(_))),
            "{source}: {decisions:?}"
        );
    }
}

#[test]
fn different_literal_callers_join_their_captured_ranges_without_uniform_seeds() {
    crate::install_surfaces();
    let source = format!("{ADD_BODY}add 1 2; add 3 4");
    let decision = one_decision(prove(
        &source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    ));
    let NativeAddDecision::Proven(evidence) = decision else {
        panic!("expected captured caller range join, got {decision:?}");
    };
    assert_eq!(
        evidence.left.range,
        Interval {
            lo: Some(1),
            hi: Some(3)
        }
    );
    assert_eq!(
        evidence.right.range,
        Interval {
            lo: Some(2),
            hi: Some(4)
        }
    );
    assert_eq!(
        evidence.result_interval,
        Some(Interval {
            lo: Some(3),
            hi: Some(7)
        })
    );
}

#[test]
fn a_declined_caller_refuses_the_selected_sites_as_the_whole_caller_set() {
    crate::install_surfaces();
    // The call inside `::risky` reaches `::add` with operands no selected
    // site carries, but its candidate declines (`ExceptionalControlFlow`)
    // and the arity gate cannot see it: it supplies the same two arguments
    // the selected site does.  Joining only `add $d $e` would publish a
    // [2,2]/[4,4] operand range the procedure does not actually have.
    let source = format!(
        "{ADD_BODY}proc risky {{}} {{ try {{ add 100 200 }} on error {{}} {{}} }}\n\
         set d 2\nset e 4\nputs [add $d $e]\n"
    );
    let decision = one_decision(prove(
        &source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    ));
    assert!(
        matches!(
            decision,
            NativeAddDecision::Declined {
                reason: NativeIntegerDeclineReason::MissingDirectProcEvidence,
                ..
            }
        ),
        "an unselected caller must refuse the proof, got {decision:?}"
    );
}

#[test]
fn wide_overflow_requires_explicit_checked_boxed_fallback() {
    crate::install_surfaces();
    let source = format!("{ADD_BODY}add 9223372036854775807 1\n");
    let strict = one_decision(prove(
        &source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        NativeIntegerPolicy::new(
            NativeIntegerWidth::I64,
            NativeOverflowPolicy::ProveImpossible,
        ),
    ));
    assert!(matches!(
        strict,
        NativeAddDecision::Declined {
            reason: NativeIntegerDeclineReason::OverflowNotExcluded,
            ..
        }
    ));

    let checked = one_decision(prove(
        &source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    ));
    let NativeAddDecision::Proven(evidence) = checked else {
        panic!("expected checked proof, got {checked:?}");
    };
    assert_eq!(evidence.result_interval, None);
    assert_eq!(
        evidence.execution,
        NativeAddExecution::CheckedWithBoxedFallback
    );
}

#[test]
fn bignum_operand_never_enters_native_path() {
    crate::install_surfaces();
    let decision = one_decision(prove(
        &format!("{ADD_BODY}add 9223372036854775808 1\n"),
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    ));
    assert!(matches!(
        decision,
        NativeAddDecision::Declined {
            reason: NativeIntegerDeclineReason::BignumOperand,
            ..
        }
    ));
}

#[test]
fn dynamic_caller_declines_parameter_range() {
    crate::install_surfaces();
    let proof = prove(
        &format!("{ADD_BODY}set target [lindex $argv 0]\n$target 20 22\n"),
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    );
    let NativeIntegerProof::Analysed(decisions) = proof else {
        panic!("expected analysed owner projection, got {proof:?}");
    };
    // An unknown dispatch cannot license either a native operation or a
    // reconstructed arithmetic candidate in a body with unknown entry.
    assert!(
        decisions
            .iter()
            .all(|decision| !matches!(decision, NativeAddDecision::Proven(_)))
    );
}

#[test]
fn a_formal_spelling_retargeted_to_a_global_cannot_inherit_its_caller_range() {
    crate::install_surfaces();
    let proof = prove(
        "set ::b 100; proc add {b c} {unset b; global b; return [expr {$b + $c}]}; add 5 7",
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    );
    let NativeIntegerProof::Analysed(decisions) = proof else {
        panic!("expected analysed owner projection, got {proof:?}");
    };
    for decision in decisions {
        if let NativeAddDecision::Proven(evidence) = decision {
            assert_ne!(
                evidence.left.source,
                NativeRangeSource::BindingSafeDirectCaller
            );
            assert_eq!(evidence.left.range, tcl_analysis::intervals::constant(100));
            assert_eq!(
                evidence.result_interval,
                Some(tcl_analysis::intervals::constant(107))
            );
        }
    }
}

#[test]
fn resolved_computed_caller_retains_exact_captured_range_evidence() {
    crate::install_surfaces();
    let decision = one_decision(prove(
        &format!("{ADD_BODY}set target add\n$target 20 22\n"),
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    ));
    assert!(
        matches!(decision, NativeAddDecision::Proven(_)),
        "{decision:?}"
    );
}

#[test]
fn variable_trace_declines_even_with_literal_callers() {
    crate::install_surfaces();
    let source = "proc cb args {}\n\
                  proc add {a b} { trace add variable a read cb; \
                  set result [expr {$a + $b}]; return $result }\n\
                  add 20 22\n";
    let proof = prove(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    );
    // A traced native operand may remain a generic invocation before
    // candidate extraction. Neither absence nor an explicit refusal may
    // donate a native addition proof.
    let NativeIntegerProof::Analysed(decisions) = &proof else {
        panic!("expected analysed refusal, got {proof:?}");
    };
    assert!(
        decisions
            .iter()
            .all(|decision| matches!(decision, NativeAddDecision::Declined { .. })),
        "{proof:?}"
    );
    let untraced = source.replace("trace add variable a read cb;", "");
    assert!(matches!(
        one_decision(prove(
            &untraced,
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            enabled(),
            checked_i64(),
        )),
        NativeAddDecision::Proven(_)
    ));
}

#[test]
fn caller_literals_follow_the_registry_dialect() {
    crate::install_surfaces();
    let source = format!("{ADD_BODY}add 010 1\n");
    let tcl8 = one_decision(prove(
        &source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        enabled(),
        checked_i64(),
    ));
    let tcl9 = one_decision(prove(
        &source,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        enabled(),
        checked_i64(),
    ));
    let NativeAddDecision::Proven(tcl8) = tcl8 else {
        panic!("expected Tcl 8 proof, got {tcl8:?}");
    };
    let NativeAddDecision::Proven(tcl9) = tcl9 else {
        panic!("expected Tcl 9 proof, got {tcl9:?}");
    };
    assert_eq!(
        tcl8.result_interval,
        Some(tcl_analysis::intervals::constant(9))
    );
    assert_eq!(
        tcl9.result_interval,
        Some(tcl_analysis::intervals::constant(11))
    );
}

#[test]
fn literal_sigil_formals_use_their_actual_physical_observer_projection() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let untraced =
        "proc add {{$b} other} {set result [expr {${$b} + $other}]; return $result}; add 20 22";
    assert!(matches!(
        one_decision(prove(untraced, profile, enabled(), checked_i64())),
        NativeAddDecision::Proven(_)
    ));
    let traced = "proc cb args {}; proc add {{$b} other} {trace add variable {$b} read cb; set result [expr {${$b} + $other}]; return $result}; add 20 22";
    let NativeIntegerProof::Analysed(decisions) = prove(traced, profile, enabled(), checked_i64())
    else {
        panic!("expected analysed native observer refusal");
    };
    assert!(
        decisions
            .iter()
            .all(|decision| matches!(decision, NativeAddDecision::Declined { .. }))
    );
}

#[test]
fn nested_argument_value_dependency_does_not_remove_execution_barriers() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
    let unit = native_unit(
        &format!("{ADD_BODY}set d 2\nset e 4\nputs [add $d $e]"),
        profile,
        registry,
    );
    let caller = &unit.top_level;
    assert!(
        caller
            .ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .any(|statement| {
                statement.statement.tokens().is_some_and(|tokens| {
                    tokens.synthetic
                        == Some(tcl_binding::command_binding::ir::SyntheticMarker::RegistryBarrier)
                })
            })
    );
    let (block, index, tokens) = caller
        .ssa
        .blocks
        .iter()
        .find_map(|(block, body)| {
            body.statements
                .iter()
                .enumerate()
                .find_map(|(index, statement)| {
                    let tokens = statement.statement.tokens()?;
                    (tokens.argv_texts.first().map(String::as_str) == Some("puts"))
                        .then_some((*block, index, tokens))
                })
        })
        .unwrap();
    let _site = tcl_native_plan::common_aot_plan::DirectCallSiteId {
        module_id: unit.ir_module.procedure_ids.module_id(),
        body_id: None,
        function: caller.name.clone(),
        block,
        statement_index: u32::try_from(index).unwrap(),
        nested_argument: Some(0),
    };
    let view = SsaSourceView::at_statement(&caller.ssa, block, index);
    for (argument, spelling, _value) in [(0, "$d", 2), (1, "$e", 4)] {
        let original = tokens
            .facts
            .variable_accesses
            .iter()
            .find(|access| access.original_spelling == spelling)
            .unwrap();
        let _physical = view.read_reference(&original.source, spelling).unwrap();
        assert_captured_writer_uses_original_point_tokens(
            caller,
            view,
            tokens,
            argument,
            unit.ir_module.lexer_config,
            registry,
        );
    }
}
