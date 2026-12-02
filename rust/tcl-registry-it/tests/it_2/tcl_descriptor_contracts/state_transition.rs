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

use tcl_registry::invocation_words::InvocationWordKind;
use tcl_registry::state_transition::{
    AliasWords, CallerFrameSelection, CommandBindingTransition, NamespaceTransition,
    StateTransition, StateTransitionCommit, StateTransitionDomain, TransitionSubject,
    VariableAliasDestination, VariableAliasTarget,
};
use tcl_registry::{InvocationArguments, InvocationWord, InvocationWords};

#[test]
fn original_namespace_patterns_close_only_their_represented_byte_ordinals() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-byte-pattern-transfers
    // docs/design/analysis/name-resolution-proofs/namespace-original-byte-pattern-transfers.md
    for version in tcl_dialect::TclVersion::ALL {
        let registry =
            tcl_registry::model::ingress::static_context_for(version.dialect_profile_name())
                .commands();
        let namespace = registry.get("namespace").unwrap();
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        for operation in ["export", "import", "forget"] {
            let descriptor = namespace
                .subcommands
                .iter()
                .find(|entry| entry.name == operation)
                .and_then(|entry| entry.state_transitions.stated())
                .unwrap();
            let words = [
                tcl_registry::InvocationWord::Literal(operation),
                tcl_registry::InvocationWord::KnownBytes(b"p\xed\xa0\x80"),
            ];
            let transitions =
                descriptor.resolve(InvocationArguments::structured(&words).with_dialect(dialect));
            assert!(
                transitions
                    .facts()
                    .iter()
                    .all(|fact| !matches!(fact.transition, StateTransition::Widen(_))),
                "{version:?}: {operation}"
            );
            let pattern = match &transitions.facts()[0].transition {
                StateTransition::Namespace(
                    NamespaceTransition::Export { patterns, .. }
                    | NamespaceTransition::Forget { patterns, .. },
                ) => &patterns[0],
                StateTransition::Namespace(NamespaceTransition::Import {
                    patterns, force, ..
                }) => {
                    assert_eq!(*force, Some(false));
                    &patterns[0]
                }
                _ => panic!("selected namespace pattern operation"),
            };
            assert_eq!(pattern.native_bytes(), Some(b"p\xed\xa0\x80".as_slice()));
            assert_eq!(pattern.argument_index(), Some(1));
            let words = [
                tcl_registry::InvocationWord::Literal(operation),
                tcl_registry::InvocationWord::Dynamic,
            ];
            let unknown =
                descriptor.resolve(InvocationArguments::structured(&words).with_dialect(dialect));
            assert!(
                unknown
                    .facts()
                    .iter()
                    .any(|fact| matches!(fact.transition, StateTransition::Widen(_)))
            );
        }
    }
}

/// The subjects an alias or command-binding fact names.
fn alias_and_binding_subjects(transition: &StateTransition) -> Vec<&TransitionSubject> {
    match transition {
        StateTransition::VariableCellAlias(alias) => {
            let mut subjects = vec![&alias.local];
            match &alias.target {
                VariableAliasTarget::Global { variable }
                | VariableAliasTarget::CurrentNamespace { variable } => subjects.push(variable),
                VariableAliasTarget::CallerSelectedFrame { frame, variable } => {
                    if let CallerFrameSelection::Explicit(level) = frame {
                        subjects.push(level);
                    }
                    subjects.push(variable);
                }
                VariableAliasTarget::Namespace {
                    namespace,
                    variable,
                } => subjects.extend([namespace, variable]),
            }
            subjects
        }
        StateTransition::CommandBinding(binding) => match binding {
            CommandBindingTransition::Define { name, .. } => vec![name],
            CommandBindingTransition::Move { from, to } => vec![from, to],
            CommandBindingTransition::Delete { interpreter, name } => {
                interpreter.iter().chain([name]).collect()
            }
            CommandBindingTransition::Alias {
                source_interpreter,
                alias,
                target_interpreter,
                target,
                arguments,
                target_lookup: _,
            } => [source_interpreter, alias, target_interpreter, target]
                .into_iter()
                .chain(arguments)
                .collect(),
            CommandBindingTransition::Unknown { operands } => operands.iter().collect(),
        },
        _ => Vec::new(),
    }
}

fn assert_alias_subject_correspondence(
    subject: &TransitionSubject,
    command: &str,
    words: &[InvocationWord<'_>],
    computed: usize,
) {
    match subject {
        TransitionSubject::Unknown { argument_index, .. } => assert_eq!(
            *argument_index, computed,
            "`{command}` {words:?}: an unknown subject stands at the computed word"
        ),
        TransitionSubject::Literal(name) => assert!(
            words
                .iter()
                .any(|word| word.literal() == Some(name.as_str())),
            "`{command}` {words:?} states `{name}`, which no literal word spells"
        ),
        TransitionSubject::LocatedLiteral {
            value,
            argument_index,
        } => {
            assert_eq!(
                words.get(*argument_index).and_then(|word| word.literal()),
                Some(value.as_str()),
                "`{command}` {words:?}: known value retains its own operand"
            );
        }
        TransitionSubject::LocatedNativeBytes {
            value,
            argument_index,
        } => {
            assert_eq!(
                words
                    .get(*argument_index)
                    .and_then(|word| word.native_bytes()),
                Some(value.as_slice()),
                "`{command}` {words:?}: native value retains its own operand"
            );
        }
    }
}

fn dynamic_alias_cases() -> &'static [(
    &'static str,
    &'static [InvocationWord<'static>],
    usize,
    StateTransitionDomain,
)] {
    use StateTransitionDomain::{CommandBindings, VariableCells};
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    &[
        ("global", &[Dynamic, Literal("g")], 0, VariableCells),
        ("variable", &[Dynamic, Literal("1")], 0, VariableCells),
        (
            "namespace",
            &[Literal("upvar"), Dynamic, Literal("o"), Literal("l")],
            1,
            VariableCells,
        ),
        (
            "namespace",
            &[Literal("upvar"), Literal("::a"), Literal("o"), Dynamic],
            3,
            VariableCells,
        ),
        (
            "proc",
            &[Dynamic, Literal("a"), Literal("b")],
            0,
            CommandBindings,
        ),
        ("rename", &[Dynamic, Literal("new")], 0, CommandBindings),
        ("rename", &[Literal("old"), Dynamic], 1, CommandBindings),
        (
            "interp",
            &[
                Literal("alias"),
                Literal("i"),
                Dynamic,
                Literal("j"),
                Literal("t"),
            ],
            2,
            CommandBindings,
        ),
    ]
}

/// The witness the analyser's isolated per-item pass needs before it
/// consumes transitions (`registry-consumer-contracts.md` § *The
/// analyser*): no shipped alias or command-binding resolver states a name
/// the source does not spell. A computed word reaches a fact only as a
/// typed unknown subject at its own index — the shipped `upvar` states
/// its alias with unknown frame/name operands, a derived resolver states
/// none. Unknown identities remain in positioned alias operands or widen
/// their declared domain; a consumer never binds a name it cannot read.
#[test]
fn alias_and_binding_resolvers_abstain_on_a_dynamic_word() {
    // Implementation contract: naming.invocation.effective-transition-operands
    // docs/design/analysis/name-resolution-proofs/effective-transition-operands.md
    use StateTransitionDomain::VariableCells;
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl9.0");
    let registry = context.commands();
    let dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
    let cases = dynamic_alias_cases();
    for &(command, words, computed, domain) in cases {
        let invocation = registry
            .resolve_structured_invocation(
                InvocationWords::structured(Literal(command), words).with_dialect(dialect),
                Some(context.context().authoring_query()),
            )
            .resolved()
            .unwrap_or_else(|| panic!("`{command}` resolves"));
        let transitions = invocation.state_transitions();
        assert!(
            transitions.widens(domain),
            "`{command}` {words:?} widens {domain:?}: {transitions:#?}"
        );
        for fact in transitions.facts() {
            for subject in alias_and_binding_subjects(&fact.transition) {
                assert_alias_subject_correspondence(subject, command, words, computed);
            }
        }
    }

    // Shipped upvar retains the unknown identity in its exact alias
    // operands. Establishing a link does not erase unrelated cells or
    // traces, unlike the widening used by derived alias resolvers.
    for (words, computed) in [
        ([Literal("1"), Dynamic, Literal("l")], 1),
        ([Literal("1"), Literal("o"), Dynamic], 2),
        ([Dynamic, Literal("o"), Literal("l")], 0),
    ] {
        let invocation = registry
            .resolve_structured_invocation(
                InvocationWords::structured(Literal("upvar"), &words).with_dialect(dialect),
                Some(context.context().authoring_query()),
            )
            .resolved()
            .expect("selected upvar metadata");
        let transitions = invocation.state_transitions();
        assert!(!transitions.widens(VariableCells));
        assert!(!transitions.widens(StateTransitionDomain::VariableTraces));
        let [fact] = transitions.facts() else {
            panic!("one positioned alias: {transitions:#?}");
        };
        let StateTransition::VariableCellAlias(alias) = &fact.transition else {
            panic!("unknown identity stays in the alias: {fact:#?}");
        };
        assert_eq!(
            alias.destination,
            VariableAliasDestination::CurrentNamespaceOrLocal
        );
        assert_eq!(
            alias.words,
            AliasWords {
                local: 2,
                target: 1
            }
        );
        assert!(!alias.writes_value);
        assert_eq!(
            fact.commit,
            StateTransitionCommit::MayCommitBeforeAbruptCompletion
        );
        assert!(matches!(
            alias.target,
            VariableAliasTarget::CallerSelectedFrame {
                frame: CallerFrameSelection::Explicit(_),
                ..
            }
        ));
        let subjects = alias_and_binding_subjects(&fact.transition);
        assert!(
            subjects.iter().any(|subject| matches!(
                subject,
                TransitionSubject::Unknown {
                    argument_index,
                    word_kind: InvocationWordKind::Dynamic,
                } if *argument_index == computed
            )),
            "{words:?}: computed operand remains unknown"
        );
        for subject in subjects {
            assert_alias_subject_correspondence(subject, "upvar", &words, computed);
        }
    }
}
