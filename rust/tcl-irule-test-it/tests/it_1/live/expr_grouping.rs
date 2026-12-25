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

//! The custom operators' grouping, checked in real Tcl interpreters, where the
//! rewrite runs as it does in the embedded one.

use super::lib_dir;
use std::fmt::Write;

/// Expressions and the values BIG-IP 21.1 gives them
/// (`docs/design/f5/bigip-irule-parser-measurements.md`, section 4a).
pub(super) const GROUPINGS: [(&str, &str); 9] = [
    ("not 1 starts_with \"\"", "1"),
    ("! 1 starts_with \"\"", "1"),
    ("! (\"abc\" contains \"z\")", "1"),
    ("~ 1 contains \"2\"", "1"),
    ("~ (1 contains \"2\")", "-1"),
    ("- 1 starts_with \"-\"", "1"),
    ("- (1 starts_with \"-\")", "0"),
    ("\"a-1\" ends_with - 1", "1"),
    ("5 - 1 contains \"1\"", "4"),
];

#[test]
fn prefix_operators_bind_tighter_than_a_custom_comparison_in_real_tcl() {
    let mut script = format!(
        "namespace eval ::tmm {{\n\
         \x20   proc _orig_info args {{uplevel 1 ::info $args}}\n\
         \x20   proc _orig_rename args {{uplevel 1 ::rename $args}}\n\
         \x20   proc _host_catch args {{uplevel 1 ::catch $args}}\n\
         }}\n\
         cd {{{}}}\n\
         source _registry_data.tcl\n\
         source expr_ops.tcl\n\
         ::tmm::expr_ops::install\n",
        lib_dir().display()
    );
    for (expression, _) in GROUPINGS {
        writeln!(script, "puts [expr {{{expression}}}]").expect("a string takes writes");
    }
    script += "puts [catch {expr {! \"abc\" contains \"a\"}}]\n";
    let want: Vec<&str> = GROUPINGS.iter().map(|&(_, answer)| answer).collect();
    for tclsh in tcl_test_support::available_tclshs() {
        let answers = tcl_test_support::run_script(&tclsh.path, script.as_bytes())
            .expect("tclsh")
            .strict_text()
            .expect("tclsh answers");
        let answers: Vec<&str> = answers.lines().collect();
        assert_eq!(answers[..want.len()], want, "{}", tclsh.path.display());
        assert_eq!(answers[want.len()..], ["1"], "`!` refuses a string operand");
    }
}
