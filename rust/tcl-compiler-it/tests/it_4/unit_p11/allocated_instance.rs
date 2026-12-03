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

//! Moved from `tcl-compiler/src/allocated_instance.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::BTreeMap;
use std::sync::Arc;
use tcl_compiler::allocated_instance::*;
use tcl_compiler::var_resolve::ResolveContext;
use tcl_compiler::var_resolve::VariableProofRelocation;
use tcl_compiler::var_resolve::canonical_binding_value_key;
use tcl_compiler::var_resolve::resolve_literal_place;
use tcl_compiler::var_resolve::restore_execution_frame;
use tcl_names::command::AllocationIncarnation;
use tcl_names::command::CommandAllocationSite;
use tcl_names::origin::SourceOriginId;
use tcl_names::place::CellOwner;
use tcl_names::variable::SourceObjectAllocation;
use tcl_names::variable::VariableExecutionFrame;

fn fixture() -> (ResolveContext, SourceObjectAllocation) {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut state = ResolveContext::for_function("::p");
    state.invocation_dialect = Some(tcl_native_model::InvocationDialect::of_profile(
        registry.profile().unwrap(),
    ));
    state.interpreter = Some("actual-interpreter".to_owned());
    let allocation = SourceObjectAllocation {
        site: CommandAllocationSite {
            source: Arc::new(SourceOriginId::authored(&Arc::from("actual source"))),
            offset: 10,
        },
        frame: VariableExecutionFrame::Procedure {
            namespace: "::".to_owned(),
            identity: "manufacturer".to_owned(),
        },
        incarnation: AllocationIncarnation::First,
    };
    (state, allocation)
}

#[test]
fn instance_links_preserve_partial_prefix_and_exact_allocation_identity() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    for incarnation in [AllocationIncarnation::First, AllocationIncarnation::Second] {
        let (mut state, mut allocation) = fixture();
        allocation.incarnation = incarnation;
        assert_eq!(
            state.link_allocated_instance_variables(
                &allocation,
                &[Some("value".to_owned()), Some("bad(k)".to_owned())],
                registry.facts()
            ),
            AllocatedInstanceLinkOutcome::Error
        );
        let target = resolve_literal_place("value", &state, false, registry.facts());
        assert!(matches!(target.cell.as_ref().map(|cell| &cell.owner),
            Some(CellOwner::AllocatedInstance(owner)) if **owner == allocation));
        assert_eq!(
            target.cell.as_ref().unwrap().interpreter.as_deref(),
            Some("actual-interpreter")
        );
        state.define_literal("value", "OLD", registry.facts());
        assert_eq!(
            state.link_allocated_instance_variables(
                &allocation,
                &[Some("value".to_owned()), Some(String::new())],
                registry.facts()
            ),
            AllocatedInstanceLinkOutcome::Linked
        );
        assert_eq!(
            state.literal_contents_at(&target, registry.facts()),
            Some("OLD")
        );
        assert!(state.alias_bindings.contains_key(""));
        let mut other = allocation.clone();
        other.incarnation = if incarnation == AllocationIncarnation::First {
            AllocationIncarnation::Second
        } else {
            AllocationIncarnation::First
        };
        state.retire_allocated_instance_variables(&other);
        assert_eq!(
            state.literal_contents_at(&target, registry.facts()),
            Some("OLD")
        );
        state.retire_allocated_instance_variables(&allocation);
        assert!(
            state
                .literal_contents_at(&target, registry.facts())
                .is_none()
        );
        assert_eq!(
            resolve_literal_place("value", &state, false, registry.facts()).kind,
            tcl_names::place::PlaceKind::Unknown
        );
    }
    let (mut state, mut repeated) = fixture();
    repeated.incarnation = AllocationIncarnation::RepeatedFresh;
    assert_eq!(
        state.link_allocated_instance_variables(
            &repeated,
            &[Some("v".to_owned())],
            registry.facts()
        ),
        AllocatedInstanceLinkOutcome::Unknown
    );
    assert!(state.alias_bindings.is_empty());
}

#[test]
fn direct_values_and_traces_reject_links_but_existing_aliases_can_rebind() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let (mut state, allocation) = fixture();
    state.bind_unknown_incoming("formal", registry.facts());
    assert_eq!(
        state.link_allocated_instance_variables(
            &allocation,
            &[Some("formal".to_owned())],
            registry.facts()
        ),
        AllocatedInstanceLinkOutcome::Error
    );
    let slot = resolve_literal_place("traced", &state, false, registry.facts());
    state.trace_registrations.insert(
        tcl_compiler::var_resolve::trace_key(&slot),
        vec![(vec![tcl_registry::TraceOperation::Write], "watch".into())],
    );
    assert_eq!(
        state.link_allocated_instance_variables(
            &allocation,
            &[Some("traced".to_owned())],
            registry.facts()
        ),
        AllocatedInstanceLinkOutcome::Error
    );
    let global = resolve_literal_place("::foreign", &state, false, registry.facts());
    state
        .alias_bindings
        .insert("view".to_owned(), global.clone());
    assert_eq!(
        state.link_allocated_instance_variables(
            &allocation,
            &[Some("view".to_owned())],
            registry.facts()
        ),
        AllocatedInstanceLinkOutcome::Linked
    );
    assert_ne!(
        resolve_literal_place("view", &state, false, registry.facts()).cell,
        global.cell
    );
}

#[test]
fn instance_storage_survives_method_frames_and_typed_relocation() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let (parent, allocation) = fixture();
    let mut method = parent.enter_called_frame(&VariableExecutionFrame::ReceiverMethod {
        identity: "actual-method".to_owned(),
    });
    assert_eq!(
        method.link_allocated_instance_variables(
            &allocation,
            &[Some("v".to_owned())],
            registry.facts()
        ),
        AllocatedInstanceLinkOutcome::Linked
    );
    method.define_literal("v", "VALUE", registry.facts());
    let target = resolve_literal_place("v", &method, false, registry.facts());
    let restored = restore_execution_frame(&parent, &method);
    let mut next = restored.enter_called_frame(&VariableExecutionFrame::ReceiverMethod {
        identity: "next-method".to_owned(),
    });
    assert_eq!(
        next.link_allocated_instance_variables(
            &allocation,
            &[Some("v".to_owned())],
            registry.facts()
        ),
        AllocatedInstanceLinkOutcome::Linked
    );
    assert_eq!(
        next.literal_contents_at(
            &resolve_literal_place("v", &next, false, registry.facts()),
            registry.facts()
        ),
        Some("VALUE")
    );
    let relocation = VariableProofRelocation {
        source_offsets: BTreeMap::from([(10, 20)]),
        activations: BTreeMap::from([(
            "manufacturer".to_owned(),
            "template-manufacturer".to_owned(),
        )]),
        ..Default::default()
    };
    let moved = next.relocated(&relocation);
    let relocated_target = relocation.place(&target);
    assert_ne!(
        canonical_binding_value_key(&relocated_target),
        canonical_binding_value_key(&target)
    );
    assert_eq!(
        moved.literal_contents_at(&relocated_target, registry.facts()),
        Some("VALUE")
    );
    assert_eq!(moved.relocated(&relocation.inverse().unwrap()), next);
}

#[test]
fn retained_local_wrapper_follows_the_new_physical_instance_link() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let (mut state, allocation) = fixture();
    let original = resolve_literal_place("v", &state, false, registry.facts());
    let identity =
        tcl_names::variable::RawBindingSlotId::Variable(Box::new(original.cell.clone().unwrap()));
    let key = state
        .raw_bindings
        .insert(tcl_compiler::raw_binding::RawBindingSlot {
            identity,
            contents: tcl_compiler::raw_binding::RawBindingContents::Direct(Box::new(
                original.clone(),
            )),
        });
    state
        .raw_bindings
        .bindings
        .insert(tcl_compiler::var_resolve::cell_key(&original), key);
    assert_eq!(
        state.link_allocated_instance_variables(
            &allocation,
            &[Some("v".to_owned())],
            registry.facts()
        ),
        AllocatedInstanceLinkOutcome::Linked
    );
    let target = resolve_literal_place("v", &state, false, registry.facts());
    assert!(matches!(
        target.cell.as_ref().map(|cell| &cell.owner),
        Some(CellOwner::AllocatedInstance(_))
    ));
    state.define_literal("v", "VALUE", registry.facts());
    assert_eq!(
        state.link_allocated_instance_variables(
            &allocation,
            &[Some("v".to_owned())],
            registry.facts()
        ),
        AllocatedInstanceLinkOutcome::Linked
    );
}
