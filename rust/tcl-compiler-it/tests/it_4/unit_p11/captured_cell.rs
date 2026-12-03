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

//! Moved from `tcl-compiler/src/captured_cell.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::captured_cell::*;
use tcl_compiler::var_resolve::ResolveContext;
use tcl_compiler::var_resolve::RootContentsKind;
use tcl_compiler::var_resolve::VariableFrameKind;
use tcl_compiler::var_resolve::resolve_literal_access;
use tcl_names::place::CellOwner;
use tcl_registry::TraceOperation;

fn context() -> (
    ResolveContext,
    std::sync::Arc<tcl_registry::CommandRegistry>,
) {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6")
        .commands()
        .clone();
    let mut context = frame_context(
        VariableFrameKind::Global,
        tcl_compiler::var_resolve::BindingIdentity::Bound,
        Some(tcl_native_model::InvocationDialect::of_profile(
            tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
        )),
    );
    context.define_literal("a(k)", "10", registry.facts());
    (context, registry)
}

#[test]
fn element_contents_reset_keeps_the_captured_cell_but_root_retirement_is_permanent() {
    crate::install_surfaces();
    let (mut context, registry) = context();
    let element = resolve_literal_access(
        "a(k)",
        &context,
        false,
        registry.facts(),
        TraceOperation::Read,
    );
    let id = context.captured_cells.capture(&element).unwrap();
    tcl_compiler::variable_bindings::destroy_literal_binding(
        &mut context,
        "a(k)",
        1,
        registry.facts(),
    );
    assert_eq!(
        context.captured_cells.state(id),
        CapturedCellState::ContentsReset
    );
    context.define_literal("a(k)", "100", registry.facts());
    assert!(context.captured_cell_receiver(id).is_some());
    tcl_compiler::variable_bindings::destroy_literal_binding(
        &mut context,
        "a",
        2,
        registry.facts(),
    );
    assert_eq!(
        context.captured_cells.state(id),
        CapturedCellState::Retired(CapturedCellRetirement::Array)
    );
    context.define_literal("a(k)", "200", registry.facts());
    assert!(context.captured_cell_receiver(id).is_none());
}

#[test]
fn distinct_captures_of_one_allocation_family_never_join_as_one_receipt() {
    crate::install_surfaces();
    let (context, registry) = context();
    let element = resolve_literal_access(
        "a(k)",
        &context,
        false,
        registry.facts(),
        TraceOperation::Read,
    );
    let mut first = context.captured_cells.clone();
    let mut second = first.clone();
    let first_id = first.capture(&element).unwrap();
    let second_id = second.capture(&element).unwrap();
    assert_ne!(first_id, second_id);
    first.join(&second);
    assert_eq!(first.state(first_id), CapturedCellState::Unknown);
    assert_eq!(first.state(second_id), CapturedCellState::Unknown);
    first.destroy(&element, Some(RootContentsKind::Array));
    assert_eq!(first.state(first_id), CapturedCellState::Unknown);
}

#[test]
fn selected_frame_restoration_keeps_child_lifetime_receipts() {
    crate::install_surfaces();
    let (mut parent, registry) = context();
    let element = resolve_literal_access(
        "a(k)",
        &parent,
        false,
        registry.facts(),
        TraceOperation::Read,
    );
    let id = parent.captured_cells.capture(&element).unwrap();
    let mut child =
        parent.enter_called_frame(&tcl_names::variable::VariableExecutionFrame::Procedure {
            namespace: "::".to_owned(),
            identity: "callback".to_owned(),
        });
    tcl_compiler::variable_bindings::destroy_literal_binding(
        &mut child,
        "::a",
        9,
        registry.facts(),
    );
    let restored = tcl_compiler::var_resolve::restore_execution_frame(&parent, &child);
    assert_eq!(
        restored.captured_cells.state(id),
        CapturedCellState::Retired(CapturedCellRetirement::Array)
    );
}

#[test]
fn namespace_receipts_and_unknown_lifetimes_are_not_repaired_by_names() {
    crate::install_surfaces();
    let (mut context, registry) = context();
    context.define_literal("::N::x", "10", registry.facts());
    let scalar = resolve_literal_access(
        "::N::x",
        &context,
        false,
        registry.facts(),
        TraceOperation::Read,
    );
    let id = context.captured_cells.capture(&scalar).unwrap();
    context.captured_cells.delete_namespace("::N");
    context.define_literal("::N::x", "100", registry.facts());
    assert_eq!(
        context.captured_cells.state(id),
        CapturedCellState::Retired(CapturedCellRetirement::Namespace)
    );
    context.captured_cells.release(id);
    let current = resolve_literal_access(
        "a(k)",
        &context,
        false,
        registry.facts(),
        TraceOperation::Read,
    );
    let uncertain = context.captured_cells.capture(&current).unwrap();
    context.widen();
    context.captured_cells.delete_namespace("::");
    assert_eq!(
        context.captured_cells.state(uncertain),
        CapturedCellState::Unknown
    );
}
#[test]
fn namespace_retirement_preserves_colliding_paths_and_recreated_owners() {
    use tcl_names::namespace::SourceNamespaceKey;
    use tcl_runtime_api::native_compilation::{NativeInterpreterIdentity, NativeNamespaceContext};
    crate::install_surfaces();
    let (context, registry) = context();
    let interpreter = NativeInterpreterIdentity {
        owner: NativeInterpreterIdentity::fresh_owner(),
        interpreter: 0,
    };
    let namespace = |token, path| {
        SourceNamespaceKey::Native(NativeNamespaceContext {
            interpreter,
            token,
            path,
        })
    };
    let original = namespace(
        1,
        tcl_core_types::ByteNamespacePath::from_segments(["a:", "b"]),
    );
    let colliding = namespace(
        2,
        tcl_core_types::ByteNamespacePath::from_segments(["a", ":b"]),
    );
    let recreated = namespace(3, original.exact_native_path().unwrap().clone());
    assert_eq!(original.display(), colliding.display());
    let mut arena = CapturedCellArena::default();
    let mut receipts = Vec::new();
    for owner in [&original, &colliding, &recreated] {
        let mut receiver = resolve_literal_access(
            "a(k)",
            &context,
            false,
            registry.facts(),
            TraceOperation::Read,
        );
        receiver.cell.as_mut().unwrap().owner =
            CellOwner::NamespaceIdentity(Box::new(owner.clone()));
        receipts.push(arena.capture(&receiver).unwrap());
    }
    arena.delete_namespace(&original.display().unwrap());
    assert!(
        receipts
            .iter()
            .all(|id| arena.state(*id) == CapturedCellState::Live)
    );
    arena.delete_namespace_identity(&original);
    assert_eq!(
        arena.state(receipts[0]),
        CapturedCellState::Retired(CapturedCellRetirement::Namespace)
    );
    assert_eq!(arena.state(receipts[1]), CapturedCellState::Live);
    assert_eq!(arena.state(receipts[2]), CapturedCellState::Live);
}

#[test]
fn deferred_namespace_retirement_uses_only_original_incarnations() {
    use tcl_names::namespace::SourceNamespaceKey;
    use tcl_names::variable::VariableNamespaceSet;
    use tcl_runtime_api::native_compilation::{NativeInterpreterIdentity, NativeNamespaceContext};
    crate::install_surfaces();

    let (context, registry) = context();
    let interpreter = NativeInterpreterIdentity {
        owner: NativeInterpreterIdentity::fresh_owner(),
        interpreter: 0,
    };
    let namespace = |token, segments: &[&str]| {
        SourceNamespaceKey::Native(NativeNamespaceContext {
            interpreter,
            token,
            path: tcl_core_types::ByteNamespacePath::from_segments(segments.iter().copied()),
        })
    };
    let original = namespace(1, &["N"]);
    let old_child = namespace(2, &["N", "child"]);
    let replacement = namespace(3, &["N"]);
    let replacement_child = namespace(4, &["N", "child"]);
    let later_child = namespace(5, &["N", "later"]);
    let mut arena = CapturedCellArena::default();
    let receipts: Vec<_> = [
        &original,
        &old_child,
        &replacement,
        &replacement_child,
        &later_child,
    ]
    .into_iter()
    .map(|owner| {
        let mut receiver = resolve_literal_access(
            "a(k)",
            &context,
            false,
            registry.facts(),
            TraceOperation::Read,
        );
        receiver.cell.as_mut().unwrap().owner =
            CellOwner::NamespaceIdentity(Box::new(owner.clone()));
        arena.capture(&receiver).unwrap()
    })
    .collect();
    let retiring = VariableNamespaceSet::from([original, old_child]);
    assert!(
        receipts
            .iter()
            .all(|id| arena.state(*id) == CapturedCellState::Live)
    );
    arena.delete_namespace_incarnations(&retiring);
    for id in &receipts[..2] {
        assert_eq!(
            arena.state(*id),
            CapturedCellState::Retired(CapturedCellRetirement::Namespace)
        );
    }
    for id in &receipts[2..] {
        assert_eq!(arena.state(*id), CapturedCellState::Live);
    }
}

#[test]
fn repeated_active_frame_families_do_not_attest_one_physical_receiver() {
    crate::install_surfaces();
    let (_, registry) = context();
    let mut first = ResolveContext::for_function("::recursive");
    first.binding_identity = tcl_compiler::var_resolve::BindingIdentity::Bound;
    first.define_literal("x", "1", registry.facts());
    let receiver =
        resolve_literal_access("x", &first, false, registry.facts(), TraceOperation::Read);
    assert!(first.capture_protected_cell(&receiver).is_some());
    let mut repeated =
        first.enter_called_frame(&tcl_names::variable::VariableExecutionFrame::Procedure {
            namespace: "::".to_owned(),
            identity: "::recursive".to_owned(),
        });
    repeated.define_literal("x", "2", registry.facts());
    let receiver = resolve_literal_access(
        "x",
        &repeated,
        false,
        registry.facts(),
        TraceOperation::Read,
    );
    assert!(repeated.capture_protected_cell(&receiver).is_none());
}

/// A frame's policies over the default context: the public fields the
/// crate's private `ResolveContext::for_frame` sets.
fn frame_context(
    frame_kind: tcl_compiler::var_resolve::VariableFrameKind,
    binding_identity: tcl_compiler::var_resolve::BindingIdentity,
    invocation_dialect: Option<tcl_native_model::InvocationDialect>,
) -> ResolveContext {
    let mut context = ResolveContext::default();
    context.frame_kind = frame_kind;
    context.binding_identity = binding_identity;
    context.invocation_dialect = invocation_dialect;
    context
}
