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
use crate::command_binding::{SourceAnalysisOptions, SourceCommandBindings};
use tcl_registry::native_compilation::{
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
};
use tcl_runtime_api::native_compilation::{
    NativeCompilationEntry, NativeCompilationNamespace, NativeInterpreterIdentity,
};

fn entry(implementation: NativeCommandImplementation) -> NativeCompilationEntry {
    NativeCompilationEntry {
        interpreter: NativeInterpreterIdentity {
            owner: 1,
            interpreter: 2,
        },
        epoch: 3,
        profile: tcl_dialect::DialectProfile::plain_tcl().cache_key(),
        invocation_policy: Some(tcl_dialect::DialectProfile::plain_tcl().cache_key()),
        expression_policy: None,
        execution_point: tcl_native_model::InvocationDialect::for_version(
            tcl_dialect::TclVersion::V9_0,
        )
        .execution_point(),
        execution_name_policy: None,
        name_protocol: Some(
            tcl_syntax::naming::NamePolicyProtocol::for_native_point(
                tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::TCL_9_0),
            )
            .unwrap(),
        ),
        compiled_variable_protocol: None,
        compiled_local_layout: None,
        oo_classes: None,
        ensemble_target_objects: None,
        source_string_protocol: None,
        lexer_grammar: None,
        inline_compilation_disabled: false,
        direct_evaluation: false,
        authored_tmm_static: None,
        namespace_variable_tables: None,
        empty_literal_world: None,
        compiler_pass_environment: None,
        command_resolvers: None,
        variable_observers:
            tcl_runtime_api::native_compilation::NativeVariableObserverPresence::Unknown,
        math_functions: None,
        closed: true,
        current_namespace: 0,
        frame: tcl_runtime_api::native_compilation::NativeCompilationFrame::Global,
        commands: vec![NativeCompilationBinding {
            slot: tcl_core_types::NativeByteCommandSlot::new(
                tcl_core_types::ByteNamespacePath::root(),
                "set".into(),
            ),
            namespace_token: 0,
            token: 4,
            implementation_generation: u64::MAX,
            compiler_hook: match &implementation {
                NativeCommandImplementation::Registry {
                    compiler_hook: true,
                    ..
                } => tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Present,
                NativeCommandImplementation::Registry {
                    compiler_hook: false,
                    ..
                } => tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Absent,
                _ => tcl_runtime_api::native_compilation::NativeCompilerHookPresence::Unknown,
            },
            implementation,
            compiler: None,
            procedure_header: None,
            has_execution_trace: false,
        }]
        .into(),
        namespaces: vec![NativeCompilationNamespace {
            path: tcl_core_types::ByteNamespacePath::root(),
            jim_namespace_object: None,
            token: 0,
            visible: true,
            exports: Vec::new(),
            command_path: Vec::new(),
            unknown_handler: None,
        }],
    }
}

fn select_fixture_native_point(
    snapshot: &mut NativeCompilationEntry,
    version: tcl_dialect::TclVersion,
) {
    let point = tcl_native_model::InvocationDialect::for_version(version)
        .execution_point()
        .expect("measured C fixture point");
    snapshot.execution_point = Some(point);
    snapshot.name_protocol = tcl_syntax::naming::NamePolicyProtocol::for_native_point(point);
    snapshot.source_string_protocol =
        Some(tcl_syntax::native_string::NativeStringProtocol::C(version));
    snapshot.lexer_grammar = Some(
        tcl_dialect::DialectProfile::find(version.dialect_profile_name())
            .unwrap()
            .grammar,
    );
    let mut identity = 1;
    snapshot.ensemble_target_objects = Some(snapshot.commands.iter().flat_map(|command| {
            command.compiler.as_ref().and_then(|compiler| compiler.ensemble.as_ref()).into_iter().flat_map(move |configuration| {
                configuration.map.iter().flat_map(move |(member, prefix)| prefix.iter().enumerate().map(move |(position, name)| (command.token, member.clone(), position, name.clone())))
            })
        }).map(|(token, member, position, name)| {
            let row = tcl_runtime_api::native_compilation::NativeEnsembleTargetObservation {
                ensemble_token: token, member, prefix_index: position, object_identity: identity,
                resident_name: name.clone(), primary: if name.is_some() { tcl_runtime_api::native_compilation::NativeEnsembleTargetPrimary::StockString } else { tcl_runtime_api::native_compilation::NativeEnsembleTargetPrimary::Unavailable },
            };
            identity += 1; row
        }).collect());
}

#[test]
fn observed_variable_policy_keeps_independent_command_provider_authority() {
    use tcl_syntax::naming::{
        ExecutionNamePolicy, MeasuredBigIpNameScope, NamePolicyProtocol, ObservedBigIpNamePolicy,
    };
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    let observed = ExecutionNamePolicy::ObservedBigIp(ObservedBigIpNamePolicy::for_measured_scope(
        MeasuredBigIpNameScope::BigIp21_1_0_1Build0_0_26TmmHttpRequest,
    ));
    snapshot.execution_name_policy = Some(observed);
    let native = snapshot.name_protocol.take().unwrap();
    assert_eq!(snapshot.command_name_policy(), None);
    assert_eq!(snapshot.execution_name_policy(), Some(observed));
    snapshot.name_protocol = Some(native);
    assert_eq!(snapshot.command_name_policy(), Some(native));
    let authored = NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_4);
    snapshot.name_protocol = Some(authored);
    assert_eq!(snapshot.command_name_policy(), Some(authored));
    assert_eq!(snapshot.execution_name_policy(), Some(observed));
}

#[test]
fn original_native_world_selects_policy_before_any_branch_and_never_reseeds_withdrawal() {
    // Implementation contract: naming.command.original-native-entry-world-bootstrap
    // docs/design/analysis/name-resolution-proofs/command-original-native-entry-world-bootstrap.md
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in tcl_dialect::TclVersion::ALL {
        let mut snapshot = entry(NativeCommandImplementation::Opaque);
        select_fixture_native_point(&mut snapshot, version);
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let mut state = super::super::ModuleCommandBindings::initial_with_options(
            &registry,
            SourceAnalysisOptions {
                native_entry: Some(&snapshot),
                invocation_dialect: Some(dialect),
                ..Default::default()
            },
            None,
        );
        let policy = snapshot.command_name_policy().unwrap();
        let root = state.source_root_namespace_key().unwrap();
        let before = (*state.original_command_world).clone();
        let mut selected_branch = before.clone();
        assert_eq!(selected_branch.select_policy(&state), Some(policy));
        assert_eq!(selected_branch, before);
        let mut joined = before.clone();
        assert!(!joined.join(&selected_branch));
        assert!(joined.scope(&root, policy).is_some());
        assert!(
            state
                .original_publication_at(
                    &tcl_core_types::ByteCommandSlot {
                        namespace: tcl_core_types::ByteNamespacePath::root(),
                        simple: "proc".into(),
                    },
                    policy
                )
                .is_none()
        );
        // A missing actual native row remains missing despite Registry
        // knowledge. No namespace geometry supplies that implementation.
        let key = tcl_names::command::SourceCommandKey::slot(root.clone(), "proc".into());
        assert_eq!(
            state.original_bindings_for_key(&key),
            Some(std::collections::BTreeSet::from([
                super::super::MayBinding::Missing
            ]))
        );
        std::sync::Arc::make_mut(&mut state.original_command_world).withdraw();
        state.install_runtime_entry(&snapshot);
        assert!(state.original_namespace_geometry(&root, policy).is_none());
    }
    let mut incomplete = entry(NativeCommandImplementation::Opaque);
    incomplete.closed = false;
    let state = super::super::ModuleCommandBindings::initial_with_options(
        &registry,
        SourceAnalysisOptions {
            native_entry: Some(&incomplete),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                tcl_dialect::TclVersion::V9_0,
            )),
            ..Default::default()
        },
        None,
    );
    assert!(
        state
            .original_namespace_geometry(
                &state.source_root_namespace_key().unwrap(),
                incomplete.command_name_policy().unwrap()
            )
            .is_none()
    );
}

#[test]
fn original_jim_native_world_keeps_root_lookup_without_unrelated_holder_geometry() {
    // Implementation contract: naming.command.original-native-entry-world-bootstrap
    // docs/design/analysis/name-resolution-proofs/command-original-native-entry-world-bootstrap.md
    let registry = tcl_registry::CommandRegistry::build_default();
    let point = tcl_dialect::model::DialectPoint::of_dialect_name(Some("jimtcl")).unwrap();
    let dialect = tcl_native_model::InvocationDialect::of_point(point);
    let mut snapshot = entry(NativeCommandImplementation::Registry {
        identity: "set".to_owned(),
        compiler_hook: false,
    });
    snapshot.execution_point = Some(point);
    snapshot.name_protocol = tcl_syntax::naming::NamePolicyProtocol::for_native_point(point);
    snapshot.source_string_protocol = Some(tcl_syntax::native_string::NativeStringProtocol::Jim084);
    snapshot.lexer_grammar = Some(dialect.lexer_grammar);
    snapshot.namespaces[0].jim_namespace_object = Some(tcl_core_types::NameBytes::default());
    snapshot.command_resolvers = Some(
        tcl_runtime_api::native_compilation::NativeCommandResolverInventory::captured(
            snapshot.interpreter,
            snapshot.epoch,
            tcl_runtime_api::native_compilation::NativeCommandResolverPresence::Absent,
        ),
    );
    let mut unrelated = snapshot.namespaces[0].clone();
    unrelated.token = 55;
    unrelated.path = tcl_core_types::ByteNamespacePath::from_segments(["unrelated"]);
    unrelated.jim_namespace_object = None;
    snapshot.namespaces.push(unrelated);
    let make_state = |snapshot: &NativeCompilationEntry| {
        super::super::ModuleCommandBindings::initial_with_options(
            &registry,
            SourceAnalysisOptions {
                native_entry: Some(snapshot),
                invocation_dialect: Some(dialect),
                ..Default::default()
            },
            None,
        )
    };
    let mut state = make_state(&snapshot);
    let policy = snapshot.command_name_policy().unwrap();
    let root = state.source_root_namespace_key().unwrap();
    assert_eq!(
        state.original_namespace_geometry(&root, policy),
        Some(tcl_names::namespace::SignatureNamespaceScope::Jim(
            tcl_core_types::NameBytes::default()
        ))
    );
    let absent_geometry = native_namespace_key(&snapshot, 55).unwrap();
    assert!(
        state
            .original_namespace_geometry(&absent_geometry, policy)
            .is_none()
    );
    let key = tcl_names::command::SourceCommandKey::slot(root.clone(), "set".into());
    let bindings = state.original_bindings_for_key(&key).unwrap();
    assert!(
        matches!(bindings.iter().next(), Some(super::super::MayBinding::Target(target))
            if target.token.as_ref().and_then(|token| token.runtime).is_some_and(|runtime|
                runtime.interpreter == snapshot.interpreter && runtime.token == 4))
    );
    assert_eq!(bindings.len(), 1);
    std::sync::Arc::make_mut(&mut state.original_command_world).withdraw();
    state.install_runtime_entry(&snapshot);
    assert!(state.original_namespace_geometry(&root, policy).is_none());

    let mut current_without_object = snapshot.clone();
    current_without_object.current_namespace = 55;
    assert!(
        make_state(&current_without_object)
            .original_namespace_geometry(&root, policy)
            .is_none()
    );
    let mut root_without_object = snapshot;
    root_without_object.namespaces[0].jim_namespace_object = None;
    assert!(
        make_state(&root_without_object)
            .original_namespace_geometry(&root, policy)
            .is_none()
    );
}

#[test]
fn native_lookup_cursor_keeps_ambiguous_paths_and_later_failures_separate() {
    use tcl_core_types::{ByteNamespacePath, NativeByteCommandSlot};
    use tcl_runtime_api::native_compilation::NativeCommandLookupUnavailable;
    for version in tcl_dialect::TclVersion::ALL {
        let mut snapshot = entry(NativeCommandImplementation::Opaque);
        select_fixture_native_point(&mut snapshot, version);
        for (token, components) in [(1, ["a:", "b"]), (2, ["a", ":b"])] {
            let path = ByteNamespacePath::from_segments(components);
            let mut namespace = snapshot.namespaces[0].clone();
            namespace.path = path.clone();
            namespace.token = token;
            // This invalid fallback must not invalidate an earlier hit.
            namespace.command_path = vec![99];
            snapshot.namespaces.push(namespace);
            let mut command = snapshot.commands[0].clone();
            command.namespace_token = token;
            command.token = token + 10;
            command.slot = NativeByteCommandSlot::new(path, "p".into());
            snapshot.commands.push(command);
        }
        assert_ne!(snapshot.namespaces[1].path, snapshot.namespaces[2].path);
        for token in [1, 2] {
            assert_eq!(
                snapshot
                    .lookup_command_bytes(token, b"p")
                    .unwrap()
                    .unwrap()
                    .token,
                token + 10
            );
            let mut cursor = snapshot.command_lookup_cursor(token, b"p").unwrap();
            let first = cursor.next_candidate().unwrap().unwrap();
            assert_eq!(first.namespace_token, token);
            assert_eq!(
                first.slot.namespace,
                snapshot.namespaces[usize::try_from(token).unwrap()].path
            );
            if version.has_namespace_path() {
                assert_eq!(
                    cursor.next_candidate(),
                    Err(NativeCommandLookupUnavailable::Namespace)
                );
            }
        }
        let duplicate = snapshot.namespaces[1].clone();
        snapshot.namespaces.push(duplicate);
        assert!(matches!(
            snapshot.command_lookup_cursor(1, b"p"),
            Err(NativeCommandLookupUnavailable::Namespace)
        ));
    }
}

#[test]
fn mutable_native_source_paths_stop_at_original_local_hits() {
    use super::super::ModuleCommandBindings;
    use tcl_core_types::{ByteNamespacePath, NativeByteCommandSlot};
    use tcl_names::command::SourceCommandKey;
    use tcl_names::namespace::SourceNamespaceKey;
    for version in tcl_dialect::TclVersion::ALL {
        let mut snapshot = entry(NativeCommandImplementation::Opaque);
        select_fixture_native_point(&mut snapshot, version);
        snapshot.commands.clear();
        for (token, components) in [
            (1, vec!["a:", "b"]),
            (2, vec!["a", ":b"]),
            (3, vec!["caller"]),
        ] {
            let path = ByteNamespacePath::from_segments(components);
            let mut row = snapshot.namespaces[0].clone();
            row.token = token;
            row.path = path.clone();
            snapshot.namespaces.push(row);
            if token != 3 {
                let mut command = entry(NativeCommandImplementation::Opaque)
                    .commands
                    .remove(0);
                command.namespace_token = token;
                command.token = token + 10;
                command.slot = NativeByteCommandSlot::new(path, "p".into());
                snapshot.commands.push(command);
            }
        }
        let registry = tcl_registry::CommandRegistry::build_default();
        let mut state = ModuleCommandBindings::initial_with_options(
            &registry,
            SourceAnalysisOptions {
                native_entry: Some(&snapshot),
                invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(version)),
                ..SourceAnalysisOptions::default()
            },
            None,
        );
        let first = SourceNamespaceKey::Native(snapshot.retained_namespace_context(1).unwrap());
        let second = SourceNamespaceKey::Native(snapshot.retained_namespace_context(2).unwrap());
        let caller = SourceNamespaceKey::Native(snapshot.retained_namespace_context(3).unwrap());
        assert_eq!(first.display(), second.display());
        assert_ne!(first, second);
        // Unknown fallback cannot spoil an actual local hit.
        std::sync::Arc::make_mut(&mut state.unknown_namespace_paths).insert(first.clone());
        assert_eq!(
            state.source_keys_checked("p", &first).unwrap(),
            vec![SourceCommandKey::slot(first.clone(), "p".into())]
        );
        if version.has_namespace_path() {
            assert!(state.source_keys_checked("missing", &first).is_err());
            for selected in [&first, &second] {
                std::sync::Arc::make_mut(&mut state.namespace_paths).insert(
                    caller.clone(),
                    std::collections::BTreeSet::from([vec![selected.clone()]]),
                );
                assert_eq!(
                    state.source_keys_checked("p", &caller).unwrap(),
                    vec![SourceCommandKey::slot(selected.clone(), "p".into())]
                );
            }
            // A current-table shadow stops before the retained path.
            let local = SourceCommandKey::slot(caller.clone(), "p".into());
            let original = state
                .bindings
                .get(&SourceCommandKey::slot(first.clone(), "p".into()))
                .unwrap()
                .clone();
            std::sync::Arc::make_mut(&mut state.bindings).insert(local.clone(), original);
            assert_eq!(
                state.source_keys_checked("p", &caller).unwrap(),
                vec![local]
            );
        }
    }
}

#[test]
fn handler_namespace_queries_keep_original_context_and_declared_operands_separate() {
    use super::super::ModuleCommandBindings;
    use tcl_core_types::ByteNamespacePath;
    use tcl_names::namespace::SourceNamespaceKey;
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    select_fixture_native_point(&mut snapshot, tcl_dialect::TclVersion::V8_6);
    for (token, path) in [(1, ["a:", "b"]), (2, ["a", ":b"])] {
        let mut row = snapshot.namespaces[0].clone();
        row.token = token;
        row.path = ByteNamespacePath::from_segments(path);
        snapshot.namespaces.push(row);
    }
    let registry = tcl_registry::CommandRegistry::build_default();
    let mut state = ModuleCommandBindings::initial_with_options(
        &registry,
        SourceAnalysisOptions {
            native_entry: Some(&snapshot),
            ..SourceAnalysisOptions::default()
        },
        None,
    );
    let root = SourceNamespaceKey::Native(snapshot.retained_namespace_context(0).unwrap());
    let left = SourceNamespaceKey::Native(snapshot.retained_namespace_context(1).unwrap());
    let right = SourceNamespaceKey::Native(snapshot.retained_namespace_context(2).unwrap());
    assert_eq!(left.display(), right.display());
    assert_ne!(left, right);
    assert_eq!(state.namespace_for_rooted_operand("::"), Some(root));
    // A declared written operand cannot impersonate either colliding report.
    assert_eq!(state.namespace_for_rooted_operand("::a:::b"), None);
    std::sync::Arc::make_mut(&mut state.source_variables).namespace_known = true;
    std::sync::Arc::make_mut(&mut state.source_variables).namespace = left.display().unwrap();
    std::sync::Arc::make_mut(&mut state.source_variables).namespace_identity = Some(left.clone());
    assert_eq!(state.variable_frame_namespace_key(), Some(left));
    std::sync::Arc::make_mut(&mut state.source_variables).namespace_identity = Some(right.clone());
    assert_eq!(state.variable_frame_namespace_key(), Some(right));
    std::sync::Arc::make_mut(&mut state.source_variables).namespace_identity = None;
    assert_eq!(state.variable_frame_namespace_key(), None);
}

#[test]
fn allocated_native_namespace_replacement_does_not_revive_old_context() {
    use super::super::ModuleCommandBindings;
    use tcl_core_types::ByteNamespacePath;
    use tcl_names::command::SourceCommandKey;
    use tcl_names::namespace::SourceNamespaceKey;
    use tcl_names::origin::SourceOriginId;
    use tcl_registry::{NamespaceTransitionTarget, TransitionSubject};
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    select_fixture_native_point(&mut snapshot, tcl_dialect::TclVersion::V8_6);
    let registry = tcl_registry::CommandRegistry::build_default();
    let mut state = ModuleCommandBindings::initial_with_options(
        &registry,
        SourceAnalysisOptions {
            native_entry: Some(&snapshot),
            ..SourceAnalysisOptions::default()
        },
        None,
    );
    state.current_source_origin = Some(std::sync::Arc::new(SourceOriginId::authored(
        &std::sync::Arc::from("namespace eval holder {}"),
    )));
    let root = SourceNamespaceKey::Native(snapshot.retained_namespace_context(0).unwrap());
    let target = NamespaceTransitionTarget::Named(TransitionSubject::Literal("holder".to_owned()));
    let old = state.ensure_namespace_key_at(&target, &root, 0).unwrap();
    std::sync::Arc::make_mut(&mut state.namespaces).remove(&old);
    let fresh = state.ensure_namespace_key_at(&target, &root, 0).unwrap();
    assert_ne!(old, fresh);
    assert_eq!(old.exact_native_path(), fresh.exact_native_path());
    assert_eq!(
        fresh.exact_native_path(),
        Some(&ByteNamespacePath::from_segments(["holder"]))
    );
    let child_target =
        NamespaceTransitionTarget::Named(TransitionSubject::Literal("child".to_owned()));
    let child = state
        .ensure_namespace_key_at(&child_target, &fresh, 1)
        .unwrap();
    assert!(state.namespace_target_key_at(&child_target, &old).is_none());
    assert!(
        state
            .ensure_namespace_key_at(&child_target, &old, 2)
            .is_none()
    );
    let command = SourceCommandKey::slot(child.clone(), "p".into());
    let original = state
        .bindings
        .get(&SourceCommandKey::slot(root.clone(), "set".into()))
        .unwrap()
        .clone();
    std::sync::Arc::make_mut(&mut state.bindings).insert(command.clone(), original);
    assert_eq!(
        state.source_keys_checked("child::p", &fresh).unwrap(),
        vec![command]
    );
    assert!(state.source_keys_checked("child::p", &old).is_err());
    assert_eq!(
        state.source_keys_checked("p", &child).unwrap(),
        vec![SourceCommandKey::slot(child, "p".into())]
    );
}

#[test]
fn retained_deleted_current_context_keeps_lazy_global_fallback() {
    use super::super::ModuleCommandBindings;
    use tcl_core_types::ByteNamespacePath;
    use tcl_names::command::SourceCommandKey;
    use tcl_names::namespace::SourceNamespaceKey;
    use tcl_runtime_api::native_compilation::NativeCommandLookupUnavailable;
    for version in tcl_dialect::TclVersion::ALL {
        let mut snapshot = entry(NativeCommandImplementation::Opaque);
        select_fixture_native_point(&mut snapshot, version);
        let mut retired = snapshot.namespaces[0].clone();
        retired.token = 1;
        retired.path = ByteNamespacePath::from_segments(["retired"]);
        retired.visible = false;
        snapshot.namespaces.push(retired);
        snapshot.current_namespace = 1;
        assert_eq!(
            snapshot
                .lookup_command_bytes(1, b"set")
                .unwrap()
                .unwrap()
                .token,
            4
        );
        assert_eq!(
            snapshot.lookup_command_bytes(1, b"child::p"),
            Err(NativeCommandLookupUnavailable::RetainedDescendant)
        );
        let registry = tcl_registry::CommandRegistry::build_default();
        let state = ModuleCommandBindings::initial_with_options(
            &registry,
            SourceAnalysisOptions {
                native_entry: Some(&snapshot),
                ..SourceAnalysisOptions::default()
            },
            None,
        );
        let retained = SourceNamespaceKey::Native(snapshot.retained_namespace_context(1).unwrap());
        let root = SourceNamespaceKey::Native(snapshot.retained_namespace_context(0).unwrap());
        assert!(!state.namespaces.contains(&retained));
        assert_eq!(
            state.source_keys_checked("set", &retained).unwrap(),
            vec![SourceCommandKey::slot(root, "set".into())]
        );
        assert_eq!(
            state.source_keys_checked("child::p", &retained),
            Err(NativeCommandLookupUnavailable::RetainedDescendant)
        );
    }
}

#[test]
fn native_colon_context_lookup_does_not_publish_a_global_source_alias() {
    use crate::command_binding::SourceCommandSlotPresence as Presence;
    use tcl_core_types::{ByteNamespacePath, NativeByteCommandSlot};
    use tcl_runtime_api::native_compilation::NativeCompilerHookPresence;
    for version in tcl_dialect::TclVersion::ALL {
        let mut snapshot = entry(NativeCommandImplementation::Registry {
            identity: "set".to_owned(),
            compiler_hook: false,
        });
        select_fixture_native_point(&mut snapshot, version);
        let path = ByteNamespacePath::from_segments([b":".as_slice()]);
        snapshot.current_namespace = 1;
        snapshot.frame = tcl_runtime_api::native_compilation::NativeCompilationFrame::Namespace;
        let mut namespace = snapshot.namespaces[0].clone();
        namespace.path = path.clone();
        namespace.token = 1;
        snapshot.namespaces.push(namespace);
        let mut command = snapshot.commands[0].clone();
        command.slot = NativeByteCommandSlot::new(path, "p".into());
        command.namespace_token = 1;
        command.token = 5;
        command.compiler_hook = NativeCompilerHookPresence::Absent;
        snapshot.commands.push(command);
        assert_eq!(
            analytical_namespace_context_key(&snapshot, &snapshot.namespaces[1]).as_deref(),
            Some(":::")
        );
        assert!(analytical_command_name(&snapshot, &snapshot.commands[1].slot).is_none());
        assert_eq!(
            snapshot
                .lookup_command_bytes(1, b"p")
                .unwrap()
                .unwrap()
                .token,
            5
        );
        assert!(
            snapshot
                .lookup_command_bytes(1, b":::::p")
                .unwrap()
                .is_none()
        );
        let analysis = SourceCommandBindings::analyse_in_namespace_with_options(
            "p x 1",
            ":::",
            tcl_lexer::LexerConfig::default(),
            &tcl_registry::CommandRegistry::build_default(),
            SourceAnalysisOptions {
                native_entry: Some(&snapshot),
                native_compilation: NativeCompilationContext {
                    mode: NativeCompilationMode::BytecodeObject,
                    frame: NativeCompilationFrame::ScriptCode,
                    loop_depth: 0,
                    catch_depth: Some(0),
                },
                ..SourceAnalysisOptions::default()
            },
        );
        let local = analysis.invocation_at_source("p", 0);
        assert_eq!(
            local.selected_slot_presence(),
            Presence::present(),
            "{version:?}"
        );
        assert_eq!(
            local.lookup_command_word(":::::p").selected_slot_presence(),
            Presence::absent(),
            "{version:?}"
        );
        assert!(
            !analysis.native_compilation_provider_required_at(0),
            "{version:?}"
        );
    }
}

// Native proof: naming.namespace.unknown-compile-dispatch
// docs/design/analysis/name-resolution-proofs/namespace-unknown-compile-dispatch.md
#[test]
fn native_namespace_unknown_lookup_fixture_separates_compile_and_dispatch() {
    let expected = "existing KNOWN 0\ncompiler OK 0\nfallback FALLBACK 1\nrootedExisting KNOWN 1\nrootedFallback FALLBACK 2\n";
    for output in [
        include_str!("../../../tests/data/native_namespace_unknown_lookup/8.5.19.tsv"),
        include_str!("../../../tests/data/native_namespace_unknown_lookup/8.6.18.tsv"),
        include_str!("../../../tests/data/native_namespace_unknown_lookup/9.0.4.tsv"),
        include_str!("../../../tests/data/native_namespace_unknown_lookup/9.1.0.tsv"),
    ] {
        assert_eq!(output, expected);
    }
    for output in [
        include_str!("../../../tests/data/native_namespace_unknown_lookup/8.4.20.tsv"),
        include_str!("../../../tests/data/native_namespace_unknown_lookup/jim.tsv"),
    ] {
        assert!(output.starts_with("unsupported 1"));
    }
}
fn mapped_ensemble_entry(worker_bytes: Option<&str>) -> NativeCompilationEntry {
    use tcl_runtime_api::native_compilation::{
        NativeCommandCompiler, NativeCompilerHookPresence, NativeEnsembleCompiler,
    };
    let mut snapshot = entry(NativeCommandImplementation::Opaque);
    let public = &mut snapshot.commands[0];
    public.slot = tcl_core_types::NativeByteCommandSlot::new(
        tcl_core_types::ByteNamespacePath::root(),
        "info".into(),
    );
    public.compiler_hook = NativeCompilerHookPresence::Present;
    public.compiler = Some(NativeCommandCompiler {
        registry_identity: "info".to_owned(),
        ensemble: Some(NativeEnsembleCompiler {
            namespace_token: 0,
            map: vec![("exists".into(), vec![worker_bytes.map(Into::into)])],
            subcommands: None,
            prefixes: true,
            parameters: Vec::new(),
            unknown_handler: None,
        }),
    });
    let mut worker = public.clone();
    worker.slot = tcl_core_types::NativeByteCommandSlot::new(
        tcl_core_types::ByteNamespacePath::root(),
        "helper".into(),
    );
    worker.token = 5;
    worker.compiler_hook = NativeCompilerHookPresence::Absent;
    worker.compiler = None;
    snapshot.commands.push(worker);
    snapshot
}

fn analyse_mapped_ensemble_source(
    snapshot: &NativeCompilationEntry,
    version: tcl_dialect::TclVersion,
    source: &str,
) -> SourceCommandBindings {
    let mut snapshot = snapshot.clone();
    select_fixture_native_point(&mut snapshot, version);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::default(),
        &tcl_registry::CommandRegistry::build_default(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(version)),
            native_entry: Some(&snapshot),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ScriptCode,
                loop_depth: 0,
                catch_depth: Some(0),
            },
            ..SourceAnalysisOptions::default()
        },
    )
}

#[test]
fn original_captured_named_admission_preserves_source_and_unknown_axes() {
    let source = "info exists missing";
    let snapshot = mapped_ensemble_entry(Some("::helper"));
    for version in [
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_0,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let analysis = analyse_mapped_ensemble_source(&snapshot, version, source);
        let segments = tcl_source::segment::segment_commands(source);
        let mut tokens = crate::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            tcl_lexer::LexerConfig::default(),
            &segments[0],
        );
        analysis.stamp_original_tokens(&mut tokens);
        let binding = tokens.source_binding.as_ref().unwrap();
        // A mutable captured name is not a static registry selection.
        assert_eq!(
            binding.native_compilation_admission_selection(),
            tcl_registry::native_compilation::NativeCompilationSelection::Unknown
        );
        let original = binding.original_named_compiler_admission(&tokens).unwrap();
        assert_eq!(original.captured_name(), "::helper");
        assert!(original.lookup.is_none());
        assert!(binding.admitted_inline_invocation().is_none());

        let mut rewritten = tokens.clone();
        rewritten.argv_texts[1] = "commands".to_owned();
        assert!(
            binding
                .original_named_compiler_admission(&rewritten)
                .is_none()
        );
        let mut unknown = binding.clone();
        unknown.native_compilation_admission =
            Some(tcl_registry::native_compilation::NativeCompilationSelection::Unknown);
        assert!(unknown.original_named_compiler_admission(&tokens).is_none());
        let mut missing_context = binding.clone();
        missing_context.compiler_policy = None;
        assert!(
            missing_context
                .original_named_compiler_admission(&tokens)
                .is_none()
        );
        let mut missing_source = binding.clone();
        missing_source.original_compiler_words = None;
        assert!(
            missing_source
                .original_named_compiler_admission(&tokens)
                .is_none()
        );
    }
    let analysis = analyse_mapped_ensemble_source(&snapshot, tcl_dialect::TclVersion::V8_5, source);
    assert_eq!(
        analysis
            .invocation_at_source("info", 0)
            .native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Generic
    );
}
