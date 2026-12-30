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

//! A runtime `expr` substitutes a `"…"` operand and leaves a `{…}` one as
//! written. tclsh 8.4.20 through 9.1b0 all return `[id 9]`, `0` and `pre5`
//! for the rows below; the evaluator substituted both spellings (#2227).

#[cfg(have_tommath)]
use tcl_runtime::interp::{Code, Interp};

#[cfg(have_tommath)]
fn eval(script: &str) -> (Code, String) {
    let mut interp = Interp::new();
    let code = interp.eval_str(script.as_bytes());
    let result = String::from_utf8_lossy(&interp.result_bytes()).into_owned();
    (code, result)
}

#[cfg(have_tommath)]
#[test]
fn a_braced_expr_operand_is_literal_and_a_quoted_one_substitutes() {
    for (script, expected) in [
        (
            "proc id {v} { return $v }; set e {{[id 9]}}; expr $e",
            "[id 9]",
        ),
        ("set x 5; set e {{pre$x} eq \"pre$x\"}; expr $e", "0"),
        ("set x 5; set e {\"pre$x\"}; expr $e", "pre5"),
        // A braced operand still folds its backslash-newline, and only that.
        (r#"set e "{a\\\n    b}"; expr $e"#, "a b"),
        (r#"set e "{a\\tb}"; expr $e"#, r"a\tb"),
    ] {
        assert_eq!(eval(script), (Code::Ok, expected.to_owned()), "{script}");
    }
}

/// An integer to the first power is the operand as it is spelt (#3323).
#[cfg(have_tommath)]
#[test]
fn an_integer_to_the_first_power_keeps_its_spelling() {
    let script = r#"
proc c {e} {catch [list uplevel #0 [list expr $e]] m; return $m}
set a 0x10; set o 1
set r [list [c {010 ** 1}] [c {$a ** $o}] [c {$a ** 01}] [c {" 5 " ** 1}] [c {1.50 ** 1}] [c {0x10 ** 1.0}] [c {-0x10 ** 1}] [c {0x10 ** 1 ** 1}] [c {0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF ** 1}]]
"#;
    let expected =
        "010 0x10 0x10 { 5 } 1.5 16.0 -16 0x10 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF";
    assert_eq!(eval(script), (Code::Ok, expected.to_owned()));
}

#[cfg(have_tommath)]
#[test]
fn a_number_is_compared_as_spelt_and_returned_in_decimal() {
    let script = r#"
set a 0x10
list [expr {$a}] [expr {1 ? $a : 0}] [expr {[set a]}] [expr {" 7"}] [expr {{1.50}}] [expr {0x10 eq 16}] [expr {1.50 in {1.50}}] [expr {+" 0x7"}] [expr {int(0x10)}] $a [catch {expr {1 ? "NaN" : 0}} m] $m
"#;
    assert_eq!(
        eval(script),
        (
            Code::Ok,
            "16 16 16 7 1.5 0 1 7 16 0x10 1 {domain error: argument not in valid range}".to_owned()
        )
    );
}
