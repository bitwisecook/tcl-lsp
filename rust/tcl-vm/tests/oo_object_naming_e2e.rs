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

//! The command name a `TclOO` factory gives its object, wherever it is called.
//!
//! `new` always names the object `::oo::ObjN`, never relative to the calling
//! namespace (a method's object namespace, a namespaced proc, a `namespace
//! eval`); `create` with a relative name resolves against the current
//! namespace, and with an absolute name does not. Every vector runs in the
//! bytecode VM and in the pinned C Tcl 8.6 / 9.0 / 9.1 oracles
//! (`tcl_test_support::witness_tclsh`). Object counters differ between engines, so each script prints
//! names through `shape`, which rewrites every `::oo::Obj<digits>` to
//! `::oo::ObjN`.

use std::cell::RefCell;
use std::rc::Rc;

use tcl_compiler::cfg_builder::build_cfg_codegen;
use tcl_compiler::codegen::codegen_module;
use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_compiler::lowering::lower_to_ir;
use tcl_dialect::TclVersion;
use tcl_registry::CommandRegistry;
use tcl_vm::Vm;

#[derive(Clone, Default)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

const PRELUDE: &str = "\
proc shape {name} { regsub -all {::oo::Obj[0-9]+} $name ::oo::ObjN }
oo::class create Stmt { method execute {} { return ok } }
oo::class create Meta { superclass oo::class }
oo::class create Conn {
    method prepare {} { return [Stmt new] }
    method named {} { return [Stmt create st] }
    method rooted {} { return [Stmt create ::rooted] }
    method metaclass {} { return [Meta new] }
}
";

fn script(body: &str) -> String {
    format!("{PRELUDE}{body}")
}

fn vm_output(src: &str) -> String {
    let registry = CommandRegistry::build_default();
    let ir = lower_to_ir(src, &registry);
    let cfg = build_cfg_codegen(&ir, false);
    let asm = codegen_module(&cfg, &ir, &registry);

    let cap = Capture::default();
    let mut vm = Vm::with_output(Box::new(cap.clone()));
    vm.set_compiler(Box::new(BytecodeCompileService::default()));
    let completion = vm.run_module(&asm);
    let out = String::from_utf8_lossy(&cap.0.borrow()).trim().to_string();
    assert!(
        completion.code.is_ok(),
        "VM errored: {}\noutput so far:\n{out}",
        completion.result.to_str()
    );
    out
}

struct Vector {
    name: &'static str,
    body: &'static str,
    want: &'static str,
}

const VECTORS: &[Vector] = &[
    Vector {
        name: "new from a method names an absolute ::oo::ObjN, not one under the caller",
        body: "set c [Conn new]
set s [$c prepare]
puts [shape $s]
puts [$s execute]:[expr {[info object namespace $s] eq $s}]
$s destroy
puts [llength [info commands $s]]
",
        want: "::oo::ObjN\nok:1\n0",
    },
    Vector {
        name: "new from a proc in a namespace names an absolute ::oo::ObjN",
        body: "namespace eval ::app { proc mk {} { return [Stmt new] } }
set s [::app::mk]
puts [shape $s]:[$s execute]
puts [shape [namespace which -command $s]]
puts [info commands ::app::*]
",
        want: "::oo::ObjN:ok\n::oo::ObjN\n::app::mk",
    },
    Vector {
        name: "new inside namespace eval names an absolute ::oo::ObjN",
        body: "set s [namespace eval ::app { Stmt new }]
puts [shape $s]:[$s execute]
",
        want: "::oo::ObjN:ok",
    },
    Vector {
        name: "new at global level names an absolute ::oo::ObjN",
        body: "set s [Stmt new]
puts [shape $s]:[$s execute]:[expr {[info object namespace $s] eq $s}]
",
        want: "::oo::ObjN:ok:1",
    },
    Vector {
        name: "new of a metaclass from a method names an absolute ::oo::ObjN class",
        body: "set k [[Conn new] metaclass]
puts [shape $k]:[info object isa class $k]
",
        want: "::oo::ObjN:1",
    },
    Vector {
        name: "create with a relative name in a namespace resolves there",
        body: "set s [namespace eval ::app { Stmt create st }]
puts $s:[::app::st execute]
",
        want: "::app::st:ok",
    },
    Vector {
        name: "create with a relative name from a method resolves in the object's namespace",
        body: "set c [Conn new]
set s [$c named]
puts [shape $s]:[expr {$s eq \"[info object namespace $c]::st\"}]:[$s execute]
",
        want: "::oo::ObjN::st:1:ok",
    },
    Vector {
        name: "create with an absolute name from a method ignores the object's namespace",
        body: "puts [[Conn new] rooted]:[::rooted execute]
",
        want: "::rooted:ok",
    },
];

#[test]
fn vm_matches_the_pinned_object_naming_vectors() {
    for v in VECTORS {
        assert_eq!(vm_output(&script(v.body)), v.want, "{}", v.name);
    }
}

/// Every vector's `want` is what the pinned C Tcl oracles print.
#[test]
fn vectors_match_real_tclsh() {
    for release in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let Some(tclsh) = tcl_test_support::witness_tclsh(release) else {
            continue;
        };
        for v in VECTORS {
            let got = tcl_test_support::run_script(&tclsh.path, script(v.body).as_bytes())
                .expect("run tclsh")
                .strict_text()
                .unwrap_or_else(|e| panic!("[{}] {}: {e}", tclsh.patchlevel, v.name));
            assert_eq!(got, v.want, "[{}] {}", tclsh.patchlevel, v.name);
        }
    }
}
