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

//! Actual C interpreter result roles and completion transport ownership.

#[allow(unused_imports)]
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

use crate::unit_prelude::ok;
use tcl_vm::Value;
use tcl_vm::Vm;

#[test]
fn modern_trace_state_restores_return_and_error_metadata_without_child_copies() {
    crate::install_surfaces();
}

fn vector_failure(_vm: &mut Vm, arguments: &[Value]) -> tcl_runtime_api::Completion<Value> {
    assert_eq!(arguments[0].native_object_reference_count(), 2);
    crate::unit_prelude::err("VECTOR FAILURE")
}

fn vector_success(_vm: &mut Vm, arguments: &[Value]) -> tcl_runtime_api::Completion<Value> {
    assert_eq!(arguments[0].native_object_reference_count(), 2);
    ok(Value::string("DONE"))
}

#[test]
fn jim_original_vector_captures_error_arguments_before_releasing_argv() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let mut vm = crate::fixture::core(profile);
    vm.register("vector_failure", vector_failure);
    let arguments = [Value::new_native_string_bytes(
        b"original\xff\0tail".as_slice(),
    )];
    let completion = vm.try_invoke_command("vector_failure", &arguments).unwrap();
    assert_eq!(completion.code, tcl_runtime_api::Code::Error);
    assert_eq!(arguments[0].native_object_reference_count(), 2);
}

#[test]
fn jim_successful_vector_releases_all_temporary_argument_owners() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let mut vm = crate::fixture::core(profile);
    vm.register("vector_success", vector_success);
    let arguments = [Value::new_native_string_bytes(
        b"original\xff\0tail".as_slice(),
    )];
    let completion = vm.try_invoke_command("vector_success", &arguments).unwrap();
    assert_eq!(completion.code, tcl_runtime_api::Code::Ok);
    assert_eq!(arguments[0].native_object_reference_count(), 1);
}
