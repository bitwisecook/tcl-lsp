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

//! Moved from `tcl-compiler/src/raw_binding.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::raw_binding::*;
use tcl_compiler::var_resolve::ResolveContext;
use tcl_compiler::var_resolve::restore_execution_frame;
use tcl_names::command::AllocationIncarnation;
use tcl_names::command::CommandAllocationSite;
use tcl_names::place;
use tcl_names::place::CellIdentity;
use tcl_names::place::CellOwner;
use tcl_names::variable::CallableStorageIdentity;
use tcl_names::variable::RawBindingSlotId;
use tcl_names::variable::VariableExecutionFrame;

#[test]
fn retained_wrappers_keep_namespace_incarnation_and_component_boundaries() {
    use tcl_core_types::ByteNamespacePath;
    use tcl_names::namespace::SourceNamespaceKey;
    use tcl_runtime_api::native_compilation::{NativeInterpreterIdentity, NativeNamespaceContext};
    crate::install_surfaces();

    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let context = root(registry);
    let mut arena = RawBindingArena::default();
    let paths = [
        ByteNamespacePath::from_segments([b"A".as_slice(), b":q".as_slice()]),
        ByteNamespacePath::from_segments([b"A:".as_slice(), b"q".as_slice()]),
    ];
    let mut keys = Vec::new();
    for (token, path) in paths.into_iter().enumerate() {
        let namespace = SourceNamespaceKey::Native(NativeNamespaceContext {
            interpreter: NativeInterpreterIdentity {
                owner: 10,
                interpreter: 0,
            },
            token: token as u64 + 1,
            path,
        });
        let mut original = place::scalar("x", namespace.display().unwrap(), false);
        original.cell = Some(CellIdentity {
            owner: CellOwner::NamespaceIdentity(Box::new(namespace)),
            name: "x".into(),
            generation: tcl_names::place::CellGeneration::Incoming,
            interpreter: None,
            storage_domain: None,
            execution: None,
        });
        let identity = RawBindingSlotId::Variable(Box::new(original.cell.clone().unwrap()));
        let key = arena.insert(RawBindingSlot {
            identity,
            contents: RawBindingContents::Direct(Box::new(original.clone())),
        });
        assert_eq!(arena.resolve(&key, &context, registry.facts()), original);
        assert!(!arena.slots.contains_key(&key.compatibility_name()));
        keys.push(key);
    }
    assert_ne!(keys[0], keys[1]);
    assert_eq!(arena.slots.len(), 2);
    let left = arena.resolve(&keys[0], &context, registry.facts());
    let right = arena.resolve(&keys[1], &context, registry.facts());
    assert_eq!(left.ns, right.ns);
    assert_ne!(left.cell, right.cell);
}

fn allocation() -> CallableStorageIdentity {
    CallableStorageIdentity {
        site: CommandAllocationSite {
            source: std::sync::Arc::new(tcl_names::origin::SourceOriginId::authored(
                &"statics".into(),
            )),
            offset: 10,
        },
        incarnation: AllocationIncarnation::First,
        implementation_generation: 1,
    }
}

fn root(registry: &tcl_registry::CommandRegistry) -> ResolveContext {
    let mut context = ResolveContext::for_function("::top");
    context.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        registry.profile().unwrap(),
    ));
    context
}

fn entered(context: &ResolveContext, identity: &str) -> ResolveContext {
    context.enter_called_frame(&VariableExecutionFrame::Procedure {
        namespace: "::".into(),
        identity: identity.into(),
    })
}

fn capture(
    context: &mut ResolveContext,
    declarations: &str,
    registry: &tcl_registry::CommandRegistry,
) -> CapturedStaticBindings {
    let declarations =
        tcl_registry::native_procedure::parse_static_variables(declarations).unwrap();
    match context.capture_callable_statics(&allocation(), &declarations, registry.facts()) {
        StaticCaptureResult::Prepared {
            bindings,
            may_error: false,
        } => bindings,
        result => panic!("unproved preparation: {result:?}"),
    }
}

#[test]
fn direct_capture_survives_unset_and_named_recreation() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let mut context = root(registry);
    context.define_literal("x", "OLD", registry.facts());
    let statics = capture(&mut context, "&x", registry);
    assert!(context.detach_retained_binding("x", 20, registry.facts()));
    context.define_literal("x", "NEW", registry.facts());
    let mut call = entered(&context, "p");
    call.install_callable_statics(&statics, registry.facts());
    assert_eq!(call.literal_value("x", registry.facts()), Some("OLD"));
    assert_eq!(context.literal_value("x", registry.facts()), Some("NEW"));
}

#[test]
fn copied_static_retains_representation_until_shared_coercion() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let mut context = root(registry);
    context.define_literal_with_representation(
        "x",
        "3",
        tcl_syntax::value::ValueRepresentation::List,
        registry.facts(),
    );
    let statics = capture(&mut context, "x", registry);
    let mut call = entered(&context, "p");
    call.install_callable_statics(&statics, registry.facts());
    let retained =
        tcl_compiler::var_resolve::resolve_literal_place("x", &call, false, registry.facts());
    assert_eq!(
        call.contents_representation_at(&retained),
        tcl_syntax::value::ValueRepresentation::List
    );
    call.invalidate_shared_representations();
    let restored = restore_execution_frame(&context, &call);
    let mut later = entered(&restored, "p-later");
    later.install_callable_statics(&statics, registry.facts());
    let retained =
        tcl_compiler::var_resolve::resolve_literal_place("x", &later, false, registry.facts());
    assert_eq!(
        later.literal_contents_at(&retained, registry.facts()),
        Some("3")
    );
    assert_eq!(
        later.contents_representation_at(&retained),
        tcl_syntax::value::ValueRepresentation::Unknown
    );
}

#[test]
fn formal_assignment_updates_private_static_before_later_calls() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let mut context = root(registry);
    let statics = capture(&mut context, "{x STATIC}", registry);
    let mut first = entered(&context, "p-first");
    first.install_callable_statics(&statics, registry.facts());
    first.define_literal("x", "PARAM", registry.facts());
    let restored = restore_execution_frame(&context, &first);
    let mut second = entered(&restored, "p-second");
    second.install_callable_statics(&statics, registry.facts());
    assert_eq!(second.literal_value("x", registry.facts()), Some("PARAM"));
}

#[test]
fn captured_link_observes_retargeting_of_the_raw_wrapper() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let mut context = root(registry);
    context.define_literal("a", "OLD", registry.facts());
    context.define_literal("b", "NEW", registry.facts());
    let original =
        tcl_compiler::var_resolve::resolve_literal_place("a", &context, false, registry.facts());
    context.name_alias_bindings.insert("x", original);
    let statics = capture(&mut context, "&x", registry);
    let replacement =
        tcl_compiler::var_resolve::resolve_literal_place("b", &context, false, registry.facts());
    context.retarget_raw_binding("x", &replacement, registry.facts());
    let mut call = entered(&context, "p");
    call.install_callable_statics(&statics, registry.facts());
    assert_eq!(call.literal_value("x", registry.facts()), Some("NEW"));
}

#[test]
fn escaped_name_link_uses_current_logical_level_not_retired_activation() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let context = root(registry);
    let mut maker = entered(&context, "maker");
    maker.define_literal("a", "KEEP", registry.facts());
    let target =
        tcl_compiler::var_resolve::resolve_literal_place("a", &maker, false, registry.facts());
    maker.name_alias_bindings.insert("x", target);
    let statics = capture(&mut maker, "&x", registry);
    let restored = restore_execution_frame(&context, &maker);
    let mut other = entered(&restored, "other");
    other.define_literal("a", "OTHER", registry.facts());
    let mut call = entered(&other, "p");
    call.install_callable_statics(&statics, registry.facts());
    assert_eq!(call.literal_value("x", registry.facts()), Some("OTHER"));
    let mut lexical = restored.in_frame(&VariableExecutionFrame::Procedure {
        namespace: "::".into(),
        identity: "unproved-entry".into(),
    });
    lexical.install_callable_statics(&statics, registry.facts());
    assert_eq!(lexical.literal_value("x", registry.facts()), None);
}
