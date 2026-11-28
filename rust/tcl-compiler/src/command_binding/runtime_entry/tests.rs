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
