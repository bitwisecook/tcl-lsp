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

use super::*;

#[test]
fn namespace_and_trace_widening_cover_every_partition() {
    let facts = [
        StateTransitionFact {
            transition: StateTransition::Widen(tcl_registry::StateTransitionWidening {
                domains: vec![StateTransitionDomain::Namespaces],
                subject: TransitionSubject::Literal("dynamic".to_owned()),
            }),
            commit: StateTransitionCommit::OnOkOnly,
        },
        StateTransitionFact {
            transition: StateTransition::Widen(tcl_registry::StateTransitionWidening {
                domains: vec![StateTransitionDomain::CommandTraces],
                subject: TransitionSubject::Literal("dynamic".to_owned()),
            }),
            commit: StateTransitionCommit::OnOkOnly,
        },
        StateTransitionFact {
            transition: StateTransition::Widen(tcl_registry::StateTransitionWidening {
                domains: vec![StateTransitionDomain::ExecutionTraces],
                subject: TransitionSubject::Literal("dynamic".to_owned()),
            }),
            commit: StateTransitionCommit::OnOkOnly,
        },
    ];
    let locations: Vec<_> = project_transition_facts(&facts)
        .into_iter()
        .map(|intent| intent.location)
        .collect();
    assert!(locations.iter().any(|location| matches!(
        location,
        WorldRegion::Scoped {
            kind: WorldRegionKind::NamespaceLookup,
            ..
        }
    )));
    assert!(locations.iter().any(|location| matches!(
        location,
        WorldRegion::Scoped {
            kind: WorldRegionKind::NamespaceUnknown,
            ..
        }
    )));
    assert!(locations.iter().any(|location| matches!(
        location,
        WorldRegion::Scoped {
            kind: WorldRegionKind::CommandTraces,
            ..
        }
    )));
    assert!(locations.iter().any(|location| matches!(
        location,
        WorldRegion::Scoped {
            kind: WorldRegionKind::ExecutionTraces,
            ..
        }
    )));
}

#[test]
fn trace_transition_projection_keeps_command_and_execution_tables_separate() {
    let facts = [
        StateTransitionFact {
            transition: StateTransition::Trace(tcl_registry::TraceTransition::Add {
                target: tcl_registry::TraceTarget::Command(TransitionSubject::Literal(
                    "worker".to_owned(),
                )),
                operations: tcl_registry::TraceOperationSet::Known(vec![
                    tcl_registry::TraceOperation::Rename,
                ]),
                prefix: TransitionSubject::Literal("callback".to_owned()),
            }),
            commit: StateTransitionCommit::OnOkOnly,
        },
        StateTransitionFact {
            transition: StateTransition::Trace(tcl_registry::TraceTransition::Add {
                target: tcl_registry::TraceTarget::Execution(TransitionSubject::Literal(
                    "worker".to_owned(),
                )),
                operations: tcl_registry::TraceOperationSet::Known(vec![
                    tcl_registry::TraceOperation::Enter,
                ]),
                prefix: TransitionSubject::Literal("callback".to_owned()),
            }),
            commit: StateTransitionCommit::OnOkOnly,
        },
    ];
    let locations: Vec<_> = project_transition_facts(&facts)
        .into_iter()
        .map(|intent| intent.location)
        .collect();
    assert!(locations.iter().any(|location| matches!(
        location,
        WorldRegion::Scoped {
            kind: WorldRegionKind::CommandTraces,
            subject: WorldSubjectScope::Named(name),
            ..
        } if name == "worker"
    )));
    assert!(locations.iter().any(|location| matches!(
        location,
        WorldRegion::Scoped {
            kind: WorldRegionKind::ExecutionTraces,
            subject: WorldSubjectScope::Named(name),
            ..
        } if name == "worker"
    )));
}

#[test]
fn variable_trace_removal_projects_placeholder_cell_and_trace_table() {
    let facts = [StateTransitionFact {
        transition: StateTransition::Trace(tcl_registry::TraceTransition::Remove {
            target: tcl_registry::TraceTarget::Variable(TransitionSubject::Literal(
                "item".to_owned(),
            )),
            operations: tcl_registry::TraceOperationSet::Known(vec![
                tcl_registry::TraceOperation::Write,
            ]),
            prefix: TransitionSubject::Literal("callback".to_owned()),
        }),
        commit: StateTransitionCommit::OnOkOnly,
    }];
    let intents = project_transition_facts(&facts);

    for kind in [
        WorldRegionKind::VariableStore,
        WorldRegionKind::VariableTraces,
    ] {
        assert!(intents.iter().any(|intent| {
            intent.kind == WorldStateIntentKind::Use
                && matches!(
                    &intent.location,
                    WorldRegion::Scoped {
                        kind: actual,
                        subject: WorldSubjectScope::Named(name),
                        ..
                    } if *actual == kind && name == "item"
                )
        }));
        assert!(intents.iter().any(|intent| {
            intent.kind == WorldStateIntentKind::Def
                && matches!(
                    &intent.location,
                    WorldRegion::Scoped {
                        kind: actual,
                        subject: WorldSubjectScope::Named(name),
                        ..
                    } if *actual == kind && name == "item"
                )
        }));
    }
}

#[test]
fn namespace_transition_projection_preserves_regions_and_commit_policy() {
    let facts = [
        StateTransitionFact {
            transition: StateTransition::Namespace(NamespaceTransition::Ensure {
                namespace: NamespaceTransitionTarget::Named(TransitionSubject::Literal(
                    "::a::b".to_owned(),
                )),
            }),
            commit: StateTransitionCommit::MayCommitBeforeAbruptCompletion,
        },
        StateTransitionFact {
            transition: StateTransition::Namespace(NamespaceTransition::Delete {
                namespace: NamespaceTransitionTarget::Named(TransitionSubject::Literal(
                    "::gone".to_owned(),
                )),
            }),
            commit: StateTransitionCommit::MayCommitBeforeAbruptCompletion,
        },
    ];
    let intents = project_transition_facts(&facts);

    assert!(intents.iter().any(|intent| matches!(
        &intent.location,
        WorldRegion::NamespaceLineage {
            interpreter: WorldInterpreterScope::Current,
            namespace: WorldNamespaceScope::Named(namespace),
        } if namespace == "::a::b"
    ) && intent.commit
        == StateTransitionCommit::MayCommitBeforeAbruptCompletion));
    assert!(intents.iter().any(|intent| matches!(
        &intent.location,
        WorldRegion::NamespaceSubtree {
            interpreter: WorldInterpreterScope::Current,
            namespace: WorldNamespaceScope::Named(namespace),
        } if namespace == "::gone"
    ) && intent.commit
        == StateTransitionCommit::MayCommitBeforeAbruptCompletion));
}

#[test]
fn rename_target_namespace_transition_projects_its_created_lineage() {
    // The registry emits this companion fact for `rename old
    // ::created::target`; Tcl creates the target namespace if it is
    // missing.  The world-state projection must retain that fact rather
    // than treating the move as only a command-table update.
    let facts = [StateTransitionFact {
        transition: StateTransition::Namespace(NamespaceTransition::Ensure {
            namespace: NamespaceTransitionTarget::Named(TransitionSubject::Literal(
                "::created".to_owned(),
            )),
        }),
        commit: StateTransitionCommit::MayCommitBeforeAbruptCompletion,
    }];

    assert!(
        project_transition_facts(&facts)
            .iter()
            .any(|intent| matches!(
                &intent.location,
                WorldRegion::NamespaceLineage {
                    interpreter: WorldInterpreterScope::Current,
                    namespace: WorldNamespaceScope::Named(namespace),
                } if namespace == "::created"
            ) && intent.commit
                == StateTransitionCommit::MayCommitBeforeAbruptCompletion)
    );
}

#[test]
fn interpreter_transitions_project_lifecycle_policy_and_reverse_alias_safety() {
    let facts = [
        StateTransitionFact {
            transition: StateTransition::Interpreter(InterpreterTransition::Create {
                interpreter: Some(TransitionSubject::Literal("child".to_owned())),
                safety: tcl_registry::ChildInterpreterSafety::Safe,
            }),
            commit: StateTransitionCommit::OnOkOnly,
        },
        StateTransitionFact {
            transition: StateTransition::Interpreter(InterpreterTransition::Delete {
                interpreter: TransitionSubject::Literal("child".to_owned()),
            }),
            commit: StateTransitionCommit::MayCommitBeforeAbruptCompletion,
        },
    ];
    let intents = project_transition_facts(&facts);

    assert!(intents.iter().any(|intent| matches!(
        &intent.location,
        WorldRegion::InterpreterWildcard {
            interpreter: WorldInterpreterScope::Named(path),
        } if path == "child"
    )));
    assert!(intents.iter().any(|intent| matches!(
        &intent.location,
        WorldRegion::Scoped {
            kind: WorldRegionKind::InterpreterTopology,
            interpreter: WorldInterpreterScope::Named(path),
            ..
        } if path == "child"
    )));
    assert!(intents.iter().any(|intent| matches!(
        (&intent.kind, &intent.location),
        (WorldStateIntentKind::Clobber, WorldRegion::Scoped {
            kind: WorldRegionKind::CommandBindings,
            interpreter: WorldInterpreterScope::Any,
            namespace: WorldNamespaceScope::Any,
            subject: WorldSubjectScope::Wildcard,
        }) if intent.commit == StateTransitionCommit::MayCommitBeforeAbruptCompletion
    )));
}

#[test]
fn object_lifecycle_projection_keeps_dispatch_namespace_and_private_variables() {
    let facts = [StateTransitionFact {
        transition: StateTransition::ObjectDispatch(ObjectDispatchTransition::Create {
            target: ObjectDispatchTarget::Named(TransitionSubject::Literal("::object".to_owned())),
            private_namespace: ObjectPrivateNamespace::Fresh,
            kind: tcl_registry::ObjectDispatchKind::Object,
        }),
        commit: StateTransitionCommit::OnOkOnly,
    }];
    let intents = project_transition_facts(&facts);

    assert!(intents.iter().any(|intent| matches!(
        (&intent.kind, &intent.location),
        (
            WorldStateIntentKind::Def,
            WorldRegion::Scoped {
                kind: WorldRegionKind::ObjectDispatch,
                subject: WorldSubjectScope::Named(name),
                ..
            }
        ) if name == "::object"
    )));
    assert!(intents.iter().any(|intent| matches!(
        (&intent.kind, &intent.location),
        (
            WorldStateIntentKind::Def,
            WorldRegion::Scoped {
                kind: WorldRegionKind::NamespaceLookup,
                namespace: WorldNamespaceScope::Any,
                ..
            }
        )
    )));
    assert!(intents.iter().any(|intent| matches!(
        (&intent.kind, &intent.location),
        (
            WorldStateIntentKind::Clobber,
            WorldRegion::Scoped {
                kind: WorldRegionKind::VariableStore,
                namespace: WorldNamespaceScope::Any,
                ..
            }
        )
    )));
    assert!(
        intents
            .iter()
            .all(|intent| intent.commit == StateTransitionCommit::OnOkOnly)
    );
}
