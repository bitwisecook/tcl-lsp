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
//! `tcl::registry`, which only Tcl 9.1 on Windows has.

use tcl_dialect::TclVersion;
use tcl_runtime_api::Completion;

use crate::interp::{Vm, ok};
use crate::value::Value;

const NAME: &str = "tcl::registry";

/// Add or remove the command for the release and the host. C leaves it to a
/// safe interpreter too. That would let an untrusted script write the registry.
pub(crate) fn select(vm: &mut Vm) {
    let has =
        vm.runtime_version() >= TclVersion::V9_1 && !vm.is_safe() && vm.host().registry().is_some();
    if has {
        vm.register(NAME, cmd_registry);
    } else if vm.builtin_identity_for_key(NAME).as_deref() == Some(NAME) {
        vm.remove_command_exact(NAME);
    }
}

fn cmd_registry(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let command = vm.invoked_name().unwrap_or(NAME).to_owned();
    let host = vm.host_rc();
    let Some(registry) = host.registry() else {
        return crate::interp::err("registry is not supported");
    };
    match tcl_cmd_core::registry::registry(vm, registry, &command, args) {
        Ok(value) => ok(value),
        Err(error) => vm.cmd_error(error),
    }
}
