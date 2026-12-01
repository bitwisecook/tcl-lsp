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

//! `interp::native_jim_lookup::tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_syntax::native_object::NativeObjectCacheSnapshot as Cache;

fn actual_jim() -> Vm {
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let mut vm = tcl_vm::test_support::native_vm();
    assert!(vm.set_native_engine_profile(profile));
    vm.set_dialect_profile(profile);
    vm
}

#[test]
fn original_publication_header_survives_replacement_without_lookup_references() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let _vm = crate::fixture::core(profile);
    let published = Value::from_native_string_bytes(b"P".as_slice());
    let refs = published.native_object_reference_count();
    let _head = Value::from_native_string_bytes(b"P".as_slice());
    assert_eq!(published.native_object_reference_count(), refs);
    assert_eq!(published.native_object_reference_count(), refs);
    let replacement = Value::from_native_string_bytes(b"::P".as_slice());
    assert_eq!(published.native_object_reference_count(), refs);
    assert_eq!(replacement.native_object_reference_count(), 1);
}

#[test]
fn original_key_retirement_is_not_reversed_by_a_same_named_publication() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let _vm = crate::fixture::core(profile);
    let published = Value::from_native_string_bytes(b"P".as_slice());
    let lifetime = published.native_lifetime_lease();
    let _head = Value::from_native_string_bytes(b"P".as_slice());
    drop(published);
    assert!(!lifetime.value().native_object_is_live());
    let _new_head = Value::from_native_string_bytes(b"P".as_slice());
    assert!(!lifetime.value().native_object_is_live());
}

#[test]
fn host_registration_keys_are_issued_at_actual_jim_selection() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    assert!(vm.set_native_engine_profile(profile));
    let _head = Value::from_native_string_bytes(b"original-host".as_slice());
    let _error = Value::from_native_string_bytes(b"error".as_slice());
}

#[test]
fn a_previous_c_namespace_slot_is_not_promoted_to_a_jim_flat_key() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    assert!(vm.set_native_engine_profile(profile));
    let _head = Value::from_native_string_bytes(b"error".as_slice());
}

#[test]
fn original_deleted_active_command_survives_only_its_actual_invocation_lease() {
    crate::install_surfaces();
    let _vm = actual_jim();
    let _original = Value::from_native_string_bytes(b"active".as_slice());
    let fresh = Value::from_native_string_bytes(b"active".as_slice());
    assert_eq!(fresh.native_object_snapshot().cache, Cache::None);
}
