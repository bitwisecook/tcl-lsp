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

//! `interp::native_command_names::tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_dialect::TclVersion;

#[test]
fn foreign_unresolved_cache_refuses_before_reached_conversion() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_runtime_version(TclVersion::V9_0);
    let original = Value::new_native_string_bytes(b"head".as_slice());
    original
        .install_unresolved_native_command_name_cache(
            tcl_native_model::InvocationDialect::for_version(TclVersion::V8_4),
        )
        .unwrap();
    let resident = original.resident_string_bytes().unwrap();
    let _expected = CmdError::from(ValueError::CommandProtocolUnavailable(
        "original command-name cache origin",
    ));
    assert!(Rc::ptr_eq(
        &resident,
        &original.resident_string_bytes().unwrap()
    ));
    assert_eq!(
        original.native_command_name_cache_origin(),
        Some(TclVersion::V8_4)
    );
    assert!(original.native_command_name_cache().is_none());
}
