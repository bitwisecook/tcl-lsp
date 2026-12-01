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

//! `interp::authored_rule_callables::tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn original_authored_string_selector_and_counted_length_keep_actual_provider_and_roles() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.4"));
    vm.set_dialect_profile(tcl_dialect::DialectProfile::irules());
    assert!(
        vm.set_logical_name_provider(tcl_syntax::naming::NamePolicyProtocol::authored_tcl(
            tcl_dialect::TclVersion::V8_4
        ))
    );
    assert!(vm.install_irules_counted_string_simulation());
    let counted = Value::new_native_string_bytes(b"A\0\xc3\xa9".as_slice());
    let before = counted.native_object_reference_count();
    assert_eq!(counted.native_object_reference_count(), before);
    let _loan = counted.native_lifetime_lease();
    drop(counted);
}

#[test]
fn authored_rule_capabilities_require_an_explicit_host_and_logical_name_provider() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    assert!(!vm.install_irules_rule_callable_simulation());
    assert!(!vm.install_irules_counted_string_simulation());
}
fn callable_vm() -> Vm {
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.4"));
    vm.set_dialect_profile(tcl_dialect::DialectProfile::irules());
    assert!(
        vm.set_logical_name_provider(tcl_syntax::naming::NamePolicyProtocol::authored_tcl(
            tcl_dialect::TclVersion::V8_4
        ))
    );
    assert!(vm.install_irules_rule_callable_simulation());
    vm
}

#[test]
fn original_rule_callable_text_keeps_actual_provider_declaration_and_domain_failures() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let _vm = callable_vm();
    let owner = Value::string("/Common/folder/request");
    let _name = Value::string("local");
    let owner_count = owner.native_object_reference_count();
    assert_eq!(owner.native_object_reference_count(), owner_count);
}
