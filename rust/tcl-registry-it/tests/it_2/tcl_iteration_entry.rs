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

use tcl_registry::InvocationArguments;
use tcl_registry::iteration_entry::*;

use tcl_registry::{InvocationWord, InvocationWords};

#[test]
fn finite_native_pairs_keep_order_padding_and_dynamic_withdrawals() {
    super::install_surfaces();
    use InvocationWord::{Dynamic, Literal as L};
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(environment).unit_profile();
        let registry = tcl_registry::CommandRegistry::build_default();
        let words = [L("x y"), L("a b c"), L("z"), L("1 2 3"), L("")];
        let arguments = InvocationArguments::structured(&words)
            .with_dialect(tcl_native_model::InvocationDialect::of_profile(profile));
        let selection = registry.resolve_structured_invocation(
            InvocationWords::from_arguments(L("foreach"), arguments),
            None,
        );
        let invocation = selection.resolved().unwrap();
        let facts = invocation.facts();
        let finite = facts.finite_iteration(arguments).unwrap();
        assert_eq!(finite.iterations(), 3);
        assert_eq!(
            finite.bindings(0).unwrap(),
            [
                (b"x".as_slice(), b"a".as_slice()),
                (b"y".as_slice(), b"b".as_slice()),
                (b"z".as_slice(), b"1".as_slice())
            ]
        );
        assert_eq!(
            finite.bindings(1).unwrap(),
            [
                (b"x".as_slice(), b"c".as_slice()),
                (b"y".as_slice(), b"".as_slice()),
                (b"z".as_slice(), b"2".as_slice())
            ]
        );
        assert_eq!(
            finite.bindings(2).unwrap(),
            [
                (b"x".as_slice(), b"".as_slice()),
                (b"y".as_slice(), b"".as_slice()),
                (b"z".as_slice(), b"3".as_slice())
            ]
        );
        assert!(finite.bindings(3).is_none());
        let words = [L("x"), Dynamic, L("")];
        let unknown = InvocationArguments::structured(&words)
            .with_dialect(tcl_native_model::InvocationDialect::of_profile(profile));
        assert!(facts.finite_iteration(unknown).is_none());
    }
}

#[test]
fn conditional_source_count_retains_only_known_paired_list_shape() {
    super::install_surfaces();
    use InvocationWord::{Dynamic, Expanded, Literal as L};
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(environment).unit_profile();
        let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
        let registry = tcl_registry::CommandRegistry::build_default();
        let seed = [L("i"), L("1 2 3"), L("")];
        let arguments = InvocationArguments::structured(&seed).with_dialect(dialect);
        let selection = registry.resolve_structured_invocation(
            InvocationWords::from_arguments(L("foreach"), arguments),
            None,
        );
        let selected = selection.resolved().unwrap();
        let facts = selected.facts();
        let binding = selected.conditional_source_single_loop_binding();
        if environment == "jim" {
            assert!(binding.is_none());
        } else {
            let binding = binding.expect("conditional single binder");
            assert_eq!(binding.operand(), 0);
            assert_eq!(binding.name(), b"i");
            assert!(binding.direct_phase_preserves_lookup());
            assert_eq!(
                binding.receiver_form(),
                tcl_registry::resolved_invocation::VariableReceiverOperandForm::Combined
            );
        }
        let multiple = [L("i j"), L("1 2"), L("")];
        let multiple = InvocationArguments::structured(&multiple).with_dialect(dialect);
        let multiple_selection = registry.resolve_structured_invocation(
            InvocationWords::from_arguments(L("foreach"), multiple),
            None,
        );
        assert!(
            multiple_selection
                .resolved()
                .unwrap()
                .conditional_source_single_loop_binding()
                .is_none()
        );
        for (values, expected) in [("", 0), ("1", 1), ("1 2 3", 3)] {
            let words = [L("i"), L(values), L("")];
            let args = InvocationArguments::structured(&words).with_dialect(dialect);
            assert_eq!(
                facts
                    .conditional_source_finite_iteration(args)
                    .unwrap()
                    .iterations(),
                expected,
                "{environment} {values:?}"
            );
            assert_eq!(facts.finite_iteration(args).unwrap().iterations(), expected);
        }
        for words in [
            [L("i"), Dynamic, L("")],
            [Expanded, L("1"), L("")],
            [L(""), L("1"), L("")],
        ] {
            let args = InvocationArguments::structured(&words).with_dialect(dialect);
            assert!(
                facts.conditional_source_finite_iteration(args).is_none(),
                "{environment} {words:?}"
            );
        }
        let words = [L("i"), L("{"), L("")];
        let args = InvocationArguments::structured(&words).with_dialect(dialect);
        let count = facts
            .conditional_source_finite_iteration(args)
            .map(ConditionalSourceFiniteIteration::iterations);
        assert_eq!(count, (environment == "jim").then_some(1), "{environment}");
    }
}

#[test]
#[allow(clippy::too_many_lines)] // one end-to-end scenario
fn conditional_single_binder_declines_other_profiles_and_handlers() {
    const EXTRA: &[tcl_registry::side_effects::SideEffect] = &[
        tcl_registry::iteration_entry::PAIRED_LOOP_LEGACY_EFFECTS[0],
        tcl_registry::side_effects::SideEffect {
            target: tcl_registry::side_effects::SideEffectTarget::FileIo,
            writes: true,
            ..tcl_registry::side_effects::SideEffect::DEFAULT
        },
    ];
    use InvocationWord::Literal as L;
    let registry = tcl_registry::CommandRegistry::build_default();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").unit_profile();
    let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
    let words = [L("i"), L("1 2 3"), L("")];
    let arguments = InvocationArguments::structured(&words).with_dialect(dialect);
    let lmap = registry
        .resolve_structured_invocation(InvocationWords::from_arguments(L("lmap"), arguments), None);
    assert!(
        lmap.resolved()
            .unwrap()
            .conditional_source_single_loop_binding()
            .is_none()
    );
    let foreach = registry.resolve_structured_invocation(
        InvocationWords::from_arguments(L("foreach"), arguments),
        None,
    );
    let selected = foreach.resolved().unwrap();
    assert!(selected.conditional_source_single_loop_binding().is_some());
    let mut extra = selected;
    extra.semantics.side_effects = tcl_registry::knowledge::Knowledge::Partial(EXTRA);
    assert!(extra.conditional_source_single_loop_binding().is_none());
    let mut declined = selected;
    declined.semantics.value =
        tcl_registry::value_transfer::declaration::ResolvedSemantics::Declined {
            scope: tcl_registry::value_transfer::declaration::DeclarationScope::Form,
        };
    assert!(declined.conditional_source_single_loop_binding().is_none());
    let mut explicit_world = selected;
    explicit_world.semantics.world_effects.form = tcl_registry::knowledge::Knowledge::Partial(
        tcl_registry::world_effect::WorldEffectDescriptor::EMPTY,
    );
    assert!(
        explicit_world
            .conditional_source_single_loop_binding()
            .is_none()
    );
    let mut transition = selected;
    transition.semantics.state_transitions.form =
        Some(tcl_registry::state_transition::StateTransitionDescriptor::EMPTY);
    assert!(
        transition
            .conditional_source_single_loop_binding()
            .is_none()
    );
    let mut invalid_arity = selected;
    invalid_arity.semantics.arity = tcl_registry::Arity::exact(0);
    assert!(
        invalid_arity
            .conditional_source_single_loop_binding()
            .is_none()
    );
    let mut extra_body = selected;
    extra_body.semantics.body_execution =
        Some(tcl_registry::body_execution::BodyExecutionSpec::DeferredGlobalScript);
    assert!(
        extra_body
            .conditional_source_single_loop_binding()
            .is_none()
    );
    let mut wrong_body = selected;
    wrong_body.semantics.successful_handler =
        Some(tcl_registry::native_compilation::SuccessfulHandlerSpec::Leaf);
    assert!(
        wrong_body
            .conditional_source_single_loop_binding()
            .is_none()
    );
    let effects = selected.facts().effects;
    assert_eq!(
        effects.callback().kinds,
        tcl_registry::world_effect::CallbackKinds::UNKNOWN
    );
    assert!(
        effects.accesses().iter().any(|access| access.domain
            == tcl_registry::world_effect::WorldStateDomain::HostCapabilities)
    );
    let f5 = tcl_registry::model::ingress::resolve_environment("f5-irules").unit_profile();
    let arguments = InvocationArguments::structured(&words)
        .with_dialect(tcl_native_model::InvocationDialect::of_profile(f5));
    let f5 = registry.resolve_structured_invocation(
        InvocationWords::from_arguments(L("foreach"), arguments),
        None,
    );
    assert!(
        f5.resolved()
            .unwrap()
            .conditional_source_single_loop_binding()
            .is_none()
    );
}

#[test]
fn conditional_paired_loop_refuses_effects_hidden_by_form_override() {
    super::install_surfaces();
    use InvocationWord::Literal as L;
    use tcl_registry::side_effects::{SideEffect, SideEffectTarget};
    use tcl_registry::{ArgRole, Arity};
    const EXTRA: &[SideEffect] = &[
        PAIRED_LOOP_LEGACY_EFFECTS[0],
        SideEffect {
            target: SideEffectTarget::FileIo,
            writes: true,
            ..SideEffect::DEFAULT
        },
    ];
    const FORMS: &[tcl_registry::forms::CommandForm] = &[tcl_registry::forms::CommandForm {
        name: "three",
        arity: Arity::exact(3),
        arg_roles: &[(0, ArgRole::LoopVarList), (2, ArgRole::Body)],
        side_effects: Some(tcl_registry::knowledge::Knowledge::declared(
            PAIRED_LOOP_LEGACY_EFFECTS,
        )),
        ..tcl_registry::forms::CommandForm::DEFAULT
    }];
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let mut spec = registry.get("foreach").unwrap().clone();
    spec.name = "test-paired-loop";
    spec.side_effects = tcl_registry::knowledge::Knowledge::Partial(EXTRA);
    spec.command_forms = FORMS;
    registry.insert(spec);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").unit_profile();
    let words = [L("i"), L("1 2 3"), L("")];
    let arguments = InvocationArguments::structured(&words)
        .with_dialect(tcl_native_model::InvocationDialect::of_profile(profile));
    let resolution = registry.resolve_structured_invocation(
        InvocationWords::from_arguments(L("test-paired-loop"), arguments),
        None,
    );
    let selected = resolution.resolved().expect("selected fixture");
    assert!(selected.form.is_some());
    assert_eq!(
        selected.semantics.side_effects.lower_bound(),
        PAIRED_LOOP_LEGACY_EFFECTS
    );
    assert_eq!(
        registry
            .get("test-paired-loop")
            .unwrap()
            .side_effects
            .lower_bound(),
        EXTRA
    );
    assert!(selected.conditional_source_single_loop_binding().is_none());
}

fn entry(environment: &str, command: &str, values: &[InvocationWord<'_>]) -> IterationEntry {
    let profile = tcl_registry::model::ingress::resolve_environment(environment).unit_profile();
    let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
    let registry = tcl_registry::CommandRegistry::build_default();
    let arguments = InvocationArguments::structured(values).with_dialect(dialect);
    let Some(invocation) = registry
        .resolve_structured_invocation(
            InvocationWords::from_arguments(InvocationWord::Literal(command), arguments),
            None,
        )
        .resolved()
    else {
        return IterationEntry::Unknown;
    };
    invocation.facts().iteration_entry(arguments)
}

#[test]
fn native_pairs_distinguish_required_empty_invalid_and_unknown_entry() {
    super::install_surfaces();
    use InvocationWord::{Dynamic, Expanded, Literal as L};
    use IterationEntry::{Empty, Invalid, Required, Unknown};
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        assert_eq!(
            entry(environment, "foreach", &[L("x"), L("a"), L("")]),
            Required
        );
        assert_eq!(
            entry(environment, "foreach", &[L("x"), L(""), L("")]),
            Empty
        );
        assert_eq!(
            entry(environment, "foreach", &[L("x"), Dynamic, L("")]),
            Unknown
        );
        assert_eq!(
            entry(environment, "foreach", &[Dynamic, L("a"), L("")]),
            Unknown
        );
        assert_eq!(
            entry(environment, "foreach", &[L(""), L("a"), L("")]),
            Invalid
        );
        assert_eq!(
            entry(
                environment,
                "foreach",
                &[L("x"), L("a"), L("y"), Dynamic, L("")]
            ),
            Required
        );
        assert_eq!(
            entry(environment, "foreach", &[Expanded, L("a"), L("")]),
            Unknown
        );
        let malformed = entry(environment, "foreach", &[L("x"), L("{"), L("")]);
        assert_eq!(
            malformed,
            if environment == "jim" {
                Required
            } else {
                Invalid
            }
        );
    }
    assert_eq!(entry("tcl8.6", "lmap", &[L("x"), L("a"), L("")]), Required);
    assert_eq!(entry("tcl8.4", "lmap", &[L("x"), L("a"), L("")]), Unknown);
    assert_eq!(
        entry("tcl9.1", "array", &[L("for"), L("x"), L("a"), L("")]),
        Unknown
    );
}
