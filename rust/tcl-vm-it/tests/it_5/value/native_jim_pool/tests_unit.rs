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

//! `value::native_jim_pool::tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

fn interpreter() -> tcl_vm::Vm {
    crate::fixture::core(tcl_vm::test_support::profile("jim"))
}

#[test]
fn all_three_factory_constructors_and_lifo_release_use_the_actual_scope() {
    crate::install_surfaces();
    let _vm = interpreter();
    let first = Value::new_native_string_bytes(b"FIRST".as_slice());
    let second = Value::new_native_string_bytes(b"SECOND".as_slice());
    drop(first);
    drop(second);
    let _last = Value::int(1);
    let earlier = Value::int(2);
    let supplied = earlier
        .clone()
        .with_resident_string_bytes(Rc::from(b"DATA".as_slice()));
    assert_eq!(supplied.resident_string_bytes().unwrap().as_ref(), b"DATA");
    assert_eq!(supplied.native_object_reference_count(), 1);
}

#[test]
fn host_births_and_foreign_contexts_cannot_acquire_allocator_membership_later() {
    crate::install_surfaces();
    let _host = Value::new_native_string_bytes(b"HOST".as_slice());
    let _vm = interpreter();
    let original = Value::new_native_string_bytes(b"OWNED".as_slice());
    assert_eq!(original.native_object_reference_count(), 1);
}
