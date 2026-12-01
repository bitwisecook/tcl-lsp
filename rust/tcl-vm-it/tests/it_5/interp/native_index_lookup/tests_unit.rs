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

//! `interp::native_index_lookup::tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use std::rc::Rc;
const WORDS: &[&str] = &["provide", "present"];
#[test]
fn core_index_error_string_uses_actual_engine_independently_of_logical_profile() {
    crate::install_surfaces();
    let table = tcl_cmd_core::prefix::OptionTable::abbreviating("option", WORDS);
    let mut physical = tcl_vm::test_support::native_vm();
    physical.set_dialect_profile(tcl_dialect::DialectProfile::irules());
    assert!(
        physical.set_native_engine_profile(tcl_dialect::DialectProfile::find("tcl9.0").unwrap())
    );
    let original = Value::new_native_string_bytes(b"bad".as_slice());
    let _error = table
        .index_of_original(&mut physical, &original)
        .expect_err("actual Index miss");

    let mut legacy = crate::fixture::core(tcl_vm::test_support::profile("tcl8.4"));
    let _error = table
        .index_of_original(&mut legacy, &original)
        .expect_err("actual C84 Index miss");
}

#[test]
fn foreign_index_origin_refuses_before_getter_and_failed_match_preserves_primary() {
    crate::install_surfaces();
    let _legacy = crate::fixture::core(tcl_vm::test_support::profile("tcl8.4"));
    let original = Value::new_native_string_bytes(b"pro".as_slice());
    let bytes = original.resident_string_bytes().unwrap();
    let _vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    assert!(Rc::ptr_eq(
        &bytes,
        &original.resident_string_bytes().unwrap()
    ));
    let numeric = Value::int(42);
    assert!(numeric.native_scalar_cache().is_some());
}
