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
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One variable that two calls set. The class of the other call says nothing
//! about the object a method is called on.

use tcl_compiler::analyser::{Analyser, AnalysisResult};

const CLASSES: &str = "oo::class create A {method onlya {} {return a}}
oo::class create B {method onlyb {} {return b}}
oo::class create F {method mk {} {return [A new]}}
set f [F new]
proc ma {} {return [A new]}
proc mb {} {return [B new]}
proc ml {} {list [A new]}
";

fn unknown_methods(analysis: &AnalysisResult) -> Vec<&str> {
    let found = analysis.diagnostics.iter();
    found
        .filter(|diagnostic| diagnostic.code.as_str() == "W308")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

#[track_caller]
fn unknown(script: &str, count: usize) {
    let program = format!("{CLASSES}{script}\n");
    let mut analyser = Analyser::new();
    let analysis = analyser.analyse(&program, "tcl8.6");
    assert_eq!(unknown_methods(&analysis).len(), count, "{program}");
}

#[test]
fn a_call_takes_the_class_of_the_set_before_it() {
    for first in ["[ma]", "[$f mk]", "[$::f mk]", "[lindex [ml] 0]"] {
        for second in ["[mb]", "[B new]"] {
            for script in [
                "set o FIRST\n$o onlya\nset o SECOND",
                "catch {set o FIRST; $o onlya}\nset o SECOND",
                "if 1 {set o FIRST\n$o onlya}\nset o SECOND",
                "foreach c {0 1} {\nset o FIRST\n$o onlya\nset o SECOND\n}",
                "set o SECOND\nset o FIRST\n$o onlya",
                "proc p {} {\nset o SECOND\nset o FIRST\n$o onlya\n}",
            ] {
                let script = script.replace("FIRST", first);
                unknown(&script.replace("SECOND", second), 0);
            }
        }
    }
}

#[test]
fn a_known_class_still_reports_a_method_it_does_not_have() {
    for script in [
        "set o [ma]\n$o onlyb",
        "set o [B new]\n$o nosuch\nset o [lindex [ml] 0]",
        "set o [lindex [ml] 0]\nset o [B new]\n$o nosuch",
        "set o [B new]\nset o2 $o\n$o2 nosuch",
        "set o [B new]\nset done \"\"\n$o nosuch",
        "rename B C\nset o [C new]\n$o nosuch",
        "set class B\nset o [$class new]\n$o nosuch",
    ] {
        unknown(script, 1);
    }
}

#[test]
fn an_object_or_a_procedure_that_is_replaced_unseen() {
    let helpers = "proc mk c {return [A new]}\nproc other c {return [B new]}";
    for script in [
        "set q mk\nrename $q {}\nrename other $q\n[mk 1] onlyb",
        "set q mk\nrename $q {}\nrename other $q\nset o [mk 1]\n$o onlyb",
        "foreach c {0 1} {\nset o [mk 0]\nif {$c} {$o destroy; B create $o; $o onlyb}\n}",
        "foreach c {0 1} {\nset o [mk 0]\nif {$c} {$o destroy; B create $o}\nif {$c} {$o onlyb}\n}",
        "set o [A new]\n$o destroy\nB create $o\n$o onlyb",
        "proc again p {$p destroy; B create $p}\nset o [A new]\nagain $o\n$o onlyb",
    ] {
        unknown(&format!("{helpers}\n{script}"), 0);
    }
    for script in [
        "set o [mk 1]\n$o onlyb",
        "set o [A new]\n$o destroy\nB create $o\n$o nosuch",
        "set o [A new]\nset p [B new]\n$p destroy\nB create $p\n$o onlyb",
        "rename mk $c\nset o [A new]\n$o onlyb",
    ] {
        unknown(&format!("{helpers}\nset c x\n{script}"), 1);
    }
}

/// Only one `set` gives the variable of this scope a value.
#[test]
fn the_only_set_keeps_the_known_class() {
    unknown(
        "proc make {} {\nset o [A new]\nset o\n}\nset o [make]\n$o wrong",
        1,
    );
    unknown(
        "oo::class create G {method make {} {time {set x 1}; return [A new]}}\n\
         set g [G new]\nset o [$g make]\n$o wrong",
        1,
    );
}

/// `[mk 0]` is empty, so the call runs something else.
#[test]
fn an_empty_result_can_run_another_command() {
    let empty = "proc mk f {if {$f} {return [A new]}}";
    let whole = "proc mk f {if {$f} {return [A new]} else {A new}}";
    for (other, expands) in [
        ("proc wrong args {}", "{*}"),
        ("proc unknown args {}", ""),
        ("proc un args {}\nnamespace unknown un", ""),
        ("proc {} m {}", ""),
    ] {
        for call in [
            format!("{expands}[mk 0] wrong"),
            format!("set o [mk 0]\n{expands}$o wrong"),
        ] {
            unknown(&format!("{other}\n{empty}\n{call}"), 0);
            unknown(&format!("{other}\n{whole}\n{call}"), 1);
        }
    }
    unknown(&format!("{empty}\n[mk 0] wrong\nset o [mk 0]\n$o wrong"), 2);
}

#[test]
fn a_procedure_may_be_replaced_under_a_computed_name() {
    let made = [
        "{B new}",
        "{return [B new]}",
        "{set made [B new]\nreturn $made}",
    ];
    for body in made {
        for computed in [
            "set p mk\nproc $p {} {A new}",
            "proc m[string index k 0] {} {A new}",
            "foreach p {mk} {proc $p {} {A new}}",
            "proc define name {proc $name {} {A new}}\ndefine mk",
            "proc define name {uplevel #0 [list proc $name {} {A new}]}\ndefine mk",
            "namespace eval :: {set p mk; proc $p {} {A new}}",
            "proc other {} {A new}\nset p mk\nrename mk {}\nrename other $p",
            "namespace eval n {}\nset p mk\nproc ::$p {} {A new}",
        ] {
            unknown(
                &format!("proc mk {{}} {body}\n{computed}\nset o [mk]\n$o onlya"),
                0,
            );
        }
        for harmless in ["", "set p x\nproc get_$p {} {A new}", "proc ::n::$f {} {}"] {
            unknown(
                &format!("proc mk {{}} {body}\n{harmless}\nset o [mk]\n$o onlya"),
                1,
            );
        }
    }
}

#[test]
fn a_procedure_may_be_replaced_by_a_file_that_the_program_runs() {
    let load = "source other.tcl";
    for script in ["set o [mk]\n$o onlya", "[mk] onlya"] {
        unknown(&format!("proc mk {{}} {{B new}}\n{load}\n{script}"), 0);
        unknown(&format!("proc mk {{}} {{B new}}\n{script}"), 1);
        unknown(
            &format!("proc mk {{}} {{return [B new]}}\n{load}\n{script}"),
            1,
        );
    }
    for sure in ["[B new] onlya", "set o [B new]\n$o onlya"] {
        unknown(&format!("proc mk {{}} {{B new}}\n{load}\n{sure}"), 1);
    }
}
