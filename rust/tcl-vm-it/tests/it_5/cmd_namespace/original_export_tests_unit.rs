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

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

fn pending_list(vm: &Vm) -> Value {
    Value::native_list_constructor(
        vec![Value::new_native_string_bytes(b"unreached".as_slice())],
        crate::fixture::strings(vm),
    )
}

#[test]
fn jim_export_noop_does_not_reach_original_operand_getters() {
    crate::install_surfaces();
    let vm = crate::fixture::core(tcl_vm::test_support::profile("jim"));
    let original = pending_list(&vm);
    assert!(original.resident_string_bytes().is_none());
}
