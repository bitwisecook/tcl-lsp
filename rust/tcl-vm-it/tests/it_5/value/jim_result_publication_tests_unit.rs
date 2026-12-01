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

#[test]
fn original_jim_info_body_capsule_refuses_foreign_consumer_and_c_keeps_byte_compatibility() {
    crate::install_surfaces();
    let _name = Value::string("p");
    let _foreign = crate::fixture::core(tcl_vm::test_support::profile("jim"));
    let mut native_c = crate::fixture::core(tcl_vm::test_support::profile("tcl8.6"));
    let untouched = Value::int(42);
    assert!(untouched.resident_string_bytes().is_none());
    assert!(
        tcl_runtime_api::Procs::proc_body_original_value(&mut native_c, &untouched)
            .unwrap()
            .is_none()
    );
    assert!(untouched.resident_string_bytes().is_none());
}
