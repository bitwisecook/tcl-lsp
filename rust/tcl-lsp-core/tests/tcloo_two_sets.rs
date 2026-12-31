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
    assert_eq!(unknown_methods(analysis).len(), count, "{program}");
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
