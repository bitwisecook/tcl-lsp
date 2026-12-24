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

//! The codegen-corpus constructs brought to tclsh's bytecode (#2545) still run
//! as tclsh runs them: a top-level `foreach` left to run, a compacted
//! procedure body, an assignment whose target claims its slot first, an empty
//! body, a `dict with` body, `array` subcommands invoked through their
//! implementation commands, a `tailcall` resolved in its namespace, and the
//! forms of loops, `catch`, `linsert` and `dict update` that only some
//! releases compile to. The
//! expectation is what tclsh 8.5.19, 8.6.18, 9.0.5 and 9.1.0 print running the
//! script as a file, and is checked against each release's tclsh when it is
//! installed.

use std::cell::RefCell;
use std::rc::Rc;

use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_dialect::TclVersion;
use tcl_vm::{Code, Vm};

const SCRIPT: &str = r#"foreach x {a b} {puts -nonewline $x}
puts ""
proc f {y} {set x [expr {$y + (1+2)}]; return $x}
puts [f 4]
proc g {} {set s a; append s b; lappend l c; unset s; return $l}
puts [g]
proc h {} {}
puts <[h]>
proc w {} {set d {a 1 b 2}; dict with d { set z [expr {$a + $b}] }; return $d}
puts [w]
set e {y 2}
array set a {x 1}
array set a $e
puts [list [lsort [array get a]] [lsort [array names a]] [array size a]]
"#;

const EXPECTED: &str = "ab\n7\nc\n<>\na 1 b 2\n{1 2 x y} {x y} 2\n";

/// `array` is an ensemble from 8.6: a subcommand resolves by unique prefix,
/// and a word naming none, or an argument count its implementation rejects,
/// reaches the implementation's own error. Only the head of an unknown
/// subcommand's message is compared: the subcommand list grows in 9.0.
const ARRAY_ENSEMBLE: &str = r"array set a {x 1 y 2}
set s size
proc head {m} {lindex [split $m :] 0}
puts [list [lsort [array na a]] [array $s a] [catch {array zz a} m] [head $m]]
puts [list [catch {array size a b} m] $m [catch {array} m] $m]
proc p {} {array set b {k v}; list [array get b] [catch {array set b} m] $m [catch {array bogus b} m] [head $m]}
puts [p]
";

const ARRAY_ENSEMBLE_EXPECTED: &str = concat!(
    "{x y} 2 1 {unknown or ambiguous subcommand \"zz\"}\n",
    "1 {wrong # args: should be \"array size arrayName\"} ",
    "1 {wrong # args: should be \"array subcommand ?arg ...?\"}\n",
    "{k v} 1 {wrong # args: should be \"array set arrayName list\"} ",
    "1 {unknown or ambiguous subcommand \"bogus\"}\n",
);

/// Loops, `catch`, `linsert`, expanded words and the `dict` bodies, each of
/// which has another form on some release.
const FORMS: &str = r#"proc each {l m} {
    set r {}
    foreach {a b} $l c $m {
        if {$a eq "skip"} continue
        if {$a eq "stop"} break
        foreach d {1 2 3} { if {$d == 2} continue; append r $a$b$c$d }
        foreach e {} { append r never }
    }
    lappend r $a $b $c $d [info exists e] [lsort [info locals]]
}
puts [each {p q r s skip x t} {1 2 3 4 5}]
puts [each {p q stop r u v} {}]
proc again {n} { foreach i {1 2} { if {$n} { append r $i<[again [expr {$n-1}]]> } else { return $i } }; set r }
puts [again 2]
proc bad {l} { foreach x $l { append r $x }; set r }
puts [list [catch {bad "a \{"} m] $m]
proc held {} { foreach i {1 2 3} { catch { if {$i == 2} continue; lappend r $i } c; lappend r $c }; set r }
puts [held]
proc traced {} { foreach i {1 2} { trace add variable i write no }; set i }
proc no args { error no }
puts [list [catch {traced} m] $m]
proc grow {x} { set l [list a $x c]; set l [linsert $l 1 n m]; set l [linsert $l end z]; list {*}$l -- {*}[list $x $x] }
puts [grow {b b}]
proc take {l} { lassign $l a b(1) rest; lset l 1 0 X; list $a $b(1) $rest $l }
puts [take {1 {2 3} 4 5}]
set q [list {*}{1 2} [llength {*}{{a b c}}] {*}[list 3 4]]
lassign $q q1 q2; puts $q$q1$q2
proc dicts {} {
    set d {a 1 b 2}
    dict update d a x b y { incr x; unset y; set z $x }
    dict for {k v} $d { if {$v == 9} break; lappend r $k $v }
    dict with d { incr a 5 }
    lappend r $d $z [catch {dict update d a x {error e$x}} m o] $m [dict get $o -code] $d
}
puts [dicts]
proc branch {n} { if {$n > 2} { set r big } elseif {$n > 1} { set r mid } else { set r low }; while {$n > 0} { incr n -1; if {$n == 1} continue; append r $n }; for {set i 0} {$i < 4} {incr i} { if {$i == 2} break; append r $i }; set r }
puts [branch 1][branch 2][branch 5]
"#;

const FORMS_EXPECTED: &str = r#"pq11pq13rs21rs23t41t435153 {} {} 5 3 0 {a b c d l m r}
pq1pq3 stop r {} 3 0 {a b c d l m r}
1<1<1>2<1>>2<1<1>2<1>>
1 {unmatched open brace in list}
1 1 {} 3 {1 1 {} 3}
1 {can't set "i": no}
a n m {b b} c z -- {b b} {b b}
1 {2 3} 4 {1 {X 3} 4 5}
1 2 3 3 412
a 2 {a 7} 2 1 e7 1 {a 7}
low001mid001big432001
"#;

/// `try`, `lmap` and `dict map` exist from 8.6.
const LATER_FORMS: &str = r"proc guard {} { foreach i {1 2 3} { try { if {$i == 2} continue; lappend r $i } on ok v { lappend r $v } finally { lappend r f$i } }; set r }
puts [guard]
proc mapped {} { list [lmap x {1 2 3 4} { if {$x == 2} continue; if {$x == 4} break; incr x }] [dict map {k v} {a 1 b 2} { if {$v == 1} continue; append v ! }] }
puts [mapped]
";

const LATER_FORMS_EXPECTED: &str = "1 1 f1 f2 3 {1 1 f1 f2 3} f3\n{2 4} {b 2!}\n";

/// `tailcall` exists from 8.6.
const TAILCALL: &str =
    "namespace eval n {proc t {} {return T}; proc c {} {tailcall t}}\nputs [n::c]\n";

const RELEASES: [TclVersion; 4] = [
    TclVersion::V8_5,
    TclVersion::V8_6,
    TclVersion::V9_0,
    TclVersion::V9_1,
];

#[derive(Clone, Default)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn run_file(version: TclVersion, script: &str) -> String {
    let output = Capture::default();
    let mut vm = Vm::with_output(Box::new(output.clone()));
    let profile = tcl_registry::model::resolve_environment(version.dialect_name()).unit_profile();
    vm.set_dialect_profile(profile);
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    let completion = vm.eval_source_directly(script).expect("source compiles");
    assert_eq!(
        completion.code,
        Code::Ok,
        "{version:?}: {}",
        completion.result.to_str()
    );
    String::from_utf8(output.0.borrow().clone()).expect("UTF-8 output")
}

fn oracle(version: TclVersion, script: &str) -> Option<String> {
    let tclsh = tcl_test_support::locate_tclsh(version).expect("the oracle is valid")?;
    let path = std::env::temp_dir().join(format!(
        "codegen-corpus-constructs-{}-{}-{}.tcl",
        std::process::id(),
        version.dialect_name(),
        script.len()
    ));
    std::fs::write(&path, script).expect("writes the script");
    let output = std::process::Command::new(&tclsh.path)
        .arg(&path)
        .output()
        .expect("runs tclsh");
    let _ = std::fs::remove_file(&path);
    assert!(
        output.status.success(),
        "{version:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(String::from_utf8(output.stdout).expect("UTF-8 output"))
}

#[test]
fn corpus_constructs_run_as_tclsh_runs_them() {
    for version in RELEASES {
        let mut cases = vec![(SCRIPT, EXPECTED), (FORMS, FORMS_EXPECTED)];
        if version != TclVersion::V8_5 {
            cases.push((TAILCALL, "T\n"));
            cases.push((LATER_FORMS, LATER_FORMS_EXPECTED));
            cases.push((ARRAY_ENSEMBLE, ARRAY_ENSEMBLE_EXPECTED));
        }
        for (script, expected) in cases {
            assert_eq!(run_file(version, script), expected, "{version:?}: {script}");
            if let Some(reference) = oracle(version, script) {
                assert_eq!(reference, expected, "tclsh {version:?}: {script}");
            }
        }
    }
}
