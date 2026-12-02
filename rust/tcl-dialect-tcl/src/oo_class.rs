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

//! `oo::class` — the class of all classes; the `TclOO` metaclass.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

// Pinned C Tcl 8.6.18 AllocObject creates public object commands without a
// compileProc. C 9.0.4 and 9.1.0 retain that registration, and their ooCmds
// tables explicitly give define, objdefine and copy NULL compiler hooks.
pub(crate) const OO_NATIVE_COMPILATION: tcl_registry::native_compilation::NativeCompilationSpec =
    tcl_registry::native_compilation::NativeCompilationSpec {
        grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
        operation: tcl_registry::SemanticOperationId::Invoke,
        body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
    };

const CLASS_NAMED_CREATE_TRANSITION_DOMAINS: &[StateTransitionDomain] = &[
    StateTransitionDomain::CommandBindings,
    StateTransitionDomain::Namespaces,
    StateTransitionDomain::ObjectDispatch,
];

const CLASS_INTERP_EFFECT_COVERAGE: &[TransitionEffectCoverage] = &[
    TransitionEffectCoverage {
        source: WorldEffectWriteSource::LegacySideEffect(SideEffectTarget::InterpState),
        domains: &[WorldStateDomain::InterpreterPolicy],
    },
    // The emitted OnOkOnly Define fact owns installation of the public
    // object command. This does not cover the separately retained script
    // callback, command traces, or any body-authored world mutation.
    TransitionEffectCoverage {
        source: WorldEffectWriteSource::LegacyCommandTable,
        domains: &[WorldStateDomain::CommandBindings],
    },
];

const CLASS_FACTORY_EFFECTS: WorldEffectDescriptor = WorldEffectDescriptor {
    composition: WorldEffectComposition::Extend,
    static_footprint: StaticEffectFootprint {
        accesses: &[],
        // A definition body runs while the new class is visible, but any
        // non-OK completion rolls the class, command, and private namespace
        // back before it escapes from the factory.
        callback: CallbackEffect {
            kinds: CallbackKinds::SCRIPT,
            reentrancy: Reentrancy::CurrentInterpreter,
        },
    },
    resolver: None,
    source_resolver: None,
    dynamic_fallback: WorldEffectDynamicFallback::ConservativeUnknownInvocation,
};

const CLASS_CREATE_TRANSITIONS: StateTransitionDescriptor = StateTransitionDescriptor {
    logical_source_resolver: None,
    composition: StateTransitionComposition::Extend,
    success_resolver: None,
    resolver: Some(class_create_state_transitions),
    argument_shape: StateTransitionArgumentShape::Positional,
    dynamic_widening: &[StateTransitionWideningRule {
        operands: StateTransitionOperandLayout::Indices(&[1]),
        domains: CLASS_NAMED_CREATE_TRANSITION_DOMAINS,
    }],
    effect_coverage: CLASS_INTERP_EFFECT_COVERAGE,
    commit: StateTransitionCommit::OnOkOnly,
};

const CLASS_NEW_TRANSITIONS: StateTransitionDescriptor = StateTransitionDescriptor {
    logical_source_resolver: None,
    composition: StateTransitionComposition::Extend,
    success_resolver: None,
    resolver: Some(class_new_state_transitions),
    argument_shape: StateTransitionArgumentShape::Independent,
    dynamic_widening: &[],
    effect_coverage: CLASS_INTERP_EFFECT_COVERAGE,
    commit: StateTransitionCommit::OnOkOnly,
};

fn push_named_class_creation(
    transitions: &mut StateTransitions,
    target: TransitionSubject,
    private_namespace: ObjectPrivateNamespace,
) {
    if target.literal().is_some_and(|name| !name.is_empty())
        || target
            .native_bytes()
            .is_some_and(|name| !tcl_core_types::c_string_extent(name).is_empty())
    {
        transitions.push(StateTransition::CommandBinding(
            CommandBindingTransition::Define {
                name: target.clone(),
                kind: CommandBindingDefinitionKind::Object,
            },
        ));
    }
    transitions.push(StateTransition::ObjectDispatch(
        ObjectDispatchTransition::Create {
            target: ObjectDispatchTarget::Named(target),
            private_namespace,
            kind: ObjectDispatchKind::Class,
        },
    ));
}

fn class_create_state_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    let mut transitions = StateTransitions::default();
    if let Some(target) = TransitionSubject::from_argument(arguments, 1) {
        push_named_class_creation(&mut transitions, target, ObjectPrivateNamespace::Fresh);
    }
    transitions
}

fn class_new_state_transitions(_arguments: InvocationArguments<'_>) -> StateTransitions {
    let mut transitions = StateTransitions::default();
    transitions.push(StateTransition::ObjectDispatch(
        ObjectDispatchTransition::Create {
            target: ObjectDispatchTarget::Fresh,
            private_namespace: ObjectPrivateNamespace::Fresh,
            kind: ObjectDispatchKind::Class,
        },
    ));
    transitions
}

const SIDE_EFFECTS: &[SideEffect] = &[SideEffect {
    target: SideEffectTarget::InterpState,
    writes: true,
    ..SideEffect::DEFAULT
}];

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "oo::class method ?arg ...?",
    ..FormSpec::DEFAULT
}];

const CREATE: SubCommand = SubCommand {
    name: "create",
    arity: Arity::new(1, 2),
    detail: "Create a named class, optionally evaluating a definition body.",
    synopsis: "oo::class create name ?definition?",
    arg_roles: &[(0, ArgRole::Name), (1, ArgRole::Body)],
    body_kind: BodyKind::Structural,
    return_type: Some(TclType::String),
    defines_command_at: Some(0),
    world_effects: tcl_registry::knowledge::Knowledge::Partial(CLASS_FACTORY_EFFECTS),
    state_transitions: tcl_registry::knowledge::Knowledge::Partial(CLASS_CREATE_TRANSITIONS),
    ..SubCommand::DEFAULT
};

const NEW: SubCommand = SubCommand {
    name: "new",
    arity: Arity::new(0, 1),
    detail: "Create an automatically named class, optionally evaluating a definition body.",
    synopsis: "oo::class new ?definition?",
    arg_roles: &[(0, ArgRole::Body)],
    body_kind: BodyKind::Structural,
    return_type: Some(TclType::String),
    world_effects: tcl_registry::knowledge::Knowledge::Partial(CLASS_FACTORY_EFFECTS),
    state_transitions: tcl_registry::knowledge::Knowledge::Partial(CLASS_NEW_TRANSITIONS),
    ..SubCommand::DEFAULT
};
const DESTROY: SubCommand = SubCommand {
    name: "destroy",
    arity: Arity::exact(0),
    detail: "Destroy the class.",
    synopsis: "oo::class destroy",
    ..SubCommand::DEFAULT
};

const ROOT_CLASS_SUBCOMMANDS: &[SubCommand] = &[CREATE, DESTROY];
pub(crate) const CLASS_FACTORY_SUBCOMMANDS: &[SubCommand] = &[CREATE, DESTROY, NEW];

/// Resolve the body argument index for the metaclass shapes:
///
/// * `oo::class create Name body` → body at index 2.
/// * `oo::class new body` → body at index 1.
/// * `oo::class createWithNamespace Name ::ns body` → body at index 3.
///
/// Shared by every `IS_OO_METACLASS` command (`oo::class`,
/// `oo::configurable`, `oo::abstract`, `oo::singleton`) — they all
/// manufacture classes with the same `create` / `new` /
/// `createWithNamespace` shapes, so their definition-body argument
/// lives at the same index.
pub(crate) fn oo_class_arg_roles(args: &[&str]) -> Vec<(u8, ArgRole)> {
    let Some(body) = args
        .first()
        .and_then(|word| crate::grammar::TCLOO_GRAMMAR.manufacturer(word))
        .and_then(|method| method.definition_body_at)
    else {
        return Vec::new();
    };
    (usize::from(body) < args.len())
        .then_some(vec![(body, ArgRole::Body)])
        .unwrap_or_default()
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "oo::class",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec {
            roles: &[tcl_registry::evaluation_context::RoleEvaluationContext {
                roles: &[
                    ArgRole::Body,
                    ArgRole::VarWrite,
                    ArgRole::VarRead,
                    ArgRole::VarCell,
                ],
                context: tcl_registry::evaluation_context::EvaluationContext {
                    frame: const {
                        tcl_registry::evaluation_context::EvaluationFrame::for_definition_profile(
                            &tcl_registry::definer::TCLOO_PROFILE,
                        )
                    },
                    ..tcl_registry::evaluation_context::EvaluationContext::INVOKING
                },
            }],
            ..tcl_registry::evaluation_context::EvaluationContextSpec::CALLER
        }),
        native_compilation: Some(OO_NATIVE_COMPILATION),
        runtime_backing: RuntimeBacking::shipped("oo::class"),
        traits: Traits::NOT_PROC_FACTORY
            | Traits::IS_OO_METACLASS
            | Traits::LANGUAGE_KEYWORD
            | Traits::DEFINES_PROCEDURE,
        surface: Some(SpecSurface::TCL86_PLUS),
        arity: Arity::at_least(1),
        arg_role_resolver: Some(oo_class_arg_roles),
        arg_role_resolver_roles: &[ArgRole::Body],
        return_type: Some(TclType::String),
        subcommands: ROOT_CLASS_SUBCOMMANDS,
        prefix_matching: PrefixMatching::Strict,
        // Bodies of `oo::class create / new / createWithNamespace`
        // run in a TclOO definition context (not the caller's frame).
        body_kind: BodyKind::Structural,
        hover: Some(HoverSnippet {
            summary: "class of all classes",
            synopsis: &[
                "oo::class method ?arg ...?",
                "oo::class create name ?definition?",
                "oo::class destroy",
            ],
            snippet: "Classes are objects that manufacture other objects according to a pattern stored in the factory object (the class): create makes an instance with an explicit name, new makes one with an automatically generated unique name. oo::class is the class of all classes — every class, including oo::class itself, is an instance of oo::class, and oo::class is a subclass of oo::object, so every class is also an object. oo::class hides its own new method on itself, so a brand-new class should always be made with create; a class made that way still exports a normal, working new of its own for creating instances. The constructor takes a single optional argument, passed on to oo::define together with the new class's name, so a class body can be supplied directly at creation time. There is no explicit destructor: destroying a class also destroys all its subclasses, instances, and any objects it has been mixed into. The non-exported createWithNamespace method behaves like create but additionally lets the caller name the instance's internal namespace explicitly.",
            source: "Tcl man page class.n",
            examples: "oo::class create fruit {\n    method eat {} {\n        puts \"yummy!\"\n    }\n}\noo::class create banana {\n    superclass fruit\n    constructor {} {\n        my variable peeled\n        set peeled 0\n    }\n    method peel {} {\n        my variable peeled\n        set peeled 1\n        puts \"skin now off\"\n    }\n    method edible? {} {\n        my variable peeled\n        return $peeled\n    }\n    method eat {} {\n        if {![my edible?]} {\n            my peel\n        }\n        next\n    }\n}\nset b [banana new]\n$b eat    ;# prints \"skin now off\" and \"yummy!\"\nfruit destroy\n$b eat    ;# error \"unknown command\"",
            return_value: "The fully qualified name of the newly created class for create; destroy returns an empty string.",
        }),
        forms: FORMS,
        side_effects: tcl_registry::knowledge::Knowledge::declared(SIDE_EFFECTS),
        definition_body: Some(&crate::grammar::TCLOO_GRAMMAR),
        manufacturer_methods: crate::grammar::TCLOO_ROOT_CLASS_MANUFACTURERS,
        ..CommandSpec::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use tcl_dialect::model::{Family, SurfaceQuery};

    use tcl_registry::{
        CallbackKinds, CommandBindingTransition, CommandRegistry, ObjectDispatchKind,
        ObjectDispatchTarget, ObjectDispatchTransition, ObjectPrivateNamespace, StateTransition,
        StateTransitionCommit, WorldStateDomain,
    };

    #[test]
    fn class_creation_keeps_opaque_native_target_and_conditional_commit() {
        crate::install_test_surface();
        // Implementation contract: naming.invocation.known-native-byte-values
        // docs/design/analysis/name-resolution-proofs/known-native-byte-values.md
        for value in [
            b"C\xed\xa0\x80".as_slice(),
            b"C\0tail".as_slice(),
            b"C\xff".as_slice(),
        ] {
            let words = [
                tcl_registry::InvocationWord::Literal("create"),
                tcl_registry::InvocationWord::KnownBytes(value),
                tcl_registry::InvocationWord::Literal(""),
            ];
            let transitions = super::CLASS_CREATE_TRANSITIONS
                .resolve(tcl_registry::InvocationArguments::structured(&words));
            assert!(
                transitions
                    .facts()
                    .iter()
                    .all(|fact| fact.commit == StateTransitionCommit::OnOkOnly)
            );
            assert!(!transitions.widens(tcl_registry::StateTransitionDomain::CommandBindings));
            assert!(!transitions.widens(tcl_registry::StateTransitionDomain::Namespaces));
            assert!(!transitions.widens(tcl_registry::StateTransitionDomain::ObjectDispatch));
            assert!(transitions.facts().iter().any(|fact| matches!(&fact.transition,
                StateTransition::CommandBinding(CommandBindingTransition::Define { name, .. })
                    if name.native_bytes() == Some(value) && name.literal().is_none() && name.argument_index() == Some(1))));
            assert!(transitions.facts().iter().any(|fact| matches!(&fact.transition,
                StateTransition::ObjectDispatch(ObjectDispatchTransition::Create { target: ObjectDispatchTarget::Named(name), .. })
                    if name.native_bytes() == Some(value) && name.argument_index() == Some(1))));
        }
        for target in [
            tcl_registry::InvocationWord::KnownBytes(b""),
            tcl_registry::InvocationWord::KnownBytes(b"\0tail"),
            tcl_registry::InvocationWord::Dynamic,
        ] {
            let words = [tcl_registry::InvocationWord::Literal("create"), target];
            let transitions = super::CLASS_CREATE_TRANSITIONS
                .resolve(tcl_registry::InvocationArguments::structured(&words));
            assert!(!transitions.facts().iter().any(|fact| matches!(
                fact.transition,
                StateTransition::CommandBinding(CommandBindingTransition::Define { .. })
            )));
        }
    }

    #[test]
    fn class_create_records_command_dispatch_and_independent_private_namespace() {
        crate::install_test_surface();
        let registry = CommandRegistry::build_default();
        let invocation = registry
            .resolve_invocation(
                "oo::class",
                &["create", "::C", "{}"],
                Some(SurfaceQuery::core(Family::Tcl, "8.6")),
            )
            .expect("oo::class create must resolve");
        let transitions = invocation.state_transitions();
        assert!(
            transitions
                .facts()
                .iter()
                .all(|fact| fact.commit == StateTransitionCommit::OnOkOnly)
        );
        assert!(transitions.facts().iter().any(|fact| matches!(
            &fact.transition,
            StateTransition::CommandBinding(CommandBindingTransition::Define { name, .. })
                if name.literal() == Some("::C")
        )));
        assert!(transitions.facts().iter().any(|fact| matches!(
            &fact.transition,
            StateTransition::ObjectDispatch(ObjectDispatchTransition::Create {
                target: ObjectDispatchTarget::Named(target),
                private_namespace: ObjectPrivateNamespace::Fresh,
                kind: ObjectDispatchKind::Class,
            }) if target.literal() == Some("::C")
        )));

        let effects = invocation.effects();
        assert!(
            !effects
                .accesses()
                .iter()
                .any(|access| access.domain == WorldStateDomain::InterpreterPolicy)
        );
        assert!(effects.callback().kinds.contains(CallbackKinds::SCRIPT));
    }

    #[test]
    fn class_creation_owns_installation_write_but_keeps_body_and_trace_callbacks() {
        crate::install_test_surface();
        // Implementation contract: naming.tcloo.class-installation-effect-coverage-contract
        // docs/design/analysis/name-resolution-proofs/tcloo-class-installation-effect-coverage-contract.md
        use tcl_native_model::InvocationDialect;
        use tcl_registry::{
            EffectAccessMode, InvocationWord, InvocationWords, StateTransitionDomain,
            WorldEffectWriteSource,
        };
        let registry = CommandRegistry::build_default();
        for release in [
            tcl_dialect::TclVersion::V8_6,
            tcl_dialect::TclVersion::V9_0,
            tcl_dialect::TclVersion::V9_1,
        ] {
            let dialect = InvocationDialect::for_version(release);
            let arguments = [
                InvocationWord::Literal("create"),
                InvocationWord::Literal("C"),
                InvocationWord::Literal("rename ::oo::class {}; error BODY"),
            ];
            let selected = registry
                .resolve_structured_invocation(
                    InvocationWords::structured(InvocationWord::Literal("oo::class"), &arguments)
                        .with_dialect(dialect),
                    dialect.authoring_query(),
                )
                .resolved()
                .expect("selected class creation");
            let facts = selected.facts();
            assert!(
                facts
                    .transition_effect_coverage
                    .entries()
                    .iter()
                    .any(|coverage| coverage.covers(
                        WorldEffectWriteSource::LegacyCommandTable,
                        WorldStateDomain::CommandBindings
                    ))
            );
            let effects = selected.effects();
            assert!(
                !effects
                    .accesses()
                    .iter()
                    .any(|access| access.domain == WorldStateDomain::CommandBindings
                        && !matches!(access.mode, EffectAccessMode::Read))
            );
            assert!(
                effects
                    .accesses()
                    .iter()
                    .any(|access| access.domain == WorldStateDomain::CommandTraces)
            );
            assert!(effects.callback().kinds.contains(CallbackKinds::SCRIPT));
            assert!(effects.callback().kinds.contains(CallbackKinds::TRACE));
            assert!(effects.requires_world_barrier());

            let unknown = [
                InvocationWord::Literal("create"),
                InvocationWord::Dynamic,
                InvocationWord::Literal(""),
            ];
            let selected = registry
                .resolve_structured_invocation(
                    InvocationWords::structured(InvocationWord::Literal("oo::class"), &unknown)
                        .with_dialect(dialect),
                    dialect.authoring_query(),
                )
                .resolved()
                .expect("unknown class name retains transition uncertainty");
            assert!(
                selected
                    .state_transitions()
                    .widens(StateTransitionDomain::CommandBindings)
            );
        }
    }

    #[test]
    fn original_stock_metaclass_compilation_has_no_hook_without_factory_authority() {
        crate::install_test_surface();
        // Implementation contract: naming.tcloo.original-stock-metaclass-no-hook-selection
        // docs/design/analysis/name-resolution-proofs/tcloo-original-stock-metaclass-no-hook-selection.md
        use tcl_registry::native_compilation::{
            NativeCompilationContext, NativeCompilationGrammar, NativeCompilationSelection,
            NativeCompilationWordShape,
        };
        let registry = CommandRegistry::build_default();
        for version in tcl_dialect::TclVersion::ALL {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            for (name, since) in [
                ("oo::class", tcl_dialect::TclVersion::V8_6),
                ("oo::configurable", tcl_dialect::TclVersion::V9_0),
                ("oo::abstract", tcl_dialect::TclVersion::V9_0),
                ("oo::singleton", tcl_dialect::TclVersion::V9_0),
            ] {
                let spec = registry.get_for_surface(name, dialect.authoring_query());
                if version < since {
                    assert!(spec.is_none(), "{version:?}: {name}");
                    continue;
                }
                let arguments = [
                    tcl_registry::InvocationWord::Literal("create"),
                    tcl_registry::InvocationWord::Literal("C"),
                    tcl_registry::InvocationWord::Literal(""),
                ];
                let words = tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal(name),
                    &arguments,
                )
                .with_dialect(dialect);
                let selected = registry
                    .resolve_structured_invocation(words, dialect.authoring_query())
                    .resolved()
                    .expect("actual available stock metaclass");
                let compilation = selected
                    .facts()
                    .native_compilation
                    .expect("selected no-hook registration");
                assert_eq!(compilation.grammar, NativeCompilationGrammar::NoHook);
                assert_eq!(compilation.compiler_hook_presence(dialect), Some(false));
                assert_eq!(
                    compilation.select(
                        words,
                        &[NativeCompilationWordShape::Literal; 4],
                        Some(dialect),
                        NativeCompilationContext::default()
                    ),
                    NativeCompilationSelection::Generic
                );
            }
        }
    }

    #[test]
    fn every_registered_metaclass_create_uses_shared_lifecycle_data() {
        crate::install_test_surface();
        let registry = CommandRegistry::build_default();
        for (metaclass, dialect) in [
            ("oo::class", Some(SurfaceQuery::core(Family::Tcl, "8.6"))),
            ("oo::abstract", Some(SurfaceQuery::core(Family::Tcl, "9.0"))),
            (
                "oo::configurable",
                Some(SurfaceQuery::core(Family::Tcl, "9.0")),
            ),
            (
                "oo::singleton",
                Some(SurfaceQuery::core(Family::Tcl, "9.0")),
            ),
        ] {
            let transitions = registry
                .resolve_invocation(metaclass, &["create", "::C", "{}"], dialect)
                .unwrap_or_else(|| panic!("{metaclass} create must resolve"))
                .state_transitions();
            assert!(
                transitions.facts().iter().any(|fact| {
                    fact.commit == StateTransitionCommit::OnOkOnly
                        && matches!(
                            &fact.transition,
                            StateTransition::CommandBinding(CommandBindingTransition::Define {
                                name,
                                ..
                            }) if name.literal() == Some("::C")
                        )
                }),
                "{metaclass} lacked its named command-binding lifecycle"
            );
            assert!(
                transitions.facts().iter().any(|fact| {
                    fact.commit == StateTransitionCommit::OnOkOnly
                        && matches!(
                            &fact.transition,
                            StateTransition::ObjectDispatch(ObjectDispatchTransition::Create {
                                target: ObjectDispatchTarget::Named(target),
                                kind: ObjectDispatchKind::Class,
                                ..
                            }) if target.literal() == Some("::C")
                        )
                }),
                "{metaclass} lacked its class dispatch lifecycle"
            );
        }
    }
}
