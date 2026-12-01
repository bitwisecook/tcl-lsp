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

//! Actual raw command attachments and native compiler epoch transitions.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

fn native_vm(engine: &str) -> Vm {
    Vm::with_native_core(
        Box::new(Vec::<u8>::new()),
        Rc::new(tcl_vm::host_native::NativeHost::new()),
        tcl_registry::model::ingress::resolve_environment(engine).unit_profile(),
        tcl_registry::special_vars::NativeBootstrapInputs::default(),
    )
    .expect("actual native core")
}

fn invoke(vm: &mut Vm, command: &str, arguments: &[&str]) -> Code {
    let words = arguments
        .iter()
        .map(|word| Value::string(*word))
        .collect::<Vec<_>>();
    vm.invoke_command(command, &words).code
}

#[test]
fn imported_builtin_keeps_its_raw_compiler_after_origin_handler_replacement() {
    crate::install_surfaces();

    let mut vm = native_vm("tcl8.6");
    assert_eq!(invoke(&mut vm, "rename", &["set", "N::set"]), Code::Ok);
}
