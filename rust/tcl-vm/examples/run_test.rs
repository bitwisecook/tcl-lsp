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

//! Drive a tcltest `.test` file through the VM (the bytecode executor) — the VM
//! analogue of `runtime/rust`'s `run_script --init`, for comparing tcltest
//! pass/fail/skip performance between the two runtimes.
//!
//! Usage: `TCL_LIBRARY=.../library cargo run -p tcl-vm --example run_test --
//! <file.test> [--tcl-version <x.y>] [--match <test-glob-list>] [--skip
//! <test-glob-list>]`
//!
//! The VM sources the selected library's real `init.tcl`, then obtains tcltest
//! through normal `package require` discovery. Runs on a large-stack worker
//! thread so deep recursion is a catchable error rather than a native-stack
//! overflow (matching the `run_script` driver).

use std::io::Write;

use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_dialect::{DialectProfile, TclVersion};
use tcl_vm::{CompileService, Value, Vm};

/// The `CompileService` the VM uses for runtime `eval` / command substitution:
/// the real Rust compiler pipeline (lower → CFG → bytecode).
type Svc = BytecodeCompileService;

/// Pass the VM's `puts` output straight through to the process stdout.
struct Stdout;
impl Write for Stdout {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let n = std::io::stdout().write(b)?;
        std::io::stdout().flush()?;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        std::io::stdout().flush()
    }
}

const STACK_BYTES: usize = 512 * 1024 * 1024;

#[cfg(not(test))]
fn main() {
    std::process::exit(run_with_args(std::env::args().skip(1).collect()));
}

/// The runner entry shared by the CLI and its product regression.
pub(crate) fn run_with_args(arguments: Vec<String>) -> i32 {
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || run(arguments.into_iter()))
        .expect("spawn")
        .join()
        .expect("worker panicked")
}

fn run(command_line: impl Iterator<Item = String>) -> i32 {
    let arguments = match Arguments::parse(command_line) {
        Ok(arguments) => arguments,
        Err(message) => {
            eprintln!(
                "{message}\nusage: run_test <file.test> [--tcl-version <x.y>] [--match <test-glob-list>] [--skip <test-glob-list>]"
            );
            return 2;
        }
    };
    // Optionally source the backend-constraint overlay after tcltest discovery
    // and before the test file so unsupported host/backend probes are skipped.
    let overlay = match std::env::var("TCL_BACKEND_CONSTRAINTS") {
        Ok(path) if !path.is_empty() => {
            format!("source {}\n", tcl_syntax::list::list_element(&path))
        }
        _ => String::new(),
    };
    // Diagnostic: `TCL_TEST_VERBOSE=1` makes tcltest announce each test as it
    // starts, so a hanging test can be pinpointed.
    let verbose = match std::env::var("TCL_TEST_VERBOSE") {
        Ok(v) if !v.is_empty() => "::tcltest::configure -verbose {body start}\n",
        _ => "",
    };
    let filter_config = if arguments.tcl_args.is_empty() {
        ""
    } else {
        "eval ::tcltest::configure $::argv\n"
    };
    let src = format!(
        "package require tcltest\nnamespace import -force ::tcltest::*\n{verbose}{filter_config}{overlay}source {}\n",
        tcl_syntax::list::list_element(&arguments.testfile)
    );
    let release = arguments.release;
    let profile = DialectProfile::find(release.dialect_profile_name()).expect("a release profile");
    let compiler = Svc::for_profile(profile);
    let asm = match compiler.compile(&src) {
        Ok(module) => module,
        Err(error) => {
            eprintln!("compile error: {}", error.0);
            return 1;
        }
    };

    let mut vm = Vm::with_output(Box::new(Stdout));
    vm.set_runtime_version(release);
    vm.set_compiler(Box::new(Svc::for_profile(profile)));
    let argument_count =
        i64::try_from(arguments.tcl_args.len()).expect("at most two filter options");
    let argument_list = Value::list(arguments.tcl_args.into_iter().map(Value::string).collect());
    vm.set_var("::argc", Value::int(argument_count))
        .expect("fresh runner has a writable argc");
    vm.set_var("::argv", argument_list)
        .expect("fresh runner has a writable argv");
    let init = vm.init_library();
    if !init.code.is_ok() {
        eprintln!("Tcl library initialisation error: {}", init.result.to_str());
        return 1;
    }
    let c = vm.run_module(&asm);
    if c.code.is_ok() {
        0
    } else {
        eprintln!(
            "VM error: {}\noptions: {}",
            c.result.to_str(),
            c.options.to_str()
        );
        1
    }
}

struct Arguments {
    testfile: String,
    release: TclVersion,
    tcl_args: Vec<String>,
}

impl Arguments {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let testfile = args.next().ok_or_else(|| "missing test file".to_owned())?;
        let mut release = TclVersion::V9_0;
        let mut tcl_args = Vec::<String>::new();
        while let Some(option) = args.next() {
            if option == "--tcl-version" {
                release = args
                    .next()
                    .and_then(|version| TclVersion::from_version_string(&version))
                    .ok_or_else(|| "--tcl-version requires a release".to_owned())?;
                continue;
            }
            let flag = match option.as_str() {
                "--match" | "-match" => "-match",
                "--skip" | "-skip" => "-skip",
                _ => return Err(format!("unknown option {option:?}")),
            };
            if tcl_args.iter().step_by(2).any(|argument| argument == flag) {
                return Err(format!("-{flag} may be supplied only once"));
            }
            let value = args
                .next()
                .ok_or_else(|| format!("-{flag} requires a value"))?;
            tcl_args.extend([flag.to_owned(), value]);
        }
        Ok(Self {
            testfile,
            release,
            tcl_args,
        })
    }
}
