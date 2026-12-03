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
mod src_scope {

    pub use tcl_compiler::compilation_unit::CompilationUnit;
    pub use tcl_compiler::irules_checks::*;
    pub use tcl_core_types::DiagCode;
}
use std::sync::Arc;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::compilation_unit::UnitBuildOptions;

/// A selected `apply` lambda is a script role, not an empty leaf: a handler
/// that hands `drop` to a lambda gets no conditional flow advice, while a
/// handler of plain falls-through commands does.
#[test]
fn conditional_leaf_census_does_not_treat_selected_lambda_roles_as_empty_scripts() {
    crate::install_surfaces();
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let surface = Some(environment.unit_profile().surface_query());
    let (unit, context) = supplied(
        "when HTTP_REQUEST {set value literal; set value \"prefix[drop]\"; HTTP::respond 200}",
        config,
    );
    assert!(
        find_conditional_irule_source_flow_advice(&unit, context.commands().facts(), surface)
            .is_some(),
        "falls-through `set` keeps the census closed"
    );
    for lambda in ["apply {{} {drop}}", "apply $lambda"] {
        let source = format!(
            "when HTTP_REQUEST {{{lambda}; set value \"prefix[drop]\"; HTTP::respond 200}}"
        );
        let (unit, context) = supplied(&source, config);
        assert!(
            find_conditional_irule_source_flow_advice(&unit, context.commands().facts(), surface)
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn conditional_source_flow_retains_phase_and_normal_continuation_obligations() {
    crate::install_surfaces();
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let source = "when HTTP_REQUEST {set value \"prefix[drop]\"; HTTP::respond 200; HTTP::header insert X yes}";
    let (unit, context) = supplied(source, config);
    let surface = Some(environment.unit_profile().surface_query());
    let advice =
        find_conditional_irule_source_flow_advice(&unit, context.commands().facts(), surface)
            .expect("complete leaf source retains possible actions without executing them");
    for code in [DiagCode::Irule5002, DiagCode::Irule1201] {
        assert!(
            advice
                .findings()
                .iter()
                .any(|finding| finding.code() == code)
        );
    }
    assert!(advice.findings().iter().all(|finding| {
        finding
            .message()
            .contains("runtime reachability and completion unproved")
    }));
    for obligation in [
        CollectionSourceObligationKind::UnknownTarget,
        CollectionSourceObligationKind::NormalContinuation,
    ] {
        assert!(advice.obligations().any(|current| *current == obligation));
    }
    assert!(
        advice
            .obligations()
            .any(|current| matches!(current, CollectionSourceObligationKind::EffectOnly(_)))
    );
    assert_eq!(
        find_unguarded_drop_warnings(&unit, surface),
        [] as [tcl_compiler::irules_checks::IrulesCheckWarning; 0]
    );
    assert_eq!(
        find_http_flow_warnings(&unit, surface),
        [] as [tcl_compiler::irules_checks::IrulesCheckWarning; 0]
    );
    for source in [
        "when HTTP_REQUEST {set value [return]suffix[drop]}",
        "when HTTP_REQUEST {if {$condition} {drop}}",
        "when HTTP_REQUEST {for {} {$condition} {drop} {HTTP::respond 200}}",
        "when HTTP_REQUEST {eval {drop}}",
        "when HTTP_REQUEST {HTTP::respond 200; return; HTTP::header insert X yes}",
    ] {
        let (unit, context) = supplied(source, config);
        assert!(
            find_conditional_irule_source_flow_advice(&unit, context.commands().facts(), surface)
                .is_none(),
            "{source}"
        );
    }
    let mut missing = unit.clone();
    for function in missing.procedures.values_mut() {
        for block in function.cfg.blocks.values_mut() {
            for statement in &mut block.statements {
                if let Some(tokens) = statement.tokens_mut()
                    && tokens.synthetic.is_none()
                {
                    tokens.facts.source_binding = None;
                }
            }
        }
    }
    assert!(
        find_conditional_irule_source_flow_advice(&missing, context.commands().facts(), surface)
            .is_none()
    );
}

#[test]
fn conditional_collection_pairings_require_a_closed_source_census() {
    crate::install_surfaces();
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let source = "when HTTP_REQUEST {HTTP::release}";
    let (unit, context) = supplied(source, config);
    {
        let advice = find_conditional_collection_source_pairing_advice(
            &unit,
            context.commands().facts(),
            Some(environment.unit_profile().surface_query()),
        )
        .expect("the complete original leaf handler has conditional source advice");
        assert!(
            advice
                .pairings()
                .iter()
                .any(|pairing| pairing.code() == DiagCode::Irule1008)
        );
        assert!(
            advice
                .pairings()
                .iter()
                .all(|pairing| pairing.message().contains("Conditional source pairing"))
        );
        assert!(
            advice
                .obligations()
                .any(|obligation| *obligation == CollectionSourceObligationKind::UnknownTarget)
        );
        assert!(
            advice
                .obligations()
                .any(|obligation| *obligation == CollectionSourceObligationKind::EventActivation)
        );
        assert!(
            advice.obligations().any(|obligation| *obligation
                == CollectionSourceObligationKind::SourceSchemaApplicability)
        );
    }
    for source in [
        "when HTTP_REQUEST {HTTP::release}\nwhen $event {HTTP::collect}",
        "when HTTP_REQUEST priority [unknown_header] {HTTP::release}",
        "when HTTP_REQUEST priority [eval {when HTTP_RESPONSE {HTTP::collect}}] {HTTP::release}",
        "when HTTP_REQUEST {eval {HTTP::collect}; HTTP::release}",
        "when HTTP_REQUEST {expr {[HTTP::collect]}; HTTP::release}",
        "when HTTP_REQUEST {after 0 {HTTP::collect}; HTTP::release}",
        "unknown_constructor\nwhen HTTP_REQUEST {HTTP::release}",
        "when HTTP_REQUEST {HTTP::release}\nwhen HTTP_RESPONSE {",
        "when HTTP_REQUEST {HTTP::release; return; HTTP::collect}",
    ] {
        let (unit, context) = supplied(source, config);
        assert!(
            find_conditional_collection_source_pairing_advice(
                &unit,
                context.commands().facts(),
                Some(environment.unit_profile().surface_query()),
            )
            .is_none(),
            "{source}"
        );
    }
    for axis in 0..3 {
        let mut stale = unit.clone();
        match axis {
            0 => stale.ir_module.source = tcl_lexer::SourceImage::document("foreign source"),
            1 => stale.ir_module.lexer_config.leading_bom = tcl_lexer::LeadingBom::Skip,
            _ => {
                for function in stale.procedures.values_mut() {
                    for block in function.cfg.blocks.values_mut() {
                        for statement in &mut block.statements {
                            if let Some(tokens) = statement.tokens_mut()
                                && tokens.synthetic.is_none()
                            {
                                tokens.facts.source_binding = None;
                            }
                        }
                    }
                }
            }
        }
        assert!(
            find_conditional_collection_source_pairing_advice(
                &stale,
                context.commands().facts(),
                Some(environment.unit_profile().surface_query()),
            )
            .is_none(),
            "axis {axis}"
        );
    }
}

#[test]
fn unknown_collection_effects_keep_source_calls_without_certifying_absence() {
    crate::install_surfaces();
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    // Unknown effects need unknown prior history, which a supplied
    // document no longer implies: a fresh rule load resolves
    // `HTTP::release` (user decision 2026-10-21T00:10Z). The explicit
    // unknown-history entry keeps this contract's premise.
    let (unit, context) = supplied_with_history("when HTTP_REQUEST {HTTP::release}", config, true);
    let surface = Some(environment.unit_profile().surface_query());
    assert_eq!(
        find_collect_flow_warnings(&unit, context.commands().facts(), surface),
        [] as [tcl_compiler::irules_checks::IrulesCheckWarning; 0],
        "unknown history cannot certify that nothing collected"
    );
    let advice = find_conditional_collection_source_pairing_advice(
        &unit,
        context.commands().facts(),
        surface,
    )
    .expect("the release call stays in the source census");
    assert!(
        advice
            .obligations()
            .any(|obligation| *obligation == CollectionSourceObligationKind::UnknownTarget)
    );
    let (fresh, context) = supplied("when HTTP_REQUEST {HTTP::release}", config);
    assert_eq!(
        collect_codes(&fresh, &context),
        [DiagCode::Irule1008],
        "a fresh rule load keeps the release call"
    );
}

fn supplied(
    source: &str,
    config: tcl_lexer::LexerConfig,
) -> (CompilationUnit, Arc<tcl_registry::model::ContextRegistry>) {
    supplied_with_history(source, config, false)
}

/// `unknown_history` supplies the explicit unknown-history entry; without
/// it a supplied document is a fresh rule load (user decision
/// 2026-10-21T00:10Z).
fn supplied_with_history(
    source: &str,
    config: tcl_lexer::LexerConfig,
    unknown_history: bool,
) -> (CompilationUnit, Arc<tcl_registry::model::ContextRegistry>) {
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let context = environment.default_context_registry();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        Arc::clone(&context),
        config,
    );
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(environment.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        unknown_history
            .then(|| {
                tcl_compiler::command_binding::SourceAnalysisEntry::unknown_history_for_test(&input)
            })
            .as_ref(),
        &input,
    );
    (unit, context)
}

#[test]
fn collection_query_uses_actual_function_config_and_separates_standalone() {
    crate::install_surfaces();
    // naming.source.original-collection-body-owner
    // docs/design/analysis/name-resolution-proofs/original-collection-body-owner.md
    // Actual source/config + extracted syntax purpose, not BIG-IP execution.
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig {
        leading_bom: tcl_lexer::LeadingBom::Skip,
        base_line: 17,
        ..tcl_lexer::LexerConfig::from_grammar(environment.grammar())
    };
    let (unit, context) = supplied("when HTTP_REQUEST {HTTP::collect; HTTP::release}", config);
    let function = unit
        .procedures
        .values()
        .find(|fu| fu.name.starts_with("::when::"))
        .unwrap();
    let actual = function.source_lexer_config();
    let local = tcl_lexer::SourceSegmentationPurpose::NestedScript.config(actual);
    assert_eq!(local.leading_bom, tcl_lexer::LeadingBom::Content);
    assert_eq!(
        collect_codes(&unit, &context),
        [] as [tcl_core_types::DiagCode; 0]
    );
    let (unit, context) = supplied("when HTTP_REQUEST {HTTP::release}", config);
    assert_eq!(collect_codes(&unit, &context), [DiagCode::Irule1008]);
}

#[test]
fn collection_source_keeps_original_template_index_and_head_substitutions() {
    crate::install_surfaces();
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    for body in [
        r#"set value "prefix[HTTP::collect]""#,
        "set value $a([HTTP::collect])",
    ] {
        let (unit, context) = supplied(&format!("when HTTP_REQUEST {{{body}}}"), config);
        assert!(
            collect_codes(&unit, &context).contains(&DiagCode::Irule1007),
            "{body}: the substituted collect is a collect call"
        );
    }
    let (unit, context) = supplied(
        "when HTTP_REQUEST {set value {prefix[HTTP::collect]}}",
        config,
    );
    assert!(
        !collect_codes(&unit, &context).contains(&DiagCode::Irule1007),
        "braced text is not a collect call"
    );
}

#[test]
fn assigned_collection_substitution_uses_its_original_child_once() {
    crate::install_surfaces();
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let (mut unit, context) = supplied(
        "when HTTP_REQUEST {set value [HTTP::collect]; HTTP::release}",
        config,
    );
    assert_eq!(
        collect_codes(&unit, &context),
        [] as [tcl_core_types::DiagCode; 0]
    );
    let mut removed = false;
    for function in unit.procedures.values_mut() {
        for block in function.cfg.blocks.values_mut() {
            for statement in &mut block.statements {
                if statement.tokens().is_some_and(|tokens| {
                    tokens.argv_texts.first().is_some_and(|head| head == "set")
                }) {
                    match statement {
                        Statement::AssignValue { tokens, .. }
                        | Statement::Call { tokens, .. }
                        | Statement::Barrier { tokens, .. } => {
                            *tokens = None;
                            removed = true;
                        }
                        _ => panic!("unexpected original set carrier"),
                    }
                }
            }
        }
    }
    assert!(removed);
    assert!(
        collect_codes(&unit, &context).is_empty(),
        "a lost original carrier withdraws the census instead of reporting the release"
    );
}

#[test]
fn collection_withdrawal_is_unavailable_instead_of_an_empty_pairing_inventory() {
    crate::install_surfaces();
    // naming.source.original-collection-body-owner
    // docs/design/analysis/name-resolution-proofs/original-collection-body-owner.md
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let (unit, context) = supplied("when HTTP_REQUEST {clientside {HTTP::collect}}", config);
    assert_eq!(
        collect_codes(&unit, &context),
        [DiagCode::Irule1007],
        "the census sees the collect inside the clientside body"
    );
    for axis in 0..6 {
        let mut changed = unit.clone();
        match axis {
            0 => changed.source.push_str("foreign"),
            1 => changed.ir_module.source_metadata_input = None,
            2 => changed.ir_module.facts.retained_source_bindings = None,
            3 => changed.ir_module.lexer_config.leading_bom = tcl_lexer::LeadingBom::Skip,
            4 => changed.source_class_facts = None,
            _ => {
                for function in changed.procedures.values_mut() {
                    function.source_metadata_input = None;
                }
            }
        }
        assert!(
            find_collect_flow_warnings(
                &changed,
                context.commands().facts(),
                Some(environment.unit_profile().surface_query())
            )
            .is_empty(),
            "axis {axis}"
        );
    }
    let mut wrong = unit.clone();
    for function in wrong.procedures.values_mut() {
        for block in function.cfg.blocks.values_mut() {
            for statement in &mut block.statements {
                if let Some(tokens) = statement.tokens_mut()
                    && tokens
                        .argv_texts
                        .first()
                        .is_some_and(|head| head == "clientside")
                {
                    tokens.argv_texts[1].push_str("foreign");
                }
            }
        }
    }
    assert_eq!(
        collect_codes(&wrong, &context),
        [] as [tcl_core_types::DiagCode; 0]
    );
}

fn collect_codes(
    unit: &CompilationUnit,
    context: &Arc<tcl_registry::model::ContextRegistry>,
) -> Vec<DiagCode> {
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let surface = Some(environment.unit_profile().surface_query());
    let mut codes: Vec<DiagCode> =
        find_collect_flow_warnings(unit, context.commands().facts(), surface)
            .into_iter()
            .map(|warning| warning.code)
            .collect();
    if let Some(advice) =
        find_conditional_collection_source_pairing_advice(unit, context.commands().facts(), surface)
    {
        codes.extend(
            advice
                .pairings()
                .iter()
                .map(tcl_compiler::irules_checks::ConditionalCollectionSourcePairing::code),
        );
    }
    codes.sort_by_key(std::string::ToString::to_string);
    codes.dedup();
    codes
}
