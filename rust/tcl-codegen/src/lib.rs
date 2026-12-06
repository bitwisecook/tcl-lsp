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

//! The emitters of the Tcl compiler pipeline: what IR, CFG, SSA and native
//! plans become.
//!
//! - [`codegen`] — the bytecode emitter ([`codegen::codegen_module`]), WASM
//!   emission ([`codegen::wasm::compile_wasm`] over a built unit), peephole and
//!   layout passes, and disassembly formatting.
//!
//! The drivers that take Tcl source to a module (the compile service and
//! reference-body inlining) are `tcl-compile`'s.

#![recursion_limit = "256"]
#![deny(missing_docs)]

// Host diagnostics cannot observe the private transcript worker (as in
// `tcl-unit`).
macro_rules! eprintln {
    ($($arg:tt)*) => {
        if ::tcl_runtime_api::diagnostic_output::host_diagnostics_enabled() {
            ::std::eprintln!($($arg)*);
        }
    };
}

#[cfg(test)]
#[allow(unused_macros)]
macro_rules! println {
    ($($arg:tt)*) => {
        if ::tcl_runtime_api::diagnostic_output::host_diagnostics_enabled() {
            ::std::println!($($arg)*);
        }
    };
}

/// Bytecode and WASM emission, disassembly, and instruction data for explorer views.
pub mod api {
    pub use crate::codegen::format::{format_function_asm, instruction_operand_text};
    pub use crate::codegen::wasm::{
        ValType, WasmCodegenPlan, WasmCompileOptions, WasmFunction, WasmModule, WasmOp,
        WasmSemanticDecline, compile_wasm,
    };
    pub use crate::codegen::{
        FunctionAsm, Instruction, ModuleAsm, Op, Operand, codegen_module_with_command_mutations,
    };
}

pub mod codegen;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
