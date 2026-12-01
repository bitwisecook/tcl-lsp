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

//! `interp::object_materialization::tests`, through the VM's public API.

#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_dialect::TclVersion;
use tcl_syntax::value::ValueOps;
use tcl_vm::Value;
use tcl_vm::Vm;

fn native_vm(environment: &str) -> Vm {
    crate::fixture::core(
        tcl_registry::model::ingress::resolve_environment(environment).unit_profile(),
    )
}

fn unknown_jim() -> &'static tcl_dialect::DialectProfile {
    Box::leak(Box::new(tcl_dialect::DialectProfile::projected_from_point(
        "jim",
        &[],
        "Jim",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    )))
}

#[test]
fn selected_authored_materialization_refuses_without_physical_fallback() {
    crate::install_surfaces();
    // naming.invocation.original-object-materialization-purpose
    // docs/design/analysis/name-resolution-proofs/invocation-original-object-materialization-purpose.md
    let mut vm = native_vm("tcl9.0");
    vm.set_dialect_profile(tcl_dialect::DialectProfile::irules());
    assert!(
        vm.set_logical_name_provider(tcl_syntax::naming::NamePolicyProtocol::authored_tcl(
            TclVersion::V8_4,
        ))
    );
    let member = Value::int(17);
    let list = vm.new_list(vec![member.clone()]);
    assert_eq!(vm.list_len(&list), Ok(1));
    vm.set_dialect_profile(unknown_jim());
    assert!(vm.list_len(&member).is_err());
    assert!(vm.list_elements(&member).is_err());
    assert!(vm.dict_pairs(&member).is_err());
    assert!(vm.new_dict_checked(Vec::new()).is_err());
    assert!(member.resident_string_bytes().is_none());
    // The actual host activation is an independent, positively selected
    // purpose, and leaving it restores the unavailable logical purpose.
}

#[test]
fn actual_object_materialization_preserves_foreign_compound_refusal() {
    crate::install_surfaces();
    // naming.invocation.original-object-materialization-purpose
    // docs/design/analysis/name-resolution-proofs/invocation-original-object-materialization-purpose.md
    let mut vm = native_vm("tcl8.6");
    vm.set_dialect_profile(unknown_jim());
    let foreign = NativeStringProtocol::C(TclVersion::V9_0);
    let member = Value::int(17);
    let list = Value::native_list_constructor(vec![member.clone()], foreign);
    let dictionary = Value::native_dictionary_constructor(
        vec![(Value::string("k"), member.clone())],
        None,
        foreign,
    )
    .unwrap();
    assert!(vm.list_len(&list).is_err());
    assert!(vm.list_elements(&list).is_err());
    assert!(vm.dict_pairs(&dictionary).is_err());
    assert!(list.resident_string_bytes().is_none());
    assert!(dictionary.resident_string_bytes().is_none());
    assert!(member.resident_string_bytes().is_none());
    assert!(list.with_native_compound_string_protocol(foreign).is_ok());
    assert!(
        dictionary
            .with_native_compound_string_protocol(foreign)
            .is_ok()
    );
}
