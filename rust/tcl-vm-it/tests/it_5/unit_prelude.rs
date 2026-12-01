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

//! The wider set of public names the VM's former unit tests reached through
//! their parent modules' imports, for the tests moved from `tcl-vm`'s `src`
//! under item 264a. Each moved file imports it whole.

pub use std::cell::RefCell;
pub use tcl_cmd_core::CmdError;
pub use tcl_cmd_core::index::NativeIndexOps;
pub use tcl_syntax::native_string::NativeStringProtocol;
pub use tcl_syntax::number::Number;
pub use tcl_syntax::value::{ValueError, ValueOps};
pub use tcl_vm::{Frames, TclError, VarStore};

/// A `TCL_OK` completion of `value`, as the VM's former `interp::ok`.
pub fn ok(value: tcl_vm::Value) -> tcl_runtime_api::Completion<tcl_vm::Value> {
    tcl_runtime_api::Completion::new(tcl_runtime_api::Code::Ok, value, tcl_vm::Value::empty())
}

/// A `TCL_ERROR` completion with `message`, as the VM's former `interp::err`.
pub fn err(message: impl AsRef<str>) -> tcl_runtime_api::Completion<tcl_vm::Value> {
    tcl_runtime_api::Completion::new(
        tcl_runtime_api::Code::Error,
        tcl_vm::Value::string(message.as_ref()),
        tcl_vm::Value::empty(),
    )
}
