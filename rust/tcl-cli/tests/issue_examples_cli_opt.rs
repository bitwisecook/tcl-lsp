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

//! The programs of the issues on what a command inside `[…]` does to the frame
//! around it (#3343, #3344, #3345, #3346, #3347, #3371, #3667, #3668, #3670, #3672,
//! #3681), as filed: `tcl opt` changes no output on the oldest or the newest `tclsh`.

mod common;
#[path = "common/reports.rs"]
mod reports;
#[path = "common/rewrite.rs"]
#[expect(dead_code, reason = "these programs need only part of it")]
mod rewrite;

use common::tclshs_from;
use rewrite::rewrite_behaves_alike;

fn assert_alike(programs: &[&str]) {
    assert_alike_from("8.4", programs);
}

fn assert_alike_from(oldest: &str, programs: &[&str]) {
    let mut found = tclshs_from(oldest);
    if found.len() > 2 {
        found.drain(1..found.len() - 1);
    }
    for (series, tclsh) in found {
        for program in programs {
            rewrite_behaves_alike(program, series, &tclsh);
        }
    }
}

/// The variables a nested `foreach`, `try` or `dict with` binds itself are written.
#[test]
fn names_a_nested_command_binds_itself_are_written_3343() {
    assert_alike(&[
        r"proc p {} {
    set n 41
    puts [foreach n {1 2} {}]
    puts $n
}
p
",
        r"proc p {} {
    set k z
    puts [dict for {k v} {a 1} {}]
    puts $k
}
p
",
        r"proc p {} {
    set m 41
    puts [try {error boo} on error {m} {string length q}]
    puts $m
}
p
",
        r"proc p {d} {
    set n 41
    puts [dict with d {string length x}]
    puts $n
}
p {n 5}
",
        r"proc p {} {
    set n 41
    puts [lmap n {1 2} {}]
    puts $n
}
p
",
        r"proc p {} {
    set i 0
    set z [lmap a($i) {1 2} {set i}]
    puts $z[array exists a]
}
p
",
    ]);
}

/// The text of an unbraced expression may write.
#[test]
fn an_unbraced_expression_may_write_3345() {
    assert_alike(&[
        r"proc p {} {
    set n 0
    set c {[incr n] < 3}
    puts [while $c {}]
    puts $n
}
p
",
        r"proc p {} {
    set n 0
    set c {[incr n] < 3}
    puts [expr $c]
    puts $n
}
p
",
        r"proc p {} {
    set n 0
    set c {[incr n] < 3}
    if $c {}
    puts $n
}
p
",
    ]);
}

/// `global` and `upvar` in the body of a nested command link the variable.
#[test]
fn a_link_in_a_nested_body_is_a_link_of_the_frame_3346() {
    assert_alike(&[
        r"set g 1
proc p {} {
    puts [if 1 {global g}]
    set g 7
    return
}
p
puts $g
",
        r"proc p {} {
    set m 1
    puts [if 1 {upvar 0 m k}]
    set k 8
    puts $m
}
p
",
        r"set g 0
proc p {} {puts [if 1 {global g; set g 5}]}
puts [catch {p} m]; puts $g
",
        r"set g 0
proc p {} {puts [catch {global g; set g 5}]}
puts [catch {p} m]; puts $g
",
    ]);
}

/// A nested command writes through a procedure or another frame.
#[test]
fn a_nested_command_writes_through_procedures_and_frames_3347() {
    assert_alike(&[
        r"proc setn {} {set ::n 5}
set n 41
puts [eval {setn}]
puts $n
",
        r"set n 41
puts [namespace eval :: {set n 5}]
puts $n
",
        r"set n 41
puts [uplevel #0 {set n 5}]
puts $n
",
        r"proc p {} {
    set n 41
    puts [apply {{} {upvar 1 n x; incr x}}]
    puts $n
}
p
",
        r"proc p {} {
    set n 41
    puts [uplevel #1 {incr n}]
    puts $n
}
p
",
        r"proc cmp {a b} {upvar 1 n n; incr n; string compare $a $b}
proc p {} {
    set n 0
    puts [lsort -command cmp {b a}]
    puts $n
}
p
",
        r"set n 41
set r [namespace inscope :: {set n 5}]
puts $n
",
        r"set n 41
set r [coroutine co eval {set n 5}]
puts $n
",
        r"set n 41
set r [regsub -command b abc {apply {x {incr ::n}}}]
puts $n
",
        r"proc p {} {set n 41; set r [uplevel #1 {set n 5}]; puts $n}
p
",
    ]);
}

/// `[break]` and a procedure that jumps leave the pass of the loop.
#[test]
fn a_nested_jump_leaves_the_pass_3371() {
    assert_alike(&[
        r"proc p {} {
    foreach i {1 2 3} {set n $i; set r [break]; set n 9}
    puts $n
}
p
",
        r"proc p {} {
    foreach i {1 2 3} {set n $i; my_next $i; set n 9}
    puts $n
}
proc my_next {i} {if {$i == 2} {return -code break}}
p
",
        r"proc skip {} {return -code continue}
proc p {} {
    set last none
    foreach i {1 2 3} {set last $i; if {$i>1} {skip}; set last x}
    puts $last
}
p
",
        r"proc p {} {
    foreach i {1 2 3} {set n $i; set r [if 1 {break}]; set n 9}
    puts $n
}
p
",
        r"proc p {} {
    foreach i {1 2 3} {set n $i; set r [continue]; set n 9}
    puts $n
}
p
",
    ]);
}

/// The same through a callback, a coroutine and a script given in several
/// words (#3347).
#[test]
fn a_nested_callback_or_joined_script_writes_a_global_3347() {
    let programs: Vec<String> = [
        "coroutine co apply {{} {set ::n 5}}",
        "coroutine co if 1 {set n 5}",
        "lsort -command {apply {{a b} {incr ::n; string compare $a $b}}} {b a}",
        "namespace eval :: set n 5",
        "namespace inscope :: set n 5",
        "interp eval {} set n 5",
    ]
    .iter()
    .flat_map(|command| {
        [
            format!("set n 41\nif {{[catch {{{command}}}]}} {{}}\nputs $n\n"),
            format!("proc p {{}} {{set n 41; set r [{command}]; puts $n}}\nset n 3\np\nputs $n\n"),
        ]
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// A script that an expanded word, a computed option or a template that is
/// not known brings into the frame.
#[test]
fn a_script_in_an_expanded_or_computed_word_writes_the_frame_3344() {
    assert_alike(&[
        r"proc p {} {
    set n 41
    set r [if {*}{1 {incr n}}]
    puts $n
}
p
",
        r"proc p {o} {
    set n 41
    set r [subst $o {[incr n]}]
    puts $n
}
p -nobackslashes
",
        r"interp alias {} sb {} subst {[incr n]}
proc p {} {
    set n 41
    puts [sb]
    puts $n
}
p
",
        r"proc p {} {
    set n 41
    catch {puts [subst {a[incr n]b[}]}
    puts $n
}
p
",
        r"set n 41
set r [switch [set o -exact] a a {incr n}]
puts $n
",
        r"set o -glob
set n 41
set r [switch $o -- abc {a* {incr n} default {}}]
puts $n
",
        r"proc p {s} {set n 41; puts [subst $s]; if {$n == 41} {puts same} else {puts diff}}
p {[incr n]}
",
        r"proc p {} {
    set n 41
    set r [foreach {*}{i 1 {incr n}}]
    puts $n
}
p
",
        r#"proc p {s} {set n 41; if {[subst $s] ne ""} {}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
"#,
        r"proc p {s} {set n 41; while {[subst $s] < 0} {}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
        r"proc p {s} {set n 41; foreach i [subst $s] {}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
        r"proc p {s} {set n 41; switch [subst $s] {42 {puts x}}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
        r"proc p {s} {set n 41; puts [subst -novariables $s]; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
        r"proc p {s} {set n 41; switch [subst $s] {default {}}; if {$n == 41} {puts same} else {puts diff}; puts $n}
p {[incr n]}
",
    ]);
}

/// `in` and `ni` stand on one level with `==` and `eq` (#3654).
#[test]
fn list_membership_keeps_its_precedence_3654() {
    let programs: Vec<String> = [
        "$a in $a >= 3",
        "$a ni $a < 3",
        "1 in 1 eq $a",
        "$a == 0 in 1",
        "\"\" == 010 == \"a\" in $a",
        "$a in 1 << 0",
    ]
    .iter()
    .flat_map(|condition| {
        [
            format!("proc p {{a}} {{if {{{condition}}} {{return y}}; return n}}"),
            format!("proc p {{a}} {{return [expr {{{condition}}}]}}"),
        ]
    })
    .map(|procedure| format!("{procedure}\nputs [catch {{p 0}} m]:$m\nputs [catch {{p 1}} m]:$m\n"))
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike_from("8.5", &programs);
}

/// `~` raises for a number that is no integer (#3655).
#[test]
fn a_double_complement_keeps_its_error_3655() {
    assert_alike(&[
        "proc p {} {set a 1.5; return [expr {+$a == ~(~$a)}]}\nputs [catch p]\n",
        "proc p {} {set a 5; return [expr {+$a == ~(~$a)}]}\nputs [catch p m]:$m\n",
        "proc p {a} {return [expr {~~$a}]}\nputs [catch {p 2.0}][catch {p 2} m]:$m\n",
    ]);
}

/// Arithmetic on a boolean word raises (#3682).
#[test]
fn arithmetic_on_a_boolean_word_keeps_its_error_3682() {
    let sums = [
        "+$b",
        "$b + 0",
        "$b * 1",
        "1 * $b",
        "$b - 0",
        "0 + $b",
        "$b / 1",
        "+true && $b",
        "+(true) ? $b : 2",
        "true * 1 == $b",
    ];
    let programs: Vec<String> = sums
        .iter()
        .map(|sum| {
            format!(
                "proc p {{}} {{set b true; return [expr {{{sum}}}]}}\n\
                 proc q {{x}} {{set b no; if {{$x}} {{set b $x}}; return [expr {{{sum}}}]}}\n\
                 proc r {{x}} {{set b [expr {{$x == 1}}]; return [expr {{{sum}}}]}}\n\
                 puts [catch p m]:$m\nputs [catch {{q 0}} m]:$m\nputs [catch {{q 1}} m]:$m[r 1]\n"
            )
        })
        .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// `&&`, `||` and `!!` give `0` or `1`, never the word they test (#3691).
#[test]
fn a_logical_operator_on_a_boolean_word_gives_a_number() {
    let mut programs: Vec<String> = Vec::new();
    for word in ["true", "yes", "on", "false", "no", "off", "tru", "Yes"] {
        for form in [
            "@ && 1",
            "1 && @",
            "@ || 0",
            "0 || @",
            "!!@",
            "!(!@)",
            "(@ && 1) + 1",
        ] {
            let form = form.replace('@', word);
            programs.push(format!(
                "proc p {{x}} {{return [expr {{{form}}}]}}\nputs [catch {{p a}} m]:$m\n\
                 proc q {{x}} {{set c [expr {{{form}}}]; append c $x; return $c}}\n\
                 puts [catch {{q a}} m]:$m\n"
            ));
        }
    }
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// A constant condition of an inner choice has the outer choice return its
/// grouped constant as written, so the condition stays a variable (#3678).
#[test]
fn a_known_inner_condition_leaves_the_other_result_converted_3678() {
    let programs: Vec<String> = [
        "$x ? (1e3) : $b ? 5 : \"a\"",
        "$x ? (0x10) : $b ? 5 : \"a\"",
        "$x ? $h : $b ? 5 : \"a\"",
        "$x ? (1e3) : $b > 2 ? 5 : 6",
        "$x ? ($b ? 5 : \"a\") : (1e3)",
        "$x ? (1e3) : $x ? (0x10) : $b ? 5 : 6",
        "$x ? 7 : $b ? 5 : 6",
        "1 + $b ? (0x1F) : (1e3) - $b ? (true) : (7)",
        "floor($b) ? (1e3) : (\"\") ? -(\"a\") : (\"a\")",
        "({}) ne $b ? 0x1F : 7 ^ 5 + $x ? ({a}) : ({})",
    ]
    .iter()
    .map(|choice| {
        format!(
            "proc p {{x h}} {{set b 5; set c [expr {{{choice}}}]; return <$c>}}\n\
             proc q {{x h}} {{set b 5; return [expr {{{choice}}}]}}\n\
             proc r {{}} {{set b 5; set x 1; set h 0x10; set c [expr {{{choice}}}]; return $c}}\n\
             puts [p 1 0x10][p 0 1e3]\nputs [q 1 0x10]:[q 0 1e3]:[r]\n"
        )
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// An expression that chooses between values and has a number in parentheses
/// is left as it is written: which results Tcl converts depends on all of it.
#[test]
fn a_choice_with_a_grouped_number_is_left_as_written_3691() {
    let mut choices: Vec<String> = Vec::new();
    for number in [
        "1e3", "\"1e3\"", "\"010\"", "\"0x1F\"", "{0x1F}", "\"\\$y\"",
    ] {
        for condition in ["0x1F", "1.5", "(1.50)", "$b"] {
            for other in ["$b > 1", "1 - 3", "$b", "7"] {
                choices.push(format!("$x ? {condition} ? ({number}) : {other} : (1.0)"));
                choices.push(format!(
                    "{condition} ? ( {number} ) : (({{}})) ? $b : {other}"
                ));
            }
        }
    }
    choices.push("$x ? 0x1F ? (7) : $b > 1 : 1e3".to_owned());
    choices.push("$x ? (7) : $h".to_owned());
    choices.push(
        "$x ? (1e3) : (\"#\") - $b - (1.50) ^ (\"1.0\") ? (-0.0) : ( 7 ) ? ((\"\\$y\")) : $x > $b"
            .to_owned(),
    );
    let programs: Vec<String> = choices
        .chunks(16)
        .map(|choices| {
            let mut program = String::new();
            for (i, choice) in choices.iter().enumerate() {
                use std::fmt::Write as _;
                writeln!(
                    program,
                    "proc p{i} {{x}} {{set b 7; set h 0x10; set c [expr {{{choice}}}]; append c z; return $c}}\n\
                     proc q{i} {{x}} {{set b 7; set h 0x10; return [expr {{{choice}}}]}}\n\
                     foreach x {{0 1}} {{puts [catch {{p{i} $x}} m]:$m; puts [catch {{q{i} $x}} m]:$m}}"
                )
                .unwrap();
            }
            program
        })
        .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// From 8.5, a grouped constant that is a result of a choice keeps its
/// spelling when the other result is computed (#3666).
#[test]
fn a_grouped_result_of_a_choice_keeps_its_spelling_3666() {
    let programs: Vec<String> = [
        "$a ? (5.) : $a == \"x\"",
        "$a ? (5.) : $a != \"x\"",
        "$a == \"y\" ? $a : (1.50)",
        "$a == \"1\" ? (0x10) : $a + 1",
        "$a == \"1\" ? (\"5.\") : -$a",
        "$a == \"1\" ? ({5.}) : $a == \"x\"",
        "$a ? ($b ? (5.) : $a == \"x\") : $a == \"y\"",
        "$a ? (5.) : $a + 0",
        "$a ? (5.) : +$a",
        "$a ? (5.) : -(-$a)",
        "$a ? (5.) : $a * 1",
        "$a ? (5.) : 1 + 1",
        "$a ? (5.) : !!$a",
        "$a ? (5.) : ($a eq $b) == 1",
        "1 ? (5.) : $a == \"x\"",
        "$a ? (5.) : $b == \"x\" ? 1 : 2",
        "$a ? 5. : $a == \"x\"",
        "$a ? {5.} : $a == \"x\"",
        "$a == \"1\" ? 5. : -$a",
        "$a == \"1\" ? $b : ($a == \"x\")",
        "!$a ? (5.) + 0 : !!$a",
        "!!$a ? $a * 1 : (\" 7 \")",
        "!!$a ? {1.50} : $a > 0 && 1 ? (1.50) : $a == \"x\"",
        "(1 ? (08) : 5.)",
        "0 ? $a : (\" 7 \")",
        "(0 ? $a : (\"abc\"))",
        "!$a ? 1 : (\"\\x35.\")",
    ]
    .iter()
    .map(|choice| {
        format!(
            "proc p {{a b}} {{return [expr {{{choice}}}]}}\n\
             proc q {{}} {{set a 1; set b 08; return [expr {{{choice}}}]}}\n\
             puts [catch {{p 1 2}} m]:$m\nputs [catch {{p 0 x}} m]:$m\nputs [catch q m]:$m\n"
        )
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// A procedure runs the commands in the text it evaluates or substitutes, so a
/// call may write any global.
#[test]
fn text_a_procedure_evaluates_writes_a_global_3667() {
    let evaluators = [
        "return [expr $c]",
        "return [expr \"$c\"]",
        "set d $c; return [expr $d]",
        "if $c {return 1}; return 0",
        "while $c {break}",
        "for {} $c {} {break}",
        "subst $c",
        "inner $c",
    ];
    let calls = [
        "q {[set ::lim 5]}",
        "set r [q {[incr ::lim]}]",
        "set t {[incr ::lim]}; q $t",
        "if {[q {[incr ::lim]}] eq \"1\"} {puts one}",
    ];
    let programs: Vec<String> = evaluators
        .iter()
        .flat_map(|body| {
            calls.iter().map(move |call| {
                format!(
                    "proc inner {{c}} {{expr $c}}\nproc q {{c}} {{{body}}}\nset lim 3\n{call}\n\
                     if {{$lim == 3}} {{puts still}} else {{puts changed}}\nputs $lim\n"
                )
            })
        })
        .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// A script in an expanded word or in a lambda that is built, and a global
/// named by an argument.
#[test]
fn a_procedure_reaches_a_global_its_argument_spells_3667() {
    assert_alike_from(
        "8.5",
        &[
            r#"proc q {c} {if {*}[list 1 $c]}
set lim 3
if {[q {set ::lim 5}] eq "1"} {puts one}
if {$lim == 3} {puts still} else {puts changed}
"#,
            r"proc q {c} {foreach {*}[list i 1 $c]}
set lim 3
q {incr ::lim}
puts $lim
",
            r"proc q {c} {apply [list {} $c ::]}
set lim 3
puts [q {set ::lim}]
set lim 9
puts $lim
",
            r"proc q {c} {apply {{c} {expr $c}} $c}
set lim 3
q {[set ::lim 5]}
if {$lim == 3} {puts still} else {puts changed}
",
            r"proc q {c} {expr $c}
proc p {} {
    set n 1
    q {[uplevel 1 {set n 1.5}]}
    set n [expr {$n + 1}]
    puts $n
}
p
",
            r"proc q {c} {expr $c}
proc p {} {
    set n 1
    q {[uplevel 1 {set n 010}]}
    puts [expr {$n + 0}]
}
p
",
        ],
    );
    assert_alike(&[
        r"proc q {c} {upvar #0 $c x; return $x}
set lim 3
puts [q lim]
set lim 9
puts $lim
",
        r"proc q {c} {uplevel #0 $c}
set lim 3
puts [q {set ::lim}]
set lim 9
puts $lim
",
    ]);
}

/// Arguments that hold no command leave the caller's globals as they were.
#[test]
fn a_plain_argument_of_an_evaluating_procedure_writes_nothing_3667() {
    let program = "proc add {a b} {return [expr $a + $b]}\nset n 5\nputs [add 1 2]\n\
                   if {$n == 5} {puts five} else {puts other}\n";
    for (series, tclsh) in tclshs_from("8.4") {
        let rewritten = rewrite_behaves_alike(program, series, &tclsh);
        assert!(!rewritten.contains("other"), "{series}: {rewritten}");
    }
}

/// A script the optimiser follows without its text in the document still reads
/// the frame, as does the procedure a command prefix names.
#[test]
fn a_followed_script_reads_the_frame_3668() {
    let programs: Vec<String> = [
        "set s {set k $n}; eval $s",
        "eval [list eval {set k $n}]",
        "set s {set k $n}; uplevel 0 $s",
        "lsort -command compare {2 1}",
    ]
    .iter()
    .map(|command| {
        format!(
            "proc compare {{a b}} {{uplevel 1 {{set k $n}}; return 0}}\n\
             proc p {{}} {{\n    set n 1\n    {command}\n    set n 9\n    puts $n\n}}\np\n"
        )
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// Only a rewrite takes text nobody has read for a command: a warning about the
/// caller's variables stays, wherever the call stands, and a read past the call
/// still reads the store before it.
#[test]
fn text_a_procedure_evaluates_hides_no_warning_3667() {
    let source = r#"proc run {} {set err [gets stdin]; if $err {puts x}}
proc a {} {set now 1; run}
proc b {} {set now 1; catch {run}}
proc c {} {set now 1; if {[run] eq ""} {}}
proc d {} {set now 1; puts [run]}
proc e {} {run; return $miss}
proc f {now} {puts $now; set now 2; run}
run
puts $undefined
proc g {v} {set n {}; if {$v} {set n k; set ::keys($n) [run]}; return $n}
proc h {v} {set l 1; foreach x [list [run] [expr {$l / 2}]] break; return $x$v}
proc i {} {set l 1; if {[run] eq ""} {puts $l}}
proc j {} {set l 1; run; puts $l; set l 2; run; run; puts $l}
proc k {} {set l 1; while {$l < 9} {run; incr l}}
"#;
    let reported: Vec<(u64, String)> = reports::diagnostics_at(source, "tcl8.6", &[])
        .into_iter()
        .filter(|(_, _, code)| code.starts_with("W2"))
        .map(|(line, _, code)| (line, code))
        .collect();
    let expected = [
        (2, "W211"),
        (3, "W211"),
        (4, "W211"),
        (5, "W211"),
        (6, "W210"),
        (7, "W220"),
        (9, "W210"),
    ];
    assert_eq!(
        reported,
        expected.map(|(line, code)| (line, code.to_owned()))
    );
}

/// The text that an applied lambda evaluates reads the frame that applies it.
#[test]
fn text_an_applied_lambda_evaluates_reads_the_frame_3684() {
    let programs: Vec<String> = [
        "expr $c",
        "if $c {}",
        "while $c break",
        "subst $c",
        "set q [expr $c]",
        "set d $c; expr $d",
        "catch {expr $c}",
        "q $c",
    ]
    .iter()
    .map(|body| {
        format!(
            "proc q {{c}} {{uplevel 1 [list expr $c]}}\nproc p {{}} {{\nset c 1\nset x 5\n\
             apply {{{{c}} {{{body}}}}} {{[uplevel 1 {{set ::seen $x}}]}}\nset x 6\n\
             puts $x$::seen\n}}\np\n"
        )
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike_from("8.5", &programs);
}

/// A call of a procedure that evaluates its argument changes no report on what
/// follows it.
#[test]
fn a_call_that_evaluates_its_argument_changes_no_report_3667() {
    let reports_after = |callee: &str, body: &str| {
        let source = format!("proc h {{c}} {{{callee}}}\nproc g {{x}} {{{body}}}\n");
        reports::diagnostics_at(&source, "tcl8.6", &[])
            .into_iter()
            .filter(|(line, ..)| *line == 2)
            .collect::<Vec<_>>()
    };
    for body in [
        "set o 1; h $x; return [expr $x + $o]",
        "set o 1; h $x; h $x; set r \"a[expr $o + 1]\"; return $r",
        "set o a; h $x; uplevel 1 $o",
        "set o a; h $x; return [expr {$x / $o}]",
        "set o a; h $x; h $x; foreach z $x {puts [expr {$x / $o}]}",
        "if {$x} {set o a; h $x} else {set o 2}; eval $o $x",
        "set o -novariables; h $x; return [subst $o $x]",
        "set o -novariables; h $x; h $x; subst -nocommands $o $x; puts done",
    ] {
        assert_eq!(
            reports_after("expr $c", body),
            reports_after("puts $c", body),
            "{body}"
        );
    }
}

/// What a nested `catch` or loop writes shows through an `eval` in a `catch`.
#[test]
fn an_eval_in_a_catch_shows_what_its_script_binds_3686() {
    let programs: Vec<String> = [
        "catch {eval {catch {error boo} n}}",
        "catch {eval {catch {error boo} n; list}}",
        "catch {eval {catch {set z 1} n}} m",
        "catch {eval {catch {error boo} m n}}",
        "catch {uplevel 0 {catch {error boo} n}}",
        "catch {eval {eval {catch {error boo} n}}}",
        "catch {foreach q 1 {eval {catch {error boo} n}}}",
        "catch {eval {foreach n {1 2} {}}}",
        "catch {eval {if 1 {foreach n {1 2} {}}}}",
    ]
    .iter()
    .map(|body| format!("proc p {{}} {{set n 3; {body}; puts [llength $n]$n}}\np\n"))
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// A lambda that a trace applies writes in the frame that fires the trace.
#[test]
fn a_lambda_that_a_trace_applies_writes_in_the_firing_frame_3670() {
    let up = "{apply {args {uplevel 1 {set x 9}}}}";
    let programs: Vec<String> = [
        &format!("trace add variable t write {up}; set t 1"),
        &format!("set t 1; trace add variable t read {up}; set q $t"),
        &format!("set t 1; trace add variable t unset {up}; unset t"),
        &format!("trace add execution nop leave {up}; nop"),
        &format!("trace add command nop rename {up}; rename nop nip"),
        "trace add variable t write [list apply {args {uplevel 1 {set x 9}}}]; set t 1",
        "trace add variable t write {apply {args {upvar 1 x v; set v 9}}}; set t 1",
        "trace add variable t write {apply {{m args} {upvar 1 $m v; set v 9}} x}; set t 1",
        "trace add variable t write [list apply {{m args} {uplevel 1 [list set $m 9]}} x]; set t 1",
    ]
    .iter()
    .map(|body| {
        format!(
            "proc nop {{}} {{}}\nproc main {{}} {{\nset x 5\n{body}\nputs $x\n\
             if {{$x == 5}} {{puts five}}\n}}\nmain\n"
        )
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike_from("8.5", &programs);
}

/// The element name and the command string that `trace` appends may name a
/// variable that the callback writes.
#[test]
fn a_word_that_trace_appends_names_a_written_variable_3672() {
    let programs: Vec<String> = [
        ("a b op", "$b", "trace add variable t write h; set t(x) 1"),
        (
            "k a b op",
            "$b",
            "trace add variable t write {h k}; set t(x) 1",
        ),
        (
            "k a b op",
            "$b",
            "trace add variable t write [list h k]; set t(x) 1",
        ),
        ("cmd op", "$cmd", "trace add execution x enter h; x"),
        ("a b op", "$a", "trace add variable x read h"),
    ]
    .iter()
    .map(|(formals, name, body)| {
        format!(
            "proc x {{}} {{}}\nproc h {{{formals}}} {{upvar 1 {name} v; set v 9}}\n\
             proc main {{}} {{\nset x 5\n{body}\nputs $x\n\
             if {{$x == 5}} {{puts five}}\n}}\nmain\n"
        )
    })
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike(&programs);
}

/// A trace may call a procedure that evaluates the text it is given.
#[test]
fn a_procedure_that_a_trace_calls_evaluates_text_3681() {
    let programs: Vec<String> = [
        "proc run {c a b op} {expr $c}",
        "proc run {c a b op} {if $c {}}",
        "proc run {c a b op} {subst $c}",
        "proc run {c a b op} {inner $c}; proc inner {c} {expr $c}",
        "interp alias {} run {} apply {{c a b op} {expr $c}}",
    ]
    .iter()
    .flat_map(|run| {
        [
            format!(
                "{run}\nset x 5\ntrace add variable ::t write {{run {{[set ::x 9]}}}}\n\
                 set ::t 1\nif {{$x == 5}} {{puts still}} else {{puts changed}}\n"
            ),
            format!(
                "{run}\nproc main {{}} {{\nset x 5\n\
                 trace add variable ::t write {{run {{[uplevel #1 {{set x 9}}]}}}}\n\
                 set ::t 1\nif {{$x == 5}} {{puts still}} else {{puts changed}}\n}}\nmain\n"
            ),
        ]
    })
    .chain([
        "set x 5\ntrace add variable t write {apply {{c a b op} {expr $c}} {[set ::x 9]}}\n\
         set t 1\nif {$x == 5} {puts still} else {puts changed}\n"
            .to_owned(),
    ])
    .collect();
    let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
    assert_alike_from("8.5", &programs);
}
