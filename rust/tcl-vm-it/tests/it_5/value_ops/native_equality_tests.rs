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
//! Equality across byte, Unicode and integer objects, through public value operations.

use crate::prelude::*;
use tcl_syntax::{native_equality::full_native_equality, native_string::NativeStringProtocol};

#[test]
fn byte_and_unicode_equality_follow_the_original_native_cache() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.6"));
    let raw = Value::from_string_bytes(b"\xff".as_slice());
    let encoded = Value::from_string_bytes(b"\xc3\xbf".as_slice());
    assert_eq!(full_native_equality(&mut vm, &raw, &encoded), Ok(false));
    raw.native_unicode_units(NativeStringProtocol::C(tcl_dialect::TclVersion::V8_6))
        .unwrap();
    encoded
        .native_unicode_units(NativeStringProtocol::C(tcl_dialect::TclVersion::V8_6))
        .unwrap();
    assert_eq!(full_native_equality(&mut vm, &raw, &encoded), Ok(true));
}

#[test]
fn c_identity_shortcut_keeps_an_unmaterialized_integer() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_runtime_version(tcl_dialect::TclVersion::V9_0);
    let value = Value::int(5);
    assert_eq!(full_native_equality(&mut vm, &value, &value), Ok(true));
    assert!(value.resident_string_bytes().is_none());
}

#[test]
fn jim_identity_still_reaches_original_string_and_count_getters() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("jim"));
    let value = Value::int(5);
    assert_eq!(full_native_equality(&mut vm, &value, &value), Ok(true));
    assert_eq!(
        value.resident_string_bytes().as_deref(),
        Some(b"5".as_slice())
    );
    assert!(matches!(
        value.native_object_snapshot().cache,
        tcl_syntax::native_object::NativeObjectCacheSnapshot::JimString { num_chars: Some(1) }
    ));
}
