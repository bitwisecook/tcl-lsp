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

//! The releases' integer readers: `string is integer` (a C `int` through 8.6,
//! read as `Tcl_GetIntFromObj` does on each; any integer from 9.0) both as the
//! command and as 8.6's compiled `numericType; push 1; eq`, `string is
//! wideinteger` (an unsigned wide before 9.0), `-failindex` (8.4's `strtol`
//! stop), `lreplace` past the end on 8.4 and 8.5, and `incr`, which reads its
//! increment before its variable on 8.4 and its variable first from 8.5.
//!
//! Each vector runs through the bytecode VM at every release and, when the
//! matching real tclsh is on PATH, under it too, so the table cannot drift
//! from C Tcl.

use std::cell::RefCell;
use std::io::Write as _;
use std::rc::Rc;

use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_dialect::TclVersion;
use tcl_vm::{CompileService, Vm};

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

fn vm_output(src: &str, version: TclVersion) -> String {
    let profile = tcl_registry::model::ingress::resolve_environment(version.dialect_name())
        .analyser_profile();
    let service = BytecodeCompileService::for_profile(profile);
    let asm = service
        .compile_for_profile(src, profile)
        .expect("test script compiles for its selected profile");
    let cap = Capture::default();
    let mut vm = Vm::with_output(Box::new(cap.clone()));
    vm.set_compiler(Box::new(service));
    vm.set_runtime_version(version);
    let _ = vm.run_module(&asm);
    String::from_utf8_lossy(&cap.0.borrow()).trim().to_string()
}

fn tclsh_output(version: TclVersion, src: &str) -> Option<String> {
    let mut child = std::process::Command::new(format!("tclsh{}", version.version_string()))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(src.as_bytes())
        .expect("write");
    let out = child.wait_with_output().expect("run");
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The expected stdout of one vector under each release, in `TclVersion::ALL`
/// order.
struct Vector {
    name: &'static str,
    script: &'static str,
    want: [&'static str; 5],
}

const INTEGER_WORDS: &str = "{2147483647 4294967295 4294967296 -4294967295 9223372036854775807 \
     18446744073709551615 18446744073709551616 0x7fffffff { 12 } 12x {}}";

const INT_UP_TO_8_5: &str = "1 1 0 1 0 1 0 1 1 0 1";
const INT_8_6: &str = "1 1 0 1 0 0 0 1 1 0 1";
const INT_FROM_9_0: &str = "1 1 1 1 1 1 1 1 1 0 1";

const NOT_WIDE_ON_8_4: &str = "bad class \"wideinteger\": must be alnum, alpha, ascii, control, \
     boolean, digit, double, false, graph, integer, lower, print, punct, space, true, upper, \
     wordchar, or xdigit";

const INCR_FROM_8_5: &str = "1:expected integer but got \"x\":while executing|\
     1:expected integer but got \"abc\":(reading increment)|\
     1:expected integer but got \"abc\":(reading increment)|\
     1:expected integer but got \"x\":while executing|\
     1:expected integer but got \"1.5\":while executing|\
     1:expected integer but got \"2.5\":(reading increment)|\
     0:100000000000000000000|\
     0:9223372036854775808";

const INCR_TOP_FROM_8_5: &str = "1:expected integer but got \"x\":while executing\n\
     1:expected integer but got \"x\":while executing\n\
     1:expected integer but got \"abc\":(reading increment)";

const LREPLACE_FROM_8_6: &str = "0:a b c x|0:a b c|0:x|0:a b x c|0:a b c x";

const LREPLACE_INLINE_TO_8_5: &str = "1:list doesn't contain element 5:NONE|\
     1:list doesn't contain element 5:NONE|1:list doesn't contain element 3:NONE|0:x|\
     1:list doesn't contain element 5:NONE|0:x a b c";

const LREPLACE_INLINE_FROM_8_6: &str = "0:a b c x|0:a b c x|0:a b c|0:x|0:a b c x|0:x a b c";

const INCR_ARRAY_FROM_8_5: &str = "1:expected integer but got \"x\"|\
     1:expected integer but got \"abc\"|1:expected integer but got \"abc\"|0:1|\
     1:expected integer but got \"abc\"|1:can't set \"A\": variable is array";

const VECTORS: &[Vector] = &[
    Vector {
        name: "compiled string is integer",
        script: "set r {}\nforeach v $words {lappend r [string is integer $v]}\nputs $r\n",
        want: [
            INT_UP_TO_8_5,
            INT_UP_TO_8_5,
            INT_8_6,
            INT_FROM_9_0,
            INT_FROM_9_0,
        ],
    },
    Vector {
        name: "compiled string is integer -strict in a procedure",
        script: "proc p v {string is integer -strict $v}\nset r {}\n\
                 foreach v $words {lappend r [p $v]}\nputs $r\n",
        want: [
            "1 1 0 1 0 1 0 1 1 0 0",
            "1 1 0 1 0 1 0 1 1 0 0",
            "1 1 0 1 0 0 0 1 1 0 0",
            "1 1 1 1 1 1 1 1 1 0 0",
            "1 1 1 1 1 1 1 1 1 0 0",
        ],
    },
    Vector {
        name: "string is integer through a dynamic command name",
        script: "set c string\nset r {}\nforeach v $words {lappend r [$c is integer $v]}\nputs $r\n",
        want: [
            INT_UP_TO_8_5,
            INT_UP_TO_8_5,
            INT_8_6,
            INT_FROM_9_0,
            INT_FROM_9_0,
        ],
    },
    Vector {
        name: "string is wideinteger is unsigned before 9.0",
        script: "set r {}\nforeach v {9223372036854775807 9223372036854775808 \
                 18446744073709551615 -18446744073709551615 18446744073709551616} \
                 {lappend r [catch {string is wideinteger $v} m]:$m}\nputs [join $r |]\n",
        want: [
            "",
            "0:1|0:1|0:1|0:1|0:0",
            "0:1|0:1|0:1|0:1|0:0",
            "0:1|0:0|0:0|0:0|0:0",
            "0:1|0:0|0:0|0:0|0:0",
        ],
    },
    Vector {
        name: "-failindex stops where the release's reader stops",
        script: "set r {}\nforeach v {12x 4294967296 99999999999999999999x { 12 x} abc 0x 0x1g \
                 077 089 { -12} 9223372036854775808} {\ncatch {unset f}\n\
                 set ok [string is integer -failindex f $v]\n\
                 lappend r $ok:[expr {[info exists f] ? $f : \"-\"}]\n}\nputs $r\n",
        want: [
            "0:2 0:-1 0:-1 0:4 0:0 0:1 0:3 1:- 0:1 1:- 0:-1",
            "0:2 0:-1 0:20 0:4 0:0 0:1 0:3 1:- 0:1 1:- 0:-1",
            "0:2 0:-1 0:20 0:4 0:0 0:1 0:3 1:- 0:1 1:- 0:-1",
            "0:2 1:- 0:20 0:4 0:0 0:1 0:3 1:- 1:- 1:- 1:-",
            "0:2 1:- 0:20 0:4 0:0 0:1 0:3 1:- 1:- 1:- 1:-",
        ],
    },
    Vector {
        name: "lreplace refuses a first index past the end on 8.4 and 8.5",
        script: "set r {}\nforeach args {{{a b c} 5 6 x} {{a b c} 3 3} {{} 1 1 x} \
                 {{a b c} 2 1 x} {{a b c} end+2 end+3 x}} {\n\
                 set rc [catch {eval lreplace $args} m]\n\
                 lappend r [expr {$rc ? \"$rc:$m:$::errorCode\" : \"$rc:$m\"}]\n}\n\
                 puts [join $r |]\n",
        want: [
            "1:list doesn't contain element 5:NONE|1:list doesn't contain element 3:NONE|0:x|\
             0:a b x c|1:bad index \"end+2\": must be integer or end?-integer?:NONE",
            "1:list doesn't contain element 5:NONE|1:list doesn't contain element 3:NONE|0:x|\
             0:a b x c|1:list doesn't contain element end+2:NONE",
            LREPLACE_FROM_8_6,
            LREPLACE_FROM_8_6,
            LREPLACE_FROM_8_6,
        ],
    },
    Vector {
        name: "compiled lreplace follows the release too",
        script: "set rc [catch {lreplace {a b c} 5 6 x} m]\n\
                 puts [expr {$rc ? \"$rc:$m:$::errorCode\" : \"$rc:$m\"}]\n",
        want: [
            "1:list doesn't contain element 5:NONE",
            "1:list doesn't contain element 5:NONE",
            "0:a b c x",
            "0:a b c x",
            "0:a b c x",
        ],
    },
    Vector {
        name: "inline lreplace in a command substitution follows the release",
        script: "proc sub {first last} {\nset y [lreplace {a b c} $first $last x]\nreturn $y\n}\n\
                 proc lit {} {\nset y [lreplace {a b c} 5 6 x]\nreturn $y\n}\n\
                 proc lit3 {} {\nset y [lreplace {a b c} 3 3]\nreturn $y\n}\n\
                 proc empty {} {\nset y [lreplace {} 1 1 x]\nreturn $y\n}\n\
                 set r {}\n\
                 foreach c {{set y [lreplace {a b c} 5 6 x]} lit lit3 empty {sub 5 6} \
                 {sub -1 -2}} {\n\
                 set rc [catch $c m]\n\
                 lappend r [expr {$rc ? \"$rc:$m:$::errorCode\" : \"$rc:$m\"}]\n}\n\
                 puts [join $r |]\n",
        want: [
            LREPLACE_INLINE_TO_8_5,
            LREPLACE_INLINE_TO_8_5,
            LREPLACE_INLINE_FROM_8_6,
            LREPLACE_INLINE_FROM_8_6,
            LREPLACE_INLINE_FROM_8_6,
        ],
    },
    Vector {
        name: "incr of an array element or an array reads its operands in the release's order",
        script: "proc p {} {\narray set A {k x}\nset r {}\n\
                 foreach c {{incr A(k) abc} {incr A(zz) abc} {incr nope abc} {incr A(zz) 1} \
                 {incr A abc} {incr A 1}} {\nset rc [catch $c m]\nlappend r $rc:$m\n}\n\
                 return [join $r |]\n}\nputs [p]\n",
        want: [
            "1:expected integer but got \"abc\"|1:expected integer but got \"abc\"|\
             1:expected integer but got \"abc\"|\
             1:can't read \"A(zz)\": no such element in array|\
             1:expected integer but got \"abc\"|1:can't read \"A\": variable is array",
            INCR_ARRAY_FROM_8_5,
            INCR_ARRAY_FROM_8_5,
            INCR_ARRAY_FROM_8_5,
            INCR_ARRAY_FROM_8_5,
        ],
    },
    Vector {
        name: "incr in a procedure reads its operands in the release's order",
        script: "proc row {v amount} {\nset rc [catch {incr v $amount} m]\n\
                 if {$rc} { return \"$rc:$m:[string trim [lindex [split $::errorInfo \\n] 1]]\" }\n\
                 return \"$rc:$m\"\n}\nset r {}\n\
                 foreach {v a} {x abc 1 abc 1.5 abc x 2.5 1.5 2 1 2.5 1 99999999999999999999 \
                 9223372036854775807 1} {lappend r [row $v $a]}\nputs [join $r |]\n",
        want: [
            "1:expected integer but got \"abc\":(reading increment)|\
             1:expected integer but got \"abc\":(reading increment)|\
             1:expected integer but got \"abc\":(reading increment)|\
             1:expected integer but got \"2.5\":(reading increment)|\
             1:expected integer but got \"1.5\":while executing|\
             1:expected integer but got \"2.5\":(reading increment)|\
             1:integer value too large to represent:(reading increment)|\
             0:-8",
            INCR_FROM_8_5,
            INCR_FROM_8_5,
            INCR_FROM_8_5,
            INCR_FROM_8_5,
        ],
    },
    Vector {
        name: "incr at top level, by name and of an unset variable",
        script: "set v x\nset rc [catch {incr v abc} m]\n\
                 puts \"$rc:$m:[string trim [lindex [split $::errorInfo \\n] 1]]\"\n\
                 set c incr\nset v x\nset rc [catch {$c v abc} m]\n\
                 puts \"$rc:$m:[string trim [lindex [split $::errorInfo \\n] 1]]\"\n\
                 catch {unset u}\nset rc [catch {incr u abc} m]\n\
                 puts \"$rc:$m:[string trim [lindex [split $::errorInfo \\n] 1]]\"\n",
        want: [
            "1:expected integer but got \"abc\":(reading increment)\n\
             1:expected integer but got \"abc\":(reading increment)\n\
             1:expected integer but got \"abc\":(reading increment)",
            INCR_TOP_FROM_8_5,
            INCR_TOP_FROM_8_5,
            INCR_TOP_FROM_8_5,
            INCR_TOP_FROM_8_5,
        ],
    },
];

fn script(vector: &Vector) -> String {
    format!("set words {INTEGER_WORDS}\n{}", vector.script)
}

#[test]
fn integer_reads_follow_the_release() {
    for vector in VECTORS {
        for (version, want) in TclVersion::ALL.into_iter().zip(vector.want) {
            let want = if want.is_empty() {
                wideinteger_refusals()
            } else {
                want.to_owned()
            };
            assert_eq!(
                vm_output(&script(vector), version),
                want,
                "{} (VM, {})",
                vector.name,
                version.version_string()
            );
        }
    }
}

#[test]
fn integer_reads_agree_with_the_real_tclsh() {
    for vector in VECTORS {
        for (version, want) in TclVersion::ALL.into_iter().zip(vector.want) {
            let want = if want.is_empty() {
                wideinteger_refusals()
            } else {
                want.to_owned()
            };
            if let Some(real) = tclsh_output(version, &script(vector)) {
                assert_eq!(
                    real,
                    want,
                    "{} (tclsh{})",
                    vector.name,
                    version.version_string()
                );
            }
        }
    }
}

/// 8.4 has no `wideinteger` class: each of the five words is refused.
fn wideinteger_refusals() -> String {
    vec![format!("1:{NOT_WIDE_ON_8_4}"); 5].join("|")
}
