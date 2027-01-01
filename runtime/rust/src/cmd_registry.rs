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
use tcl_syntax::value::ValueOps;

use crate::interp::{Code, Interp};
use crate::obj::TclObj;

const NAME: &[u8] = b"::tcl::registry";

/// Add or remove the command for the release and the host. C leaves it to a
/// safe interpreter too. That would let an untrusted script write the registry.
pub(crate) fn select(interp: &mut Interp) {
    let has = interp.runtime_version() >= TclVersion::V9_1
        && !interp.is_safe()
        && interp.host().registry().is_some();
    if has {
        interp.register_builtin(NAME, cmd_registry);
    } else if interp.registered_builtin_name(NAME).as_deref() == Some(NAME) {
        interp.delete_command(NAME);
    }
}

fn cmd_registry(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let command = interp.as_str(&argv[0]);
    let host = interp.host();
    let Some(registry) = host.registry() else {
        return interp.error(b"registry is not supported");
    };
    match tcl_cmd_core::registry::registry(interp, registry, &command, &argv[1..]) {
        Ok(value) => {
            interp.set_result(value);
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
    }
}
