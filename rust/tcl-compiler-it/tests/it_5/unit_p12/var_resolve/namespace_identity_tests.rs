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

//! Moved from `tcl-compiler/src/var_resolve/namespace_identity.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::var_resolve::ResolveContext;
use tcl_compiler::var_resolve::*;
use tcl_core_types::ByteNamespacePath;
use tcl_dialect::TclVersion;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::place;
use tcl_names::place::PlaceKind;
use tcl_names::variable::VariableCellKey;
use tcl_names::variable::VariableExecutionFrame;
use tcl_registry::CommandRegistry;
use tcl_registry::FrameLevel;
use tcl_runtime_api::native_compilation::NativeInterpreterIdentity;
use tcl_runtime_api::native_compilation::NativeNamespaceContext;
use tcl_runtime_api::native_compilation::NativeVariableObserverPresence;
use tcl_syntax::naming::NativeNameProtocol;

fn key(token: u64, segments: &[&str]) -> SourceNamespaceKey {
    SourceNamespaceKey::Native(NativeNamespaceContext {
        interpreter: NativeInterpreterIdentity {
            owner: 31,
            interpreter: 7,
        },
        token,
        path: ByteNamespacePath::from_segments(segments.iter().copied()),
    })
}

fn world(version: TclVersion, current: SourceNamespaceKey) -> ResolveContext {
    let mut state = ResolveContext::for_namespace(current.display().unwrap());
    state.namespace_cells.closed = true;
    state.namespace_inventory = tcl_compiler::var_resolve::NamespaceInventoryClosure::Closed;
    state.invocation_dialect = Some(tcl_native_model::InvocationDialect::for_version(version));
    state.retain_namespace_world(
        current,
        [key(1, &[]), key(10, &["a:", "b"]), key(20, &["a", ":b"])],
        Some(NativeNameProtocol::C(version)),
    );
    state
}

#[test]
fn native_namespace_variables_keep_equal_displays_distinct() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let mut left = world(version, key(10, &["a:", "b"]));
        let mut right = world(version, key(20, &["a", ":b"]));
        assert_eq!(left.namespace, right.namespace);
        let l = resolve_literal_place("x", &left, false, registry.facts());
        let r = resolve_literal_place("x", &right, false, registry.facts());
        assert_ne!(cell_key(&l), cell_key(&r));
        assert!(!place::overlap(&l, &r));
        left.define_literal("x", "LEFT", registry.facts());
        right.define_literal("x", "RIGHT", registry.facts());
        assert_eq!(
            left.constant_values.get(&cell_key(&l)).map(String::as_str),
            Some("LEFT")
        );
        assert_eq!(
            right.constant_values.get(&cell_key(&r)).map(String::as_str),
            Some("RIGHT")
        );
        assert!(
            left.constant_values
                .get(&cell_key(&l).compatibility_name())
                .is_none()
        );
        assert_eq!(
            cell_key(&resolve_literal_place(
                "::g",
                &left,
                false,
                registry.facts()
            )),
            cell_key(&resolve_literal_place(
                "::g",
                &right,
                false,
                registry.facts()
            ))
        );
    }
}

#[test]
fn native_qualified_variable_fallback_keeps_release_and_candidate_order() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for version in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let here = key(71, &["here"]);
        let global_n = key(72, &["N"]);
        let mut state = world(version, here);
        state.namespace_identities.insert(global_n.clone());
        state
            .namespace_addressable_identities
            .insert(global_n.clone());
        let expected = VariableCellKey::Namespace {
            identity: global_n,
            simple: "x".into(),
        };
        state.namespace_cells.present.insert(expected.clone());
        let target = resolve_literal_place("N::x", &state, false, registry.facts());
        if version < TclVersion::V9_0 {
            assert_eq!(cell_key(&target), expected);
        } else {
            assert_eq!(target.kind, PlaceKind::Unknown);
        }
        state.namespace_inventory = tcl_compiler::var_resolve::NamespaceInventoryClosure::Open;
        if version < TclVersion::V9_0 {
            assert_eq!(
                resolve_literal_place("N::x", &state, false, registry.facts()).kind,
                PlaceKind::Unknown
            );
        }
    }
}

#[test]
fn native_namespace_links_selected_frames_and_traces_use_original_cells() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut left = world(TclVersion::V8_6, key(10, &["a:", "b"]));
    let right = world(TclVersion::V8_6, key(20, &["a", ":b"]));
    let l = resolve_literal_place("a(k)", &left, false, registry.facts());
    let r = resolve_literal_place("a(k)", &right, false, registry.facts());
    assert!(!place::overlap(&l, &r));
    left.trace_registrations.insert(
        trace_key(&l),
        vec![(
            vec![tcl_registry::TraceOperation::Write],
            "WATCH_LEFT".into(),
        )],
    );
    assert!(project_access(l.clone(), &left, tcl_registry::TraceOperation::Write).observed);
    assert!(!project_access(r, &left, tcl_registry::TraceOperation::Write).observed);
    let mut child = left.in_frame(
        &VariableExecutionFrame::Procedure {
            namespace: right.namespace.clone(),
            identity: "call:1".into(),
        }
        .with_namespace_identity(right.namespace_identity.clone().unwrap()),
    );
    child.caller = Some(std::sync::Arc::from(left.clone()));
    child.alias_bindings.insert("alias", l.clone());
    assert_eq!(
        cell_key(&resolve_literal_place(
            "alias",
            &child,
            false,
            registry.facts()
        )),
        cell_key(&l)
    );
    let caller = child
        .selected_frame_context(FrameLevel::Relative(1))
        .unwrap();
    assert_eq!(caller.namespace_identity, left.namespace_identity);
    assert_eq!(
        cell_key(&resolve_literal_place(
            "a(k)",
            &caller,
            false,
            registry.facts()
        )),
        cell_key(&l)
    );
}

#[test]
fn retained_deleted_current_does_not_replace_written_namespace_lookup() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let old = key(80, &["N"]);
    let new = key(81, &["N"]);
    let mut state = world(TclVersion::V8_6, old.clone());
    state.namespace_addressable_identities.remove(&old);
    state.namespace_addressable_identities.insert(new.clone());
    state.namespace_identities.insert(new.clone());
    let bare = resolve_literal_place("x", &state, false, registry.facts());
    let written = resolve_literal_place("::N::x", &state, false, registry.facts());
    assert_eq!(
        cell_key(&bare),
        VariableCellKey::Namespace {
            identity: old,
            simple: "x".into()
        }
    );
    assert_eq!(
        cell_key(&written),
        VariableCellKey::Namespace {
            identity: new,
            simple: "x".into()
        }
    );
}

#[test]
fn authored_static_publication_observes_only_actual_link_target_namespace() {
    use tcl_runtime_api::authored_tmm::{
        AuthoredTmmStaticCompilationContext, AuthoredTmmStaticPolicy, TmmStaticExecutionContext,
    };
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let selected = key(30, &["static"]);
    let mut state = world(TclVersion::V8_6, selected.clone());
    state.authored_tmm_static = Some(AuthoredTmmStaticCompilationContext {
        policy: AuthoredTmmStaticPolicy::RuleInitPublication,
        context: Some(TmmStaticExecutionContext::InitialisationBroadcast),
        namespace: selected.native_context().unwrap().clone(),
        recipients: vec![],
        outward_observers: NativeVariableObserverPresence::Present,
    });
    let target = resolve_literal_place("a(k)", &state, false, registry.facts());
    let global = resolve_literal_place("::global", &state, false, registry.facts());
    state.alias_bindings.insert("linked", target.clone());
    let linked = resolve_literal_place("linked", &state, false, registry.facts());
    assert!(project_access(linked, &state, tcl_registry::TraceOperation::Write).observed);
    assert!(project_access(target.clone(), &state, tcl_registry::TraceOperation::Unset).observed);
    assert!(!project_access(target.clone(), &state, tcl_registry::TraceOperation::Read).observed);
    assert!(!project_access(global, &state, tcl_registry::TraceOperation::Write).observed);
    state.authored_tmm_static.as_mut().unwrap().context =
        Some(TmmStaticExecutionContext::ExecutingWorker);
    assert!(!project_access(target, &state, tcl_registry::TraceOperation::Write).observed);
}

#[test]
fn jim_namespace_variable_uses_retained_flat_object_bytes() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let current = key(41, &["a:", "b"]);
    let root = key(1, &[]);
    let mut state = world(TclVersion::V8_6, current.clone());
    state.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        tcl_registry::model::ingress::static_context_for("jim")
            .commands()
            .profile()
            .unwrap(),
    ));
    state.namespace_name_protocol = Some(NativeNameProtocol::Jim084);
    state.namespace_objects.insert(root.clone(), "".into());
    state.namespace_objects.insert(current, "a:::b".into());
    state.ns_vars.insert("x".into());
    let target = resolve_literal_place("x", &state, false, registry.facts());
    assert_eq!(
        cell_key(&target),
        VariableCellKey::Namespace {
            identity: root,
            simple: "a:::b::x".into()
        }
    );
}
