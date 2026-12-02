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

//! Command-resolution conformance for the bytecode VM: run every shared
//! vector (`tcl_syntax::naming::conformance`) through compile + execute
//! and require the dispatch the table (itself pinned against real tclsh)
//! says C Tcl performs.  The VM's `lookup_command` / `resolve_command_fqn`
//! route through the canonical `naming::resolve_command_with`, and this
//! test is what keeps that true end-to-end.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

use tcl_codegen::compile_service::BytecodeCompileService;
use tcl_syntax::naming::conformance::{vector_script, vectors};

#[derive(Clone)]
struct Capture(Rc<RefCell<Vec<u8>>>);
impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Compile + run `src`; return `(ok, stdout)`.
/// The script as the VM compiles and runs it: the bare catalogue defines no
/// release, so a module lowered against it selects no compiler for `set`.
fn run(src: &str) -> (bool, String) {
    let buf = Rc::new(RefCell::new(Vec::new()));
    let mut vm = tcl_vm::test_support::native_vm_with_output(Box::new(Capture(Rc::clone(&buf))));
    vm.set_compiler(Box::new(BytecodeCompileService::default()));
    let c = vm.try_eval_source(src).expect("original source provider");
    let out = String::from_utf8(buf.borrow().clone()).expect("utf-8");
    (c.code.is_ok(), out)
}

#[test]
fn vm_dispatch_matches_every_vector() {
    crate::install_surfaces();
    for v in vectors() {
        let script = vector_script(&v);
        let (ok, out) = run(&script);
        assert!(
            ok,
            "vector line {}: VM errored on script:\n{script}",
            v.line
        );
        let want = v.want().unwrap_or_else(|| "-".to_string());
        assert_eq!(
            out.trim(),
            want,
            "vector line {} (ns={} path={:?} defs={:?} call={}): VM dispatch disagrees with C Tcl\nscript:\n{script}",
            v.line,
            v.ns,
            v.path,
            v.defs,
            v.call,
        );
    }
}

/// Installs the shipped command surfaces; every test calls it before its
/// first registry read, so the binary needs no test-install fallback.
fn install_surfaces() {
    tcl_registry::install_shipped().expect("the shipped surface set installs");
}
