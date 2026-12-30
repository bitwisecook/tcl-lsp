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

//! A procedure keeps the findings of its body however often it is called (#3556).

use tcl_diagnostics::analyser::Analyser;

fn findings(source: &str, dialect: &str) -> Vec<(String, u32)> {
    crate::install_surfaces();
    let mut found: Vec<_> = Analyser::new()
        .analyse(source, dialect)
        .diagnostics
        .iter()
        .filter(|found| matches!(found.code.as_str(), "W210" | "W211" | "W220"))
        .map(|found| (found.code.as_str().to_owned(), found.span.start()))
        .collect();
    found.sort();
    found
}

/// tclsh 8.6 and 9.0 run each program without an error.
#[test]
fn a_body_draws_the_same_findings_for_one_call_and_for_several_3556() {
    for (definition, call, expected) in [
        (
            "proc p {} {\n    set unused 1\n    puts ok\n}\n",
            "p\n",
            ["W211"].as_slice(),
        ),
        (
            "proc p {m} {\n    if {$m eq {a}} { set x 1 } else { set x 2 }\n}\n",
            "p a\n",
            &["W211", "W220"],
        ),
        (
            "proc p {n} {\n    set dead 1\n    set dead 2\n    return [expr {$n + $dead}]\n}\n",
            "puts [p 1]\n",
            &["W220"],
        ),
        (
            "proc q {} {\n    set unused 1\n    puts ok\n}\nproc p {} { q; q }\n",
            "p\n",
            &["W211"],
        ),
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            for calls in [1, 2, 3] {
                let source = format!("{definition}{}", call.repeat(calls));
                let codes: Vec<_> = findings(&source, dialect)
                    .into_iter()
                    .map(|(code, _)| code)
                    .collect();
                assert_eq!(codes, expected, "{dialect}, {calls} calls: {definition}");
            }
        }
    }
}

/// A recursive call runs the body while the outer one is still in it, so its
/// locals are other cells: `seen` is read after the inner call.
#[test]
fn a_recursive_body_keeps_its_reads_3556() {
    let source = "proc p {n} {\n    set seen $n\n    if {$n > 0} { p [expr {$n - 1}] }\n    return $seen\n}\nputs [p 1]\nputs [p 2]\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(findings(source, dialect), [], "{dialect}");
    }
}
