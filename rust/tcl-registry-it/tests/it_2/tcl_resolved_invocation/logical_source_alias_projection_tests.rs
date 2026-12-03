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

#[test]
fn logical_alias_source_layout_keeps_original_operands_without_native_transition_grants() {
    crate::install_surfaces();
    // experiments/name-handling/results/logical-frame-alias-projection-20261014/oracles/observations.json
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    for arguments in [
        vec!["#0", "g", "local"],
        vec!["1", "$literal", ""],
        vec!["g", "local"],
    ] {
        let arguments = arguments
            .iter()
            .map(|value| tcl_registry::InvocationWord::Literal(value))
            .collect::<Vec<_>>();
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal("upvar"),
                    &arguments,
                )
                .with_profile(Some(profile)),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let schema = selected.resolved().unwrap();
        let ordinary = schema.state_transitions();
        let aliases = schema.authored_logical_source_variable_aliases().unwrap();
        assert_eq!(aliases.len(), 1);
        let offset = usize::from(arguments.len() % 2 == 1);
        assert_eq!(aliases[0].local.literal(), arguments[offset + 1].literal());
        assert_eq!(aliases[0].words.local, offset + 1);
        assert_eq!(aliases[0].words.target, offset);
        assert!(!aliases[0].writes_value);
        assert_eq!(schema.state_transitions(), ordinary);
    }
    for arguments in [
        vec![
            tcl_registry::InvocationWord::Dynamic,
            tcl_registry::InvocationWord::Literal("g"),
            tcl_registry::InvocationWord::Literal("local"),
        ],
        vec![
            tcl_registry::InvocationWord::Literal("010"),
            tcl_registry::InvocationWord::Literal("g"),
            tcl_registry::InvocationWord::Literal("local"),
        ],
        vec![tcl_registry::InvocationWord::Expanded],
    ] {
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal("upvar"),
                    &arguments,
                )
                .with_profile(Some(profile)),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        assert!(
            selected
                .resolved()
                .unwrap()
                .authored_logical_source_variable_aliases()
                .is_none()
        );
    }
}
#[test]
fn conditional_no_level_alias_card_keeps_generic_layout_and_target_debt() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    for arguments in [
        vec![
            tcl_registry::InvocationWord::Dynamic,
            tcl_registry::InvocationWord::Literal("local"),
        ],
        vec![
            tcl_registry::InvocationWord::Dynamic,
            tcl_registry::InvocationWord::Literal("target"),
            tcl_registry::InvocationWord::Literal("local"),
        ],
        vec![
            tcl_registry::InvocationWord::Dynamic,
            tcl_registry::InvocationWord::Dynamic,
        ],
    ] {
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal("upvar"),
                    &arguments,
                )
                .with_profile(Some(profile)),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let schema = selected.resolved().unwrap();
        let ordinary = schema.state_transitions();
        assert!(schema.authored_logical_source_state_transitions().is_none());
        assert!(schema.authored_logical_source_variable_aliases().is_none());
        let card = schema.conditional_no_level_source_alias_layout();
        if arguments.len() == 2 && arguments[1].literal() == Some("local") {
            let card = card.expect("actual typed registered conditional no-level producer");
            assert!(card.may_argument_error());
            assert_eq!(card.pairs().len(), 1);
            assert!(matches!(
                card.pairs()[0].0,
                tcl_registry::TransitionSubject::Unknown {
                    argument_index: 0,
                    ..
                }
            ));
            assert_eq!(card.pairs()[0].1.literal(), Some("local"));
            assert!(
                card.residual()
                    .facts()
                    .iter()
                    .any(|fact| matches!(fact.transition, tcl_registry::StateTransition::Widen(_)))
            );
            let mut replaced = schema;
            replaced.semantics.state_transitions.form =
                Some(tcl_registry::StateTransitionDescriptor {
                    composition: tcl_registry::StateTransitionComposition::Replace,
                    ..tcl_registry::StateTransitionDescriptor::EMPTY
                });
            assert!(
                replaced
                    .conditional_no_level_source_alias_layout()
                    .is_none()
            );
            let mut extended = schema;
            extended.semantics.state_transitions.form =
                Some(tcl_registry::StateTransitionDescriptor {
                    composition: tcl_registry::StateTransitionComposition::Extend,
                    ..tcl_registry::StateTransitionDescriptor::EMPTY
                });
            assert!(
                extended
                    .conditional_no_level_source_alias_layout()
                    .is_some()
            );
            let mut custom = schema;
            let mut descriptor = custom.semantics.state_transitions.command.unwrap();
            descriptor.logical_source_resolver = Some(
                tcl_registry::state_transition::LogicalSourceStateTransitionResolver::FrameAliases(
                    tcl_registry::state_transition::logical_source_alias_pairs_resolver(
                        tcl_registry::frame_effect::FrameLevelWord::Upvar,
                    ),
                ),
            );
            custom.semantics.state_transitions.command = Some(descriptor);
            assert!(custom.conditional_no_level_source_alias_layout().is_none());
        } else {
            assert!(card.is_none());
        }
        assert_eq!(schema.state_transitions(), ordinary);
    }
}

#[test]
fn logical_alias_destination_applicability_retains_source_purpose_and_unknown_frames() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
    assert_eq!(dialect.variable_lookup_policy, None);
    let arguments = [tcl_registry::InvocationWord::Dynamic];
    let selected = tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
        context.commands().facts(),
        Some(context.context()),
        tcl_registry::InvocationWords::structured(
            tcl_registry::InvocationWord::Literal("global"),
            &arguments,
        )
        .with_dialect(dialect),
        tcl_dialect::model::InvocationRealm::RuleLoader,
    );
    let schema = selected.resolved().unwrap();
    let original = schema.state_transitions();
    let aliases = schema.authored_logical_source_variable_aliases().unwrap();
    let [alias] = aliases.as_slice() else {
        panic!("actual selected source alias");
    };
    assert_eq!(
        alias.destination,
        tcl_registry::VariableAliasDestination::ProcedureLocal
    );
    assert_eq!(
        alias
            .destination
            .is_active_in_frame(tcl_registry::VariableAliasFrame::Namespace, dialect),
        None
    );
    for (frame, expected) in [
        (tcl_registry::VariableAliasFrame::Global, Some(false)),
        (tcl_registry::VariableAliasFrame::Namespace, Some(false)),
        (tcl_registry::VariableAliasFrame::Procedure, Some(true)),
        (tcl_registry::VariableAliasFrame::Unknown, None),
    ] {
        assert_eq!(
            schema.authored_logical_source_alias_destination_is_active_in_frame(
                alias.destination,
                frame,
            ),
            expected
        );
    }
    assert_eq!(
        schema.authored_logical_source_alias_destination_is_active_in_frame(
            tcl_registry::VariableAliasDestination::CurrentNamespaceOrLocal,
            tcl_registry::VariableAliasFrame::Namespace,
        ),
        None,
        "a different destination has no selected descriptor receipt"
    );
    assert_eq!(schema.state_transitions(), original);
    assert_eq!(dialect.variable_lookup_policy, None);

    let native = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let selected_native =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("global"),
                &arguments,
            )
            .with_dialect(native),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        );
    assert_eq!(
        selected_native
            .resolved()
            .unwrap()
            .authored_logical_source_alias_destination_is_active_in_frame(
                alias.destination,
                tcl_registry::VariableAliasFrame::Namespace,
            ),
        None,
        "a Native dialect cannot enter the Logical-only facade"
    );
}

#[test]
fn dictionary_source_phase_keeps_generic_unknown_and_additional_effects() {
    // An unknown callback and a variable write: the callback alone
    // carries no access for the additional effects to show.
    fn extra(
        arguments: tcl_registry::InvocationArguments<'_>,
    ) -> tcl_registry::world_effect::EffectFootprint {
        let mut footprint =
            tcl_registry::world_effect::EffectFootprint::conservative_unknown_invocation();
        footprint.extend(
            tcl_registry::world_effect::WorldEffectDescriptor::VARIABLE_READ_MODIFY_WRITE
                .resolve(arguments),
        );
        footprint
    }
    crate::install_surfaces();
    // The lenient profile spans 8.4, which has no `dict`.
    let ingress = tcl_registry::model::ingress::resolve_environment("tcl8.6");
    let context = ingress.default_context_registry();
    let profile = ingress.unit_profile();
    let arguments = [
        tcl_registry::InvocationWord::Literal("with"),
        tcl_registry::InvocationWord::Literal("$dict"),
        tcl_registry::InvocationWord::Literal(""),
    ];
    let selected = tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
        context.commands().facts(),
        Some(context.context()),
        tcl_registry::InvocationWords::structured(
            tcl_registry::InvocationWord::Literal("dict"),
            &arguments,
        )
        .with_profile(Some(profile)),
        tcl_dialect::model::InvocationRealm::RuleLoader,
    );
    let mut schema = selected.resolved().unwrap();
    assert!(schema.facts().effects.callback().kinds.is_unknown());
    let phase = schema.authored_dictionary_scope_source_phase().unwrap();
    assert!(
        phase
            .additional_effects()
            .accesses()
            .iter()
            .all(|access| access.mode == tcl_registry::world_effect::EffectAccessMode::Read)
    );
    assert_eq!(phase.plan().dictionary_argument, 1);
    assert_eq!(phase.plan().body_argument, 2);
    assert_eq!(
        phase.effects().callback().kinds,
        tcl_registry::world_effect::CallbackKinds::TRACE
    );
    assert!(schema.facts().effects.callback().kinds.is_unknown());
    schema.semantics.world_effects.form = tcl_registry::knowledge::Knowledge::Partial(
        tcl_registry::world_effect::WorldEffectDescriptor {
            resolver: Some(extra),
            ..tcl_registry::world_effect::WorldEffectDescriptor::EMPTY
        },
    );
    let expanded = schema.authored_dictionary_scope_source_phase().unwrap();
    assert!(expanded.effects().callback().kinds.is_unknown());
    assert!(
        expanded
            .additional_effects()
            .accesses()
            .iter()
            .any(|access| access.mode != tcl_registry::world_effect::EffectAccessMode::Read)
    );
    schema.semantics.body_execution = None;
    assert!(schema.authored_dictionary_scope_source_phase().is_none());
}

#[test]
fn dictionary_source_phase_rejects_wrong_arity_and_scripted_helpers() {
    crate::install_surfaces();
    for dialect in ["tcl8.6", "jim"] {
        let ingress = tcl_registry::model::ingress::resolve_environment(dialect);
        let context = ingress.default_context_registry();
        let profile = ingress.unit_profile();
        let arguments = [
            tcl_registry::InvocationWord::Literal("with"),
            tcl_registry::InvocationWord::Literal("d"),
            tcl_registry::InvocationWord::Literal(""),
        ];
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal("dict"),
                    &arguments,
                )
                .with_profile(Some(profile)),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let mut schema = selected.resolved().unwrap();
        assert!(
            schema.authored_dictionary_scope_source_phase().is_some(),
            "{dialect}"
        );
        assert!(schema.facts().effects.callback().kinds.is_unknown());
        schema.semantics.arity = tcl_registry::Arity::exact(0);
        assert!(
            schema.authored_dictionary_scope_source_phase().is_none(),
            "{dialect}"
        );
        assert!(schema.facts().effects.callback().kinds.is_unknown());
    }
    let ingress = tcl_registry::model::ingress::resolve_environment("jim");
    let context = ingress.default_context_registry();
    let arguments = [
        tcl_registry::InvocationWord::Literal("update"),
        tcl_registry::InvocationWord::Literal("d"),
        tcl_registry::InvocationWord::Literal("key"),
        tcl_registry::InvocationWord::Literal("mapped"),
        tcl_registry::InvocationWord::Literal(""),
    ];
    let selected = tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
        context.commands().facts(),
        Some(context.context()),
        tcl_registry::InvocationWords::structured(
            tcl_registry::InvocationWord::Literal("dict"),
            &arguments,
        )
        .with_profile(Some(ingress.unit_profile())),
        tcl_dialect::model::InvocationRealm::RuleLoader,
    );
    let schema = selected.resolved().unwrap();
    assert_eq!(schema.facts().arity_accepts_frozen_arguments(), Some(true));
    assert!(schema.authored_dictionary_scope_source_phase().is_none());
    assert!(schema.facts().effects.callback().kinds.is_unknown());
}

#[test]
fn source_descriptor_replacement_withdraws_parent_layout_requirement() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let arguments = [
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Literal("source"),
        tcl_registry::InvocationWord::Literal("local"),
    ];
    let selected = tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
        context.commands().facts(),
        Some(context.context()),
        tcl_registry::InvocationWords::structured(
            tcl_registry::InvocationWord::Literal("upvar"),
            &arguments,
        )
        .with_profile(Some(profile)),
        tcl_dialect::model::InvocationRealm::RuleLoader,
    );
    let mut schema = selected.resolved().unwrap();
    assert!(schema.authored_logical_source_state_transitions().is_none());
    schema.semantics.state_transitions.form = Some(tcl_registry::StateTransitionDescriptor {
        composition: tcl_registry::StateTransitionComposition::Replace,
        ..tcl_registry::StateTransitionDescriptor::EMPTY
    });
    assert_eq!(
        schema
            .authored_logical_source_state_transitions()
            .unwrap()
            .facts()
            .len(),
        0
    );
    assert_eq!(schema.state_transitions().facts().len(), 0);
}
#[test]
fn conditional_list_ordinals_do_not_borrow_ascii_or_runtime_authority() {
    use tcl_registry::InvocationWord;
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl");
    let arguments = [InvocationWord::Dynamic];
    let selected =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(InvocationWord::Literal("list"), &arguments),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .unwrap();
    assert_eq!(selected.authored_source_list_arguments(), Some(0..1));
    assert_eq!(selected.authored_source_ascii_list_result(), None);
    let environment = tcl_registry::model::ingress::resolve_known_environment("jim").unwrap();
    let context = tcl_registry::model::ingress::static_context_for("jim");
    let arguments = [InvocationWord::Literal("literal")];
    let selected =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(InvocationWord::Literal("list"), &arguments)
                .with_dialect(tcl_native_model::InvocationDialect::of_profile(
                    environment.unit_profile(),
                )),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .unwrap();
    assert_eq!(selected.authored_source_list_arguments(), Some(0..1));
    assert_eq!(selected.authored_source_ascii_list_result(), None);
}
