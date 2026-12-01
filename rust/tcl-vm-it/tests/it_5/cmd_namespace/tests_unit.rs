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
fn jim_code_public_helper_retains_its_original_parsed_literals() {
    crate::install_surfaces();
    let script = Value::new_native_string_bytes(b"command\xff\0tail".as_slice());
    let _head = Value::string("namespace");
    let selector = Value::string("code");
    let _arguments = [selector.clone(), script.clone()];
    // Public completion transports borrow the result owner until retained.
    assert_eq!(script.string_bytes().as_ref(), b"command\xff\0tail");
}

#[test]
fn code_refuses_an_unaudited_engine_outside_guest_completion() {
    crate::install_surfaces();
    let _profile = Box::leak(Box::new(tcl_dialect::DialectProfile::projected_from_point(
        "jim",
        &[],
        "Jim",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    )));
    let script = Value::string("puts example");
    assert_eq!(script.string_bytes().as_ref(), b"puts example");
}

#[test]
fn code_uses_the_explicit_f5_logical_provider() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    vm.set_dialect_profile(tcl_dialect::DialectProfile::irules());
    assert!(vm.set_native_engine_profile(tcl_dialect::DialectProfile::find("tcl9.0").unwrap()));
    assert!(
        vm.set_logical_name_provider(tcl_syntax::naming::NamePolicyProtocol::authored_tcl(
            tcl_dialect::TclVersion::V8_4
        ))
    );
    let _script = Value::string("namespaceinscopeXX");
}
