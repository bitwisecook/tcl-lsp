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

//! Minimal VM script evaluator (no tcltest, no traces) — for isolating VM bugs.
//! Usage: `echo '<script>' | cargo run -p tcl-vm-cli --example eval`

use std::io::Read;

use tcl_codegen::codegen::codegen_module;
use tcl_codegen::compile_service::BytecodeCompileService;
use tcl_lowering::cfg_builder::build_cfg_codegen as build_cfg;
use tcl_lowering::lowering::lower_to_ir_for_bytecode as lower_to_ir;
use tcl_registry::CommandRegistry;

fn main() {
    tcl_catalogue::install().expect("the shipped surface set installs");
    let mut src = String::new();
    std::io::stdin().read_to_string(&mut src).expect("stdin");
    let registry = CommandRegistry::build_default();
    let ir = lower_to_ir(&src, registry.facts());
    let cfg = build_cfg(&ir, false);
    let asm = match codegen_module(&cfg, &ir, registry.facts()) {
        Ok(asm) => asm,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    if std::env::var("DIS").is_ok() {
        eprintln!(
            "=== ::top ===\n{}",
            tcl_codegen::codegen::format::format_function_asm(&asm.top_level)
        );
        for f in asm.procedures.values() {
            eprintln!(
                "=== proc {} ===\n{}",
                f.name,
                tcl_codegen::codegen::format::format_function_asm(f)
            );
        }
    }
    // `DIS` shows the standalone lowering; execution goes through the VM's
    // own compile entry, which supplies the native preflight a module compiled
    // without an entry lacks.
    drop(asm);
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_compiler(Box::new(BytecodeCompileService::default()));
    let c = match vm.try_eval_source(&src) {
        Ok(c) => c,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    if c.code.is_ok() {
        println!("OK: {}", c.result.to_str());
    } else {
        println!("ERR: {}", c.result.to_str());
    }
}
