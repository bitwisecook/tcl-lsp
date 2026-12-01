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
fn equal_explicit_prefix_does_not_issue_the_current_namespace_coordinate() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("jimtcl"));
    let original = Value::int(42);
    let prefix = Value::int(42);
    assert_ne!(
        original.native_object_identity(),
        prefix.native_object_identity()
    );
    let completion = crate::fixture::call(
        &mut vm,
        "namespace",
        &[
            Value::string("canonical"),
            prefix.clone(),
            Value::string("child"),
        ],
    );
    assert_eq!(completion.code, Code::Ok);
    assert!(prefix.resident_string_bytes().is_some());
    assert!(original.resident_string_bytes().is_none());
}
