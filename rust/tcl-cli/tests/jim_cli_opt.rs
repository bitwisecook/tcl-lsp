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

//! `tcl opt --dialect jim` rewrites, each checked under jimsh 0.82.

mod common;

use common::run_tcl;

/// `source`'s rewrite, without the report appended to it.
fn optimised(source: &str) -> String {
    let output = run_tcl(&[
        "opt",
        "--source",
        source,
        "--profile",
        "full",
        "--dialect",
        "jim",
    ]);
    output
        .split("\n# ---")
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_owned()
}

/// Jim reimplements Tcl's `set`, `lassign`, `append` and the rest, so a write
/// one makes from inside another command ends the value held before it.
#[test]
fn a_write_by_an_inherited_builtin_reaches_the_next_read() {
    for (write, var) in [
        ("puts [set x 7]", "x"),
        ("puts [incr x]", "x"),
        ("puts [append x 5]", "x"),
        ("puts [lappend x 5]", "x"),
        ("puts $([set x 7] + 1)", "x"),
        ("lassign {8 9} x y", "x"),
        ("puts [lassign {8 9} x]", "x"),
        ("puts [regexp {b} abc x]", "x"),
        ("puts [catch {error e} x]", "x"),
    ] {
        let source = format!("set {var} 1; {write}; puts ${var}");
        let rewritten = optimised(&source);
        assert!(!rewritten.ends_with("puts 1"), "{source}\n=>\n{rewritten}");
    }
}

#[test]
fn a_fold_replaces_the_whole_expression_substitution() {
    assert_eq!(
        optimised("proc p {} {set a 2; set d $($a*3); return x$d}; puts [p]")
            .matches(')')
            .count(),
        0
    );
}

#[test]
fn a_literal_jim_respells_keeps_its_expression() {
    for source in [
        "set v [expr {0 + 010}]; puts $v",
        "proc p {} {return [expr {1 * 010}]}; puts [p]",
    ] {
        let rewritten = optimised(source);
        assert!(
            rewritten.contains("[expr {010}]") || rewritten.contains("puts 10"),
            "{source}\n=>\n{rewritten}"
        );
    }
}
