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

//! Fixed original-object observations from actual C Tcl and pinned Jim.

use crate::value::Value;
use tcl_syntax::native_object::NativeObjectCacheSnapshot as Cache;
use tcl_syntax::native_string::NativeStringProtocol;

#[test]
fn dictionary_conversion_order_preserves_original_alias_cache_and_working_storage() {
    let protocol = NativeStringProtocol::C(tcl_dialect::TclVersion::V9_0);
    let copy_first = Value::new_native_string_bytes(&b"k 1"[..]);
    let alias = copy_first.clone();
    let root = copy_first.prepare_native_dictionary(protocol).unwrap();
    assert!(matches!(alias.native_object_snapshot().cache, Cache::None));
    assert!(!root.is_same_object(&copy_first));
    let convert_first = Value::new_native_string_bytes(&b"k 1"[..]);
    let alias = convert_first.clone();
    let child = convert_first
        .prepare_native_dictionary_after_conversion(protocol)
        .unwrap();
    assert!(matches!(
        alias.native_object_snapshot().cache,
        Cache::Dictionary { .. }
    ));
    assert!(!child.is_same_object(&convert_first));
    assert!(child.into_value().resident_string_bytes().is_some());
    let increment = convert_first
        .prepare_native_dictionary_for_increment(protocol)
        .unwrap();
    assert!(increment.into_value().resident_string_bytes().is_none());
    assert_eq!(alias.resident_string_bytes().unwrap().as_ref(), b"k 1");
}
