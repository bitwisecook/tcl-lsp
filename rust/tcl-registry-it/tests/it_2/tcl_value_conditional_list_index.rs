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

//! Installed list-index contract.

use tcl_dialect::TclVersion;
use tcl_native_model::InvocationDialect;
use tcl_registry::SemanticOperationId;
use tcl_registry::value_transfer::LiteralInputs;
use tcl_registry::value_transfer::OperandId;
use tcl_registry::value_transfer::conditional_list_index::*;
use tcl_registry::{CommandRegistry, InvocationArguments, InvocationWord, InvocationWords};

fn relation(
    environment: &str,
    arguments: &[InvocationWord<'_>],
) -> Option<ConditionalSourceLiteralListIndex> {
    let profile =
        tcl_registry::model::ingress::resolve_known_environment(environment)?.unit_profile();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let selected = registry
        .resolve_structured_invocation(
            InvocationWords::from_arguments(
                InvocationWord::Literal("lindex"),
                InvocationArguments::structured(arguments)
                    .with_dialect(InvocationDialect::of_profile(profile)),
            ),
            Some(profile.surface_query()),
        )
        .resolved()?;
    let texts: Vec<_> = arguments
        .iter()
        .map(|word| match word {
            InvocationWord::Literal(text) => *text,
            _ => "unknown",
        })
        .collect();
    let input = LiteralInputs::new(selected.canonical_command, None, &texts, Some(profile));
    selected.conditional_source_single_literal_list_index(&input)
}

#[test]
fn source_single_list_index_projects_zero_and_one_without_representation() {
    super::install_surfaces();
    for version in TclVersion::ALL {
        for (index, expected) in [("0", b"1".as_slice()), ("1", b"2".as_slice())] {
            let descriptor = relation(
                version.dialect_profile_name(),
                &[InvocationWord::Dynamic, InvocationWord::Literal(index)],
            )
            .expect("selected original C single-index source shape");
            assert_eq!(descriptor.container_operand(), OperandId(0));
            assert_eq!(descriptor.index_operand(), OperandId(1));
            assert_eq!(
                descriptor.project_literal(Some(b"1 2")),
                Some(expected.to_vec())
            );
            assert_eq!(descriptor.project_literal(None), None);
            assert_eq!(descriptor.project_literal(Some(b"{} {}")), Some(Vec::new()));
            assert_eq!(descriptor.project_literal(Some(b"{")), None);
            assert_eq!(descriptor.project_literal(Some(b"\xff 2")), None);
            assert_eq!(descriptor.project_literal(Some(b"a\0b 2")), None);
        }
        for index in ["-1", "2"] {
            let descriptor = relation(
                version.dialect_profile_name(),
                &[InvocationWord::Dynamic, InvocationWord::Literal(index)],
            )
            .expect("valid scalar index");
            assert_eq!(descriptor.project_literal(Some(b"1 2")), Some(Vec::new()));
        }
    }
}

#[test]
fn source_single_list_index_refuses_unavailable_index_shapes() {
    super::install_surfaces();
    for version in TclVersion::ALL {
        for index in ["", "bad", "0 1", "{1}"] {
            assert!(
                relation(
                    version.dialect_profile_name(),
                    &[InvocationWord::Dynamic, InvocationWord::Literal(index),]
                )
                .is_none(),
                "{version:?}: {index}"
            );
        }
        for unknown in [
            InvocationWord::Dynamic,
            InvocationWord::Expanded,
            InvocationWord::Opaque,
        ] {
            assert!(
                relation(
                    version.dialect_profile_name(),
                    &[InvocationWord::Dynamic, unknown,]
                )
                .is_none()
            );
        }
        for arguments in [
            &[InvocationWord::Dynamic][..],
            &[
                InvocationWord::Dynamic,
                InvocationWord::Literal("0"),
                InvocationWord::Literal("1"),
            ][..],
            &[InvocationWord::Expanded, InvocationWord::Literal("1")][..],
            &[InvocationWord::Opaque, InvocationWord::Literal("1")][..],
        ] {
            assert!(relation(version.dialect_profile_name(), arguments).is_none());
        }
    }
}

#[test]
fn source_single_list_index_keeps_release_and_profile_boundaries() {
    super::install_surfaces();
    for environment in ["jim", "tcl", "tk", "f5-irules"] {
        assert!(
            relation(
                environment,
                &[InvocationWord::Dynamic, InvocationWord::Literal("1"),]
            )
            .is_none()
        );
    }
    for version in TclVersion::ALL {
        let descriptor = relation(
            version.dialect_profile_name(),
            &[InvocationWord::Dynamic, InvocationWord::Literal("0+1")],
        );
        assert_eq!(descriptor.is_some(), version != TclVersion::V8_4);
        if let Some(descriptor) = descriptor {
            assert_eq!(
                descriptor.project_literal(Some(b"1 2")),
                Some(b"2".to_vec())
            );
        }
    }
}

#[test]
fn source_single_list_index_rejects_changed_selected_operation_and_input() {
    super::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_known_environment("tcl9.0")
        .unwrap()
        .unit_profile();
    let mut registry = CommandRegistry::build_default().project_for_profile(profile);
    let mut spec = registry.get("lindex").unwrap().clone();
    spec.semantic_operation = Some(SemanticOperationId::Invoke);
    registry.insert(spec);
    let words = [InvocationWord::Dynamic, InvocationWord::Literal("1")];
    let selected = registry
        .resolve_structured_invocation(
            InvocationWords::from_arguments(
                InvocationWord::Literal("lindex"),
                InvocationArguments::structured(&words)
                    .with_dialect(InvocationDialect::of_profile(profile)),
            ),
            Some(profile.surface_query()),
        )
        .resolved()
        .unwrap();
    assert_eq!(selected.facts().operation, SemanticOperationId::Invoke);
    let input = LiteralInputs::new(
        selected.canonical_command,
        None,
        &["unknown", "1"],
        Some(profile),
    );
    assert!(
        selected
            .conditional_source_single_literal_list_index(&input)
            .is_none()
    );
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let selected = registry
        .resolve_structured_invocation(
            InvocationWords::from_arguments(
                InvocationWord::Literal("lindex"),
                InvocationArguments::structured(&words)
                    .with_dialect(InvocationDialect::of_profile(profile)),
            ),
            Some(profile.surface_query()),
        )
        .resolved()
        .unwrap();
    for changed in [
        None,
        Some(
            tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
                .unwrap()
                .unit_profile(),
        ),
    ] {
        let input =
            LiteralInputs::new(selected.canonical_command, None, &["unknown", "1"], changed);
        assert!(
            selected
                .conditional_source_single_literal_list_index(&input)
                .is_none()
        );
    }
}
#[derive(Debug, Clone, Copy)]
enum IndexEffectMutation {
    DirectWorldWrite,
    VariableCellTransition,
    CommandBindingTransition,
}

fn apply_index_effect_mutation(
    spec: &mut tcl_registry::CommandSpec,
    mutation: IndexEffectMutation,
) {
    use tcl_registry::state_transition::{
        StateTransition, StateTransitionDescriptor, StateTransitionDomain, StateTransitionWidening,
        StateTransitions, TransitionSubject,
    };
    use tcl_registry::world_effect::{
        EffectAccessMode, StaticEffectAccess, StaticEffectFootprint, StaticInterpreterScope,
        StaticNamespaceScope, StaticSubjectScope, WorldEffectDescriptor, WorldStateDomain,
    };
    const DIRECT_WRITE: WorldEffectDescriptor = WorldEffectDescriptor {
        static_footprint: StaticEffectFootprint {
            accesses: &[StaticEffectAccess::new(
                WorldStateDomain::VariableStore,
                EffectAccessMode::Write,
                StaticInterpreterScope::Current,
                StaticNamespaceScope::Current,
                StaticSubjectScope::Wildcard,
            )],
            ..StaticEffectFootprint::EMPTY
        },
        ..WorldEffectDescriptor::EMPTY
    };
    fn variable_transition(_: InvocationArguments<'_>) -> StateTransitions {
        let mut transitions = StateTransitions::default();
        transitions.push(StateTransition::Widen(StateTransitionWidening {
            domains: vec![StateTransitionDomain::VariableCells],
            subject: TransitionSubject::Literal("out".to_owned()),
        }));
        transitions
    }
    fn command_transition(_: InvocationArguments<'_>) -> StateTransitions {
        StateTransitions::unknown_invocation()
    }
    match mutation {
        IndexEffectMutation::DirectWorldWrite => {
            spec.world_effects = tcl_registry::knowledge::Knowledge::Partial(DIRECT_WRITE);
        }
        IndexEffectMutation::VariableCellTransition => {
            spec.state_transitions =
                tcl_registry::knowledge::Knowledge::Partial(StateTransitionDescriptor {
                    resolver: Some(variable_transition),
                    ..StateTransitionDescriptor::EMPTY
                });
        }
        IndexEffectMutation::CommandBindingTransition => {
            spec.state_transitions =
                tcl_registry::knowledge::Knowledge::Partial(StateTransitionDescriptor {
                    resolver: Some(command_transition),
                    ..StateTransitionDescriptor::EMPTY
                });
        }
    }
}

#[test]
fn source_single_list_index_refuses_declared_noncallback_effects_and_transitions() {
    super::install_surfaces();
    use tcl_registry::state_transition::StateTransitionDomain;
    let profile = tcl_registry::model::ingress::resolve_known_environment("tcl9.0")
        .unwrap()
        .unit_profile();
    for mutation in [
        IndexEffectMutation::DirectWorldWrite,
        IndexEffectMutation::VariableCellTransition,
        IndexEffectMutation::CommandBindingTransition,
    ] {
        let mut registry = CommandRegistry::build_default().project_for_profile(profile);
        let mut spec = registry.get("lindex").unwrap().clone();
        apply_index_effect_mutation(&mut spec, mutation);
        registry.insert(spec);
        let words = [InvocationWord::Dynamic, InvocationWord::Literal("1")];
        let selected = registry
            .resolve_structured_invocation(
                InvocationWords::from_arguments(
                    InvocationWord::Literal("lindex"),
                    InvocationArguments::structured(&words)
                        .with_dialect(InvocationDialect::of_profile(profile)),
                ),
                Some(profile.surface_query()),
            )
            .resolved()
            .unwrap();
        let facts = selected.facts();
        match mutation {
            IndexEffectMutation::DirectWorldWrite => {
                assert!(!facts.effects.requires_world_barrier(), "{mutation:?}");
                assert!(!facts.effects.accesses().is_empty(), "{mutation:?}");
            }
            IndexEffectMutation::VariableCellTransition => {
                let transitions = facts
                    .state_transitions
                    .declared()
                    .expect("selected variable transition");
                assert!(
                    transitions.widens(StateTransitionDomain::VariableCells),
                    "{mutation:?}"
                );
                assert!(!transitions.touches_command_bindings(), "{mutation:?}");
                assert!(!facts.effects.requires_world_barrier(), "{mutation:?}");
            }
            IndexEffectMutation::CommandBindingTransition => {
                let transitions = facts
                    .state_transitions
                    .declared()
                    .expect("selected command transition");
                assert!(transitions.touches_command_bindings(), "{mutation:?}");
                assert!(
                    facts.effects.requires_world_barrier(),
                    "{mutation:?}: command trace callbacks"
                );
            }
        }
        let input = LiteralInputs::new(
            selected.canonical_command,
            None,
            &["unknown", "1"],
            Some(profile),
        );
        assert!(
            selected
                .conditional_source_single_literal_list_index(&input)
                .is_none(),
            "{mutation:?}: selected source contract must decline"
        );
    }
}

#[test]
fn source_single_list_index_separates_definite_malformed_from_unknown_input() {
    super::install_surfaces();
    for version in TclVersion::ALL {
        for index in ["0", "1"] {
            let descriptor = relation(
                version.dialect_profile_name(),
                &[InvocationWord::Dynamic, InvocationWord::Literal(index)],
            )
            .expect("selected C literal index with unknown container");
            for malformed in [b"{".as_slice(), b"\"", b"{x}tail"] {
                assert!(descriptor.definitely_rejects_literal(malformed));
                assert_eq!(descriptor.project_literal(Some(malformed)), None);
            }
            for unavailable_or_valid in [b"".as_slice(), b"1 2", b"{}", b"\xff{", b"{\0"] {
                assert!(!descriptor.definitely_rejects_literal(unavailable_or_valid));
            }
            assert_eq!(descriptor.project_literal(None), None);
        }
    }
}

#[test]
fn installed_index_descriptor_matches_private_mutation_fixture() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    let spec = registry.get("lindex").unwrap();
    assert_eq!(spec.arity, tcl_registry::Arity::at_least(1));
    assert_eq!(
        spec.native_compilation,
        Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::ListIndex,
            operation: tcl_registry::SemanticOperationId::Intrinsic(
                tcl_registry::IntrinsicId::ListIndex
            ),
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        })
    );
    assert_eq!(
        spec.successful_handler,
        Some(tcl_registry::native_compilation::SuccessfulHandlerSpec::Leaf)
    );
    assert_eq!(
        spec.representation_effect,
        Some(
            tcl_registry::RepresentationEffect::CoerceOrdinaryListIndices {
                operand: 0,
                indices_from: 1
            }
        )
    );
    assert!(spec.side_effects.lower_bound().is_empty());
    let world = spec.world_effects.stated().expect("closed world effects");
    let expected_world = tcl_registry::world_effect::WorldEffectDescriptor::EMPTY;
    assert_eq!(world.composition, expected_world.composition);
    assert!(world.static_footprint.accesses.is_empty());
    assert_eq!(
        world.static_footprint.callback,
        expected_world.static_footprint.callback
    );
    assert!(world.resolver.is_none());
    assert!(world.source_resolver.is_none());
    assert!(matches!(
        world.dynamic_fallback,
        tcl_registry::world_effect::WorldEffectDynamicFallback::ConservativeUnknownInvocation
    ));
    let transitions = spec
        .state_transitions
        .stated()
        .expect("closed state transitions");
    let expected_transitions = tcl_registry::StateTransitionDescriptor::EMPTY;
    assert_eq!(transitions.composition, expected_transitions.composition);
    assert!(transitions.resolver.is_none());
    assert!(transitions.success_resolver.is_none());
    assert!(transitions.logical_source_resolver.is_none());
    assert_eq!(
        transitions.argument_shape,
        expected_transitions.argument_shape
    );
    assert!(transitions.dynamic_widening.is_empty());
    assert!(transitions.effect_coverage.is_empty());
    assert_eq!(transitions.commit, expected_transitions.commit);
}
