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

//! Programs `tcl opt` once rewrote into different programs, run beside their
//! rewrite under each release's tclsh.

use crate::common::{run_tcl, run_tclsh_file, tclshs_from};
use std::path::Path;

/// Under every release from `since`, `source` prints `expected` and its
/// rewrite does all that `source` does. The rewrite holds `rewritten` (empty
/// where nothing need fire).
fn assert_rewrites(since: &str, cases: &[(&str, &str, &str)]) {
    for (series, tclsh) in tclshs_from(since) {
        let tclsh = Path::new(&tclsh);
        for (source, expected, rewritten) in cases {
            let original = run_tclsh_file(tclsh, source).expect("run original");
            assert!(original.success(), "tclsh{series}:\n{source}");
            assert_eq!(
                String::from_utf8_lossy(&original.stdout),
                *expected,
                "tclsh{series}:\n{source}"
            );
            let optimised = run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                "full",
                "--dialect",
                &format!("tcl{series}"),
            ]);
            assert_eq!(
                run_tclsh_file(tclsh, &optimised).expect("run rewrite"),
                original,
                "tclsh{series}:\n{source}\n=>\n{optimised}"
            );
            assert!(
                optimised.contains(rewritten),
                "tcl{series}: expected `{rewritten}` in\n{optimised}"
            );
        }
    }
}

/// #3301: a ternary that is another ternary's condition.
#[test]
fn a_ternary_condition_keeps_its_parentheses() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {a} {set r [expr {($a ? 0 : 1) ? $a * 1 + 2 + 3 : 7 + 0}]; return $r}\n\
             puts [p 1],[p 0]\n",
            "7,5\n",
            "",
        )],
    );
}

/// #3304: a folded string is written as one word.
#[test]
fn a_folded_string_is_one_word() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {return [expr {1 ? \"a b\" : \"\"}]}\nputs [p]\n",
                "a b\n",
                "",
            ),
            ("puts [expr {1 ? \"a;b\" : \"\"}]\n", "a;b\n", ""),
            ("puts <[string length [expr {\"\"}]]>\n", "<0>\n", ""),
        ],
    );
}

/// #3307: a brace put in a quoted word is counted by the braced body around
/// it.
#[test]
fn a_constant_brace_is_escaped_in_a_quoted_word() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {\n    set l \"\\{\"\n    puts \"x$l\"\n}\np\n",
                "x{\n",
                "puts \"x\\{\"",
            ),
            (
                "proc p {} {set l \"\\}\"; if {$l eq \"a\"} {puts a} else {puts \"x$l\"}}\np\n",
                "x}\n",
                "",
            ),
            (
                "proc p {} {set l \"\\}\"; puts \"x$l\"}\np\n",
                "x}\n",
                "puts \"x\\}\"",
            ),
            (
                "proc p {a} {set n \"\\}\"; set r [expr {$a eq $n}]; return $r}\n\
                 puts [p \"\\}\"][p b]\n",
                "10\n",
                "",
            ),
            (
                "proc p {} {puts \"x[string range \"a\\{b\" 0 1]\"}\np\n",
                "xa{\n",
                "",
            ),
        ],
    );
}

/// A constant in an expression is the string it holds: its `$` and `[…]` are
/// text there too.
#[test]
fn a_string_constant_in_an_expression_is_escaped() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {a} {\n    set l {$q}\n    set m {[x]}\n    if {$a eq $l} {puts l}\n    \
             if {$a ne $m} {puts m}\n    puts -\n}\np {$q}\np {[x]}\n",
            "l\nm\n-\n-\n",
            "",
        )],
    );
}

/// The text before a variable reference ends at its `$`; the constant put
/// there must not join it.
#[test]
fn a_constant_does_not_join_the_text_before_it() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {} {set l abc; set abc 5; puts \"$$l\"}\np\n",
                "$abc\n",
                "",
            ),
            (
                "proc p {} {set l 1; puts [string length \"\\x4$l\"]}\np\n",
                "2\n",
                "",
            ),
            (
                "proc p {} {set l {a b}; puts x\\\"$l; puts <$l>}\np\n",
                "x\"a b\n<a b>\n",
                "",
            ),
        ],
    );
}

/// A condition that is not one braced word is substituted, then parsed: a
/// variable stands for expression text, and the condition stays one word.
#[test]
fn an_unbraced_condition_is_not_rewritten_as_an_expression() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {x} {if $x%8==0 {return y} else {return n}}\nputs [p 5+3][p 8]\n",
                "ny\n",
                "if $x%8==0 ",
            ),
            (
                "proc p {x} {if $x==0&&1 {return y} else {return n}}\nputs [p 0][p 1]\n",
                "yn\n",
                "if $x==0&&1 ",
            ),
            (
                "proc p {a} {if [string length $a]==0 {return e}; return f}\nputs [p {}][p b]\n",
                "ef\n",
                "if [string length $a]==0 ",
            ),
            (
                "proc p {} {set m {1 + 0}; if $m {puts z}; if $m==1 {puts r}; if \"$m == 1\" {puts q}}\np\n",
                "z\nr\nq\n",
                "",
            ),
        ],
    );
}

/// #3306: a one-word list is that word, not the whole command.
#[test]
fn a_one_word_foreach_list_replaces_only_its_word() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {} {set l abc; foreach q $l {puts <$q>}}\np\nproc p2 {} {set n 2; incr n; foreach x $n {puts <$x>}}\np2\n",
            "<abc>\n<3>\n",
            "",
        )],
    );
}

/// The operand O117 compares is the word alone, not what follows it.
#[test]
fn a_measured_word_ends_where_it_ends() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {a} {if {[string length $a;] == 0} {return e}; return f}\nputs [p {}][p b]\n",
            "ef\n",
            "",
        )],
    );
}

/// A number spelled its own way is compared as it is spelled.
#[test]
fn a_signed_or_padded_number_keeps_its_spelling() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {a} {set x -1.50; if {$a ne $x} {puts yes} else {puts no}}\np -1.50; p -1.5\nproc q {a} {set x -0x10; puts [expr {$a eq $x}]}\nq -0x10; q -16\nproc s {a} {set x \" 5 \"; puts [expr {$a eq $x}]}\ns 5; s { 5 }\nproc t {a} {set x +5; puts [expr {$a < $x}]}\nt ,a; t 4\n",
            "no\nyes\n1\n0\n0\n1\n0\n1\n",
            "",
        )],
    );
}

/// A variable the procedure unsets may not be there to read.
#[test]
fn an_unset_operand_still_raises() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {} {set a 5; unset a; if {$a && 0} {return a}; return b}\nputs [catch p m]:$m\nproc q {} {set a 5; unset a; set r [expr {$a * 0}]; return $r}\nputs [catch q m]:$m\nproc s {c} {set a 5; if {$c} {unset a}; set r [expr {$a == $a}]; return $r}\nputs [catch {s 1} m]:$m\n",
            "1:can't read \"a\": no such variable\n1:can't read \"a\": no such variable\n1:can't read \"a\": no such variable\n",
            "",
        )],
    );
}

/// `source` reads a carriage return as a newline and ends at a Ctrl-Z.
#[test]
fn a_control_character_is_written_as_an_escape() {
    assert_rewrites(
        "8.4",
        &[(
            "proc e {x} {puts [string length $x][string match *\\r* $x]}\nproc p {} {set l \"a\\rb\"; e \"x$l\"; e $l}\np\n",
            "41\n31\n",
            "",
        )],
    );
}

/// A ternary returns its branch as it is spelled.
#[test]
fn a_ternary_branch_keeps_its_computation() {
    assert_rewrites(
        "8.5",
        &[(
            "proc p {c y} {if {$c} {set x 0x10} else {set x 010}; set r [expr {($y ? $x + 0 : 3) eq \"16\"}]; puts $r}\np 1 1; p 0 1\n",
            "1\n0\n",
            "",
        )],
    );
}

/// `in` raises on a malformed list.
#[test]
fn a_malformed_list_still_raises() {
    assert_rewrites(
        "8.5",
        &[(
            "proc p {} {set k \"a \\{ b\"; if {1 in $k} {return y}; return n}\nputs [catch p m]:$m\n",
            "1:unmatched open brace in list\n",
            "",
        )],
    );
}

/// An ordered comparison with a string reads the spelling too. Octal `010` is
/// 8 before Tcl 9.
#[test]
fn an_ordered_comparison_keeps_the_computation() {
    assert_rewrites(
        "8.4",
        &[(
            "proc p {c} {if {$c} {set x 0x10} else {set x 0x3}; puts [expr {($x + 0) < \"0z\"}]}\np 1; p 0\n",
            "0\n0\n",
            "",
        )],
    );
}

/// A variable one branch leaves unset may not be there to read either, and a
/// script's own `string` measures as it likes.
#[test]
fn a_dropped_operand_or_command_is_the_one_written() {
    assert_rewrites(
        "8.4",
        &[
            (
                "proc p {c} {if {$c} {set a 5}; set r [expr {$a * 0}]; return $r}\n\
                 puts [p 1][catch {p 0}]\n",
                "01\n",
                "",
            ),
            (
                "proc string {op s} {return 0}\n\
                 proc p {a} {if {[string length $a] == 0} {return e}; return f}\n\
                 puts [p x]\n",
                "e\n",
                "",
            ),
        ],
    );
}
