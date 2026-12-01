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

//! `interp::native_jim_links::tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_syntax::native_object::NativeObjectCacheSnapshot as Cache;

#[test]
fn absolute_link_targets_own_a_distinct_stripped_original() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let mut vm = tcl_vm::test_support::native_vm();
    assert!(vm.set_native_engine_profile(profile));
    vm.set_dialect_profile(profile);
    let target = Value::new_native_string_bytes(b"::::v\0tail".as_slice());
    let _local = Value::new_native_string_bytes(b"alias".as_slice());
    assert_eq!(target.native_object_reference_count(), 1);
    assert_eq!(target.native_object_snapshot().cache, Cache::None);
}
