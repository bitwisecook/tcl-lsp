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

//! Which stored values T100 follows from `gets stdin` to an `eval`.
//!
//! tclsh 8.6 and 9.0 decide the answers: T100 is expected where a program that
//! reads `puts MARK` runs that line. A procedure nothing calls is judged as if
//! something did.

use std::process::Command;

/// The `line:column` of each T100 finding.
fn t100(source: &str, dialect: &str) -> Vec<String> {
    findings("T100", source, dialect)
}

/// The `line:column` of each finding with `code`.
fn findings(code: &str, source: &str, dialect: &str) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--json", "--dialect", dialect, "--source", source])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|item| item["code"] == code)
        .map(|item| format!("{}:{}", item["line"], item["column"]))
        .collect()
}

fn check(source: &str, expected: &[&str]) {
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        assert_eq!(t100(source, dialect), expected, "{dialect}\n{source}");
    }
}

/// One finding, on `line`. Its column depends on what the analysis proves.
fn check_line(source: &str, line: &str) {
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        let found = t100(source, dialect);
        let lines: Vec<_> = found.iter().filter_map(|at| at.split(':').next()).collect();
        assert_eq!(lines, [line], "{dialect}\n{source}");
    }
}

#[test]
fn issue_2823_writes_through_another_name_are_followed() {
    check(
        "proc p {} {\n set x clean\n upvar 0 x y\n set y [gets stdin]\n eval $x\n}\np\n",
        &["5:7"],
    );
    check(
        "proc p {} {\n global g\n set g clean\n set ::g [gets stdin]\n eval $g\n}\np\n",
        &["5:7"],
    );
    check("set x clean\nset ::x [gets stdin]\neval $x\n", &["3:6"]);
}

#[test]
fn a_global_holds_what_the_file_stores_in_it() {
    let readers = [
        ("proc p {} {\n eval $::n\n}\np\n", "3:7"),
        ("proc p {} {\n global n; eval $n\n}\np\n", "3:17"),
        ("proc p {} {\n set y $::n; eval $y\n}\np\n", "3:19"),
        ("namespace eval a {\n eval $::n\n}\n", "3:7"),
    ];
    for (reader, position) in readers {
        check(&format!("set ::n 5\n{reader}"), &[]);
        check(&format!("set ::n [gets stdin]\n{reader}"), &[position]);
    }
}

#[test]
fn a_global_stored_by_another_procedure_is_followed() {
    let reader = "proc p {} {\n fill; eval $::n\n}\n";
    for call in ["", "p\n"] {
        for (store, expected) in [
            ("set ::n 5", &[][..]),
            ("set ::n [gets stdin]", &["2:13"]),
            ("global n; set n [gets stdin]", &["2:13"]),
            ("set ::m [gets stdin]; set ::n $::m", &["2:13"]),
        ] {
            check(
                &format!("{reader}proc fill {{}} {{{store}}}\n{call}"),
                expected,
            );
        }
    }
    check(
        "proc fill {} {set ::n [gets stdin]}\nfill\neval $::n\n",
        &["3:6"],
    );
}

#[test]
fn a_global_written_indirectly_is_not_called_clean() {
    for write in [
        "uplevel #0 {set y [gets stdin]}",
        "if {[catch {set y [gets stdin]}]} {return}",
        "set x [gets stdin]; regexp {(.*)} $x - y",
        "set x [gets stdin]; scan $x %s y",
        "set x [gets stdin]; lassign $x y",
        "set x [gets stdin]; binary scan $x a* y",
    ] {
        let source = format!(
            "proc p {{}} {{\n fill; eval $::y\n}}\nproc fill {{}} {{global y; {write}}}\np\n"
        );
        assert!(!t100(&source, "tcl8.6").is_empty(), "{write}");
    }
}

#[test]
fn a_global_with_a_quoted_name_is_not_called_clean() {
    let source = |write: &str| {
        format!(
            "proc p {{}} {{\n fill; eval ${{::two words}}\n}}\nproc fill {{}} {{uplevel #0 {{{write}}}}}\np\n"
        )
    };
    for write in [
        "set {two words} [gets stdin]",
        "set \"two words\" [gets stdin]",
        "foreach {{two words}} [gets stdin] {}",
        "if {[catch {set {two words} [gets stdin]}]} return",
    ] {
        let found = t100(&source(write), "tcl8.6");
        let is_at_eval = matches!(&*found, [at] if at.starts_with("2:"));
        assert!(is_at_eval, "{write}: {found:?}");
    }
    check(&source("set two [gets stdin]; set words $two"), &[]);
    check(&source("set two [gets stdin]; regexp $two abc words"), &[]);
}

#[test]
fn input_passed_from_a_namespace_body_reaches_the_procedure() {
    check(
        "proc p y {\n eval $y\n}\nnamespace eval a {\n p [gets stdin]\n}\n",
        &["2:7"],
    );
}

#[test]
fn issue_2577_a_counting_loop_condition_is_clean() {
    check(
        "for {set i 10} {$i > 0} {incr i -1} {}\nfor {set i 0} {$i < 10} {incr i} {}\n",
        &[],
    );
}

#[test]
fn issue_2506_a_comparison_result_is_clean() {
    check(
        "proc p line {\n set trimmed [string trimleft $line]\n set is_empty [expr {$trimmed eq \"\"}]\n set is_comment [expr {!$is_empty && [string index $trimmed 0] eq \"#\"}]\n return [expr {!$is_empty && !$is_comment}]\n}\np [gets stdin]\n",
        &[],
    );
}

#[test]
fn issue_2427_an_early_caught_call_keeps_the_widget_source() {
    check(
        "proc read_input {} {\n set value [.user get]\n eval $value\n}\ncatch {read_input}\nentry .user\nread_input\n",
        &["3:7"],
    );
}

/// tclsh 8.4.20 to 9.1.0 run the input for each of these.
#[test]
fn issue_3473_a_write_nested_in_a_condition_or_value_is_followed() {
    for form in [
        "if {[gets stdin a] >= 0} {eval $a}",
        "while {[gets stdin a] >= 0} {eval $a}",
        "for {} {[gets stdin a] >= 0} {} {eval $a}",
        "while 1 {if {[gets stdin a] < 0} break; eval $a}",
        "set n [gets stdin a]; eval $a",
        "expr {[gets stdin a] >= 0}; eval $a",
        "if {[catch {gets stdin a}]} return; eval $a",
        "set r [catch {gets stdin a}]; eval $a",
        "gets stdin b; set r [append a $b]; eval $a",
    ] {
        for source in [
            format!("proc p {{}} {{\n{form}\n}}\np\n"),
            format!("\n{form}\n"),
        ] {
            check_line(&source, "2");
        }
    }
    for clean in [
        "while {[gets stdin a] >= 0} {set b 1; eval $b}",
        "while {[string length [set b 1]] < 3} {eval $b}",
    ] {
        check(&format!("\n{clean}\n"), &[]);
    }
}

/// tclsh 8.6 runs the input for each of these.
#[test]
fn issue_3474_matched_and_scanned_text_is_followed() {
    for form in [
        "regexp {.*} $a b",
        "regexp -- {(.*)} $a -> b",
        "regsub x $a {} b",
        "scan $a %s b",
        "binary scan $a a* b",
    ] {
        check_line(
            &format!("proc p {{}} {{\n gets stdin a\n {form}\n eval $b\n}}\np\n"),
            "4",
        );
    }
}

/// tclsh 8.4.20 to 9.1.0 run the input for each `eval` of a tainted reader.
#[test]
fn issue_3563_a_value_stored_by_another_procedure_is_followed() {
    for (store, read) in [
        ("global s; set s(a) [gets stdin]", "global s; eval $s(a)"),
        (
            "upvar #0 st s; set s(a) [gets stdin]",
            "upvar #0 st s; eval $s(a)",
        ),
        ("set ::s [gets stdin]", "global s; eval $s"),
        ("global s; set s [gets stdin]", "upvar #0 s z; eval $z"),
        ("global s; gets stdin s", "global s; eval $s"),
        (
            "global s; lappend s [gets stdin]",
            "global s; eval [lindex $s 0]",
        ),
        (
            "global s; array set s [list a [gets stdin]]",
            "global s; eval $s(a)",
        ),
        (
            "global s; set s(a) [gets stdin]",
            "global s; set k a; eval $s($k)",
        ),
        ("uplevel #0 {set s [gets stdin]}", "global s; eval $s"),
    ] {
        check_line(
            &format!("proc fill {{}} {{{store}}}\nproc use {{}} {{\n{read}\n}}\nfill\nuse\n"),
            "3",
        );
    }
    for (store, read) in [
        (
            "global s; set s(a) [gets stdin]; set s(b) list",
            "global s; eval $s(b)",
        ),
        (
            "global s; set s [gets stdin]; set s list",
            "global s; eval $s",
        ),
        (
            "global s; set s [gets stdin]",
            "global s; set s list; eval $s",
        ),
        ("set s [gets stdin]", "global s; eval $s"),
    ] {
        check(
            &format!("proc fill {{}} {{{store}}}\nproc use {{}} {{\n{read}\n}}\nfill\nuse\n"),
            &[],
        );
    }
}

#[test]
fn issue_3563_a_value_stored_in_a_namespace_variable_is_followed() {
    let source = |reader: &str| {
        format!(
            "namespace eval n {{variable code list}}\nnamespace eval m {{variable code list}}\nproc n::fill {{}} {{variable code; set code [gets stdin]}}\nproc {reader}::use {{}} {{\nvariable code; eval $code\n}}\nn::fill\n{reader}::use\n"
        )
    };
    check_line(&source("n"), "5");
    check(&source("m"), &[]);
}

/// A write to one element, or to those of one kind, leaves the others as they
/// were for the next procedure.
#[test]
fn issue_3563_elements_of_a_shared_array_are_apart() {
    let source = |write: &str| {
        format!(
            "proc fill {{k}} {{\nupvar #0 st s; set l [gets stdin]; {write}\n}}\nproc use {{}} {{\nupvar #0 st s; eval list $s(ok)\n}}\nfill a\nuse\n"
        )
    };
    for write in [
        "append s(a) $l",
        "lappend s(a) $l; array set s {b 1}",
        "set s(msg,$k) $l",
        "regexp {.*} $l s(a)",
    ] {
        check(&source(write), &[]);
    }
    for write in [
        "set s($k) $l",
        "set s(o$k) $l",
        "array set s $l",
        "append s(ok) $l",
    ] {
        check_line(&source(write), "5");
    }
}

/// The array of a run-time name, as the `http` package keeps its state.
#[test]
fn issue_3563_a_value_stored_in_the_array_of_a_token_is_followed() {
    let source = |element: &str| {
        format!(
            "proc fill t {{\nupvar #0 $t state; set state(body) [gets stdin]; set state(ok) list\n}}\nproc use t {{\nupvar #0 $t state; eval $state({element})\n}}\nfill A\nuse A\n"
        )
    };
    check_line(&source("body"), "5");
    check(&source("ok"), &[]);
}

/// The stored text is only what the pattern or the format lets through.
#[test]
fn issue_3474_a_number_or_an_offset_is_clean() {
    for form in [
        "scan $a %d b",
        "regexp -indices {.*} $a b",
        "binary scan $a c b",
        "regexp {^\\d+$} $a b",
        "regsub x abc $a c; set b [string length $c]",
    ] {
        check(
            &format!("proc p {{}} {{\n gets stdin a\n set b 1\n {form}\n eval list $b\n}}\np\n"),
            &[],
        );
    }
}

/// A write in one word leaves the taint of the others alone.
#[test]
fn issue_3533_a_write_beside_a_tainted_word_is_clean() {
    let source = |form: &str| {
        format!("proc g args {{}}\nproc p {{}} {{\n set d [gets stdin]; set n 0\n {form}\n}}\np\n")
    };
    for clean in [
        "g $d [incr n 64]; eval list $n",
        "g $d [incr n 64]; puts [expr {$n + 1}]",
        "g [set n 1] $d; eval list $n",
        "set l [list $d [incr n]]; eval list $n",
        "lappend l $d [incr n]; eval list $n",
        "set r [string length [set n 1]]; eval list $n",
    ] {
        check(&source(clean), &[]);
    }
    for tainted in [
        "g $d [incr n 64]; eval $d",
        "g $d [set n $d]; eval $n",
        "set l [list $d [incr n]]; eval [lindex $l 0]",
    ] {
        check_line(&source(tainted), "4");
    }
}

/// #3584: a write that keeps the old value keeps its taint, on each branch.
#[test]
fn an_append_on_every_branch_keeps_the_taint() {
    for (form, tainted) in [
        ("if {[pid]} {append b { }} else {append b { }}", true),
        (
            "switch -- [pid] {1 {append b { }} default {append b { }}}",
            true,
        ),
        ("switch -- [pid] {1 {set b 1} default {set b 2}}", false),
    ] {
        let source = format!("proc p b {{\n {form}\n eval list $b; eval $b\n}}\np [gets stdin]\n");
        assert_eq!(!t100(&source, "tcl8.6").is_empty(), tainted, "{source}");
    }
}

/// A program whose `p` passes its tainted variable to `q` by name on line 4.
fn by_name(body: &str, call: &str, variable: &str) -> String {
    format!(
        "proc q {{v}} {{upvar 1 $v x; {body}}}\nproc p {{}} {{\n set {variable} [gets stdin]\n \
         {call}\n eval ${variable}\n}}\np\n"
    )
}

#[test]
fn issue_3629_a_variable_passed_by_name_keeps_its_taint() {
    let calls = [
        "q NAME",
        "set r [q NAME]",
        "puts [q NAME]",
        "if 1 {q NAME}",
        "set r [catch {q NAME}]",
        "catch {q NAME}",
        "set r [if 1 {q NAME}]",
        "if {[q NAME] > 1} {puts 1}",
        "foreach i [q NAME] {puts 1}",
        "switch [q NAME] {1 {puts 1}}",
    ];
    for call in calls {
        for name in ["a", "a(j)"] {
            check_line(&by_name("list 1", &call.replace("NAME", name), name), "5");
        }
    }
}

#[test]
fn issue_3629_a_procedure_that_may_keep_the_value_keeps_the_taint() {
    let bodies = [
        "if {[pid]} {set x list}",
        "if {[pid]} return; set x list",
        "append x { }",
        "set y $x; set x $y",
        "set x [gets stdin]",
        "catch {foo; set x list}",
        "catch {set x [foo]}",
        "switch $v {b {set x list}}",
        "regexp {.} $v x",
        "if {[regexp {.} $v x]} {puts 1}",
        "while {[pid] < 3} {set x list}",
    ];
    for body in bodies {
        check_line(&by_name(body, "q a", "a"), "5");
    }
    for call in ["catch {q a}", "set r [if {[pid]} {q a}]"] {
        check_line(&by_name("set x list", call, "a"), "5");
    }
    let unread = [
        "proc q {} {upvar 1 a x; list 1}\nproc p {} {\n set a [gets stdin]; q; eval $a\n}\np\n",
        "proc q {n v} {upvar $n $v x; set x list}\nproc p {} {\n set a [gets stdin]; q 1 a; eval $a\n}\np\n",
        "proc q {v {w a}} {upvar 1 $w x; set x list}\nproc p {} {\n set a [gets stdin]; q b; eval $a\n}\np\n",
    ];
    for source in unread {
        check_line(source, "3");
    }
}

#[test]
fn issue_3629_a_procedure_that_overwrites_the_value_ends_the_taint() {
    let bodies = [
        "set x list",
        "if {[pid]} {set x 1} else {set x list}",
        "if {[pid]} {error no}; set x list",
        "if {[pid]} {return -code error no}; set x list",
        "unset x; set x list",
        "if {[pid]} {q x}; set x list",
    ];
    for body in bodies {
        check(&by_name(body, "q a", "a"), &[]);
    }
    for call in ["set r [q a]", "if {[q a] eq {}} {puts 1}", "q a; q a"] {
        check(&by_name("set x list", call, "a"), &[]);
    }
}

#[test]
fn a_procedure_stores_taint_in_the_variable_it_is_named() {
    for (procedure, call) in [
        ("proc q v {upvar 1 $v x; gets stdin x}", "q a"),
        ("proc q {v s} {upvar 1 $v x; set x $s}", "q a $t"),
        ("proc q {v w} {upvar 1 $v x $w y; set y $x}", "q t a"),
        (
            "proc r v {upvar 1 $v z; gets stdin z}; proc q v {upvar 1 $v x; r x}",
            "q a",
        ),
    ] {
        let source = format!(
            "{procedure}\nproc p {{}} {{\n set t [gets stdin]; set a list\n {call}\n eval $a\n}}\np\n"
        );
        check_line(&source, "5");
    }
    let elements = "proc q v {upvar 1 $v x; set x(k) [gets stdin]; set x(j) list}\nproc p {} {\n q a\n eval $a(KEY)\n}\np\n";
    check_line(&elements.replace("KEY", "k"), "4");
    check(&elements.replace("KEY", "j"), &[]);
}

/// A word in braces is its own text, so `regexp` reads no option after it.
#[test]
fn a_pattern_in_braces_ends_the_options() {
    let t102 = |source: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args(["diag", "--json", "--source", source])
            .output()
            .expect("run tcl diag");
        String::from_utf8_lossy(&output.stdout).contains("\"T102\"")
    };
    assert!(!t102("set t [gets stdin]\nregexp {[a-z]+} $t\n"));
    assert!(!t102("set t [gets stdin]\nregsub -all {$x} $t {} u\n"));
    assert!(t102("set t [gets stdin]\nregexp $t abc\n"));
    assert!(t102("set t [gets stdin]\nregexp {-nocase} $t abc\n"));
}

/// `argv` there is the caller's variable, not the arguments of the program.
#[test]
fn a_local_named_like_a_special_variable_is_the_callers() {
    let source = "proc q v {\n upvar 1 $v argv\n set argv [lrange $argv 1 end]\n}\nproc p args {\n q args\n eval $args\n}\np\n";
    check(source, &[]);
}

/// An operand is judged by its own element, not by what another element holds.
#[test]
fn an_operand_is_not_blamed_for_another_element() {
    let source = "proc w {t k} {\n upvar #0 $t state\n set state($k) [gets stdin]\n}\nproc r t {\n upvar #0 $t state\n if {$state(size) > 2} {puts big}\n}\nw a b\nr a\n";
    check(source, &[]);
    check_line(&source.replace("($k)", "(size)"), "7");
}

#[test]
fn a_copy_of_a_shared_element_keeps_its_taint() {
    let source = "proc w t {\n upvar #0 $t state\n set state(head) [gets stdin]\n}\nproc c t {\n upvar #0 $t state\n set state(code) [lindex $state(head) 0]\n}\nproc r t {\n upvar #0 $t state\n if {$state(code) > 2} {puts big}\n set y $state(head)\n eval $y\n}\nw a\nc a\nr a\n";
    let found = t100(source, "tcl8.6");
    let lines: Vec<_> = found.iter().filter_map(|at| at.split(':').next()).collect();
    assert_eq!(lines, ["11", "13"]);
}

/// With a variable to fill, `gets` returns how many characters it read.
#[test]
fn the_count_gets_returns_is_clean() {
    check("set n [gets stdin a]\nif {$n < 2} {puts short}\n", &[]);
    check(
        "while {[gets stdin a] >= 0} {\n puts -nonewline {}\n}\n",
        &[],
    );
    check("set n [gets stdin a]\neval $a\n", &["2:6"]);
    check_line("set n [gets stdin]\nif {$n < 2} {puts short}\n", "2");
}

/// The input may still reach an `eval` as a number, but no coercion misreads
/// what an expression computed.
#[test]
fn a_computed_number_is_not_misread() {
    let source = "set t [gets stdin]\nset n [expr {$t + 1}]\nif {$n > 2} {puts big}\n";
    check_line(source, "2");
    check(
        "set t [gets stdin]\nset b [expr {[string length $t] > 2}]\nif {$b} {puts big}\n",
        &[],
    );
}

#[test]
fn the_name_of_a_channel_is_clean() {
    let source = "set f [open [gets stdin]]\nset g $f\neval $g\n";
    let found = t100(source, "tcl8.6");
    assert!(found.iter().all(|at| at.starts_with("1:")), "{found:?}");
}

/// Two elements with computed keys that end differently are never the same.
#[test]
fn an_element_with_a_computed_key_is_judged_by_how_it_ends() {
    let source = "proc p t {\n set d($t,size) 1\n set d($t,line) [gets stdin]\n if {$d($t,size) > 2} {puts big}\n}\np a\n";
    check(source, &[]);
    check_line(&source.replace("$d($t,size)", "$d($t,line)"), "4");
}

/// tclsh 8.4.20 to 9.1.0 run the input in each warned case and print `clean`
/// in each quiet one.
#[test]
fn issue_3095_the_later_of_two_writes_in_one_command_wins() {
    let program =
        |body: &str, read: &str| format!("proc p {{}} {{\n{body}\n eval ${read}\n}}\np\n");
    let tainted = "[set a [gets stdin]]";
    let clean = "[set a {puts clean}]";
    check(&program(&format!(" list {tainted} {clean}"), "a"), &[]);
    check_line(&program(&format!(" list {clean} {tainted}"), "a"), "3");
    let linked = |words: &str| program(&format!(" upvar 0 x a; list {words}"), "x");
    check(&linked(&format!("{tainted} {clean}")), &[]);
    check_line(&linked(&format!("{clean} {tainted}")), "3");
    check_line(&linked(&format!("{tainted} [upvar 0 y a]")), "3");
}

/// The peer chooses its address, whichever way the channel came here.
#[test]
fn the_name_of_a_peer_is_input() {
    for command in ["fconfigure", "chan configure"] {
        let source = |option: &str| {
            format!(
                "proc p s {{\n set a [{command} $s {option}]\n eval $a\n}}\nproc q s {{p $s}}\n"
            )
        };
        check_line(&source("-peername"), "3");
        assert!(t100(&source("-sockname"), "tcl8.6").is_empty(), "{command}");
        assert!(
            t100(&source("-peername idle"), "tcl8.6").is_empty(),
            "{command}"
        );
    }
}

/// What the interpreter stores in a global comes with the link to it.
#[test]
fn a_procedure_that_links_the_environment_reads_input() {
    let program = |body: &str| format!("proc p {{}} {{\n{body}\n eval $x\n}}\np\n");
    for body in [
        " global env; set x $env(A)",
        " global env; if {[info exists env(A)]} {set x $env(A)}",
        " global env; array set u [split $env(A) :]; set x $u(b)",
        " global env; regexp {b(.*)} $env(A) all x",
        " set x $::env(A)",
        " upvar #0 env e; set x $e(A)",
        " global argv; set x [lindex $argv 0]",
        " global argv; other; set x $argv",
        " upvar #0 argv x",
    ] {
        check_line(&program(body), "3");
    }
    for body in [
        " global env; set env(A) list; set x $env(A)",
        " set env(A) list; set x $env(A)",
        " global tcl_version; set x $tcl_version",
    ] {
        check(&program(body), &[]);
    }
    let own = "namespace eval n {\n variable env; set env(A) list\n proc p {} {variable env; eval $env(A)}\n}\nn::p\n";
    check(own, &[]);
}

/// A procedure reads no more of a shared array than the elements it names.
#[test]
fn a_shared_element_with_a_computed_key_is_judged_by_its_ends() {
    let program = |stored: &str, read: &str| {
        format!(
            "proc fill t {{\n variable data; set data({stored}) [gets stdin]\n}}\n\
             proc p t {{\n variable data; {read}\n}}\nfill 1\np 1\n"
        )
    };
    for (stored, read) in [
        ("$t,buffer", "eval $data($t,command)"),
        ("buffer,$t", "eval $data(command,$t)"),
        ("buffer", "eval $data($t,command)"),
        ("$t,buffer", "eval $data(command)"),
    ] {
        check(&program(stored, read), &[]);
    }
    for (stored, read) in [
        ("$t,buffer", "eval $data($t,buffer)"),
        ("$t,buffer", "eval $data($t)"),
        (
            "$t,buffer",
            "eval $data($t,command)\n eval $data($t,buffer)",
        ),
        ("buffer", "eval $data(${t}er)"),
        ("$t", "eval $data($t,command)"),
        ("$t,buffer", "eval [array get data]"),
        // Named in another way too, the array may be read whole.
        ("$t,buffer", "upvar 0 data d; eval $data($t,command)"),
    ] {
        let source = program(stored, read);
        assert!(!t100(&source, "tcl8.6").is_empty(), "{source}");
    }
}

/// `scan` without variables returns what it converts.
#[test]
fn a_scan_that_converts_to_numbers_is_clean() {
    let program = |format: &str| format!("set x [scan [gets stdin] {format}]\neval $x\n");
    for format in ["%x", "{%d %x}", "{%2d:%2d}", "%f", "%*s%d"] {
        check(&program(format), &[]);
    }
    for format in ["%s", "{%d %s}", "{%[a-z ]}", "$format"] {
        check_line(&program(format), "2");
    }
}

#[test]
fn a_text_that_is_replaced_whole_is_clean() {
    check("regsub -all . $argv0 { } blank\neval $blank\n", &[]);
    check_line("regsub -all b $argv0 { } blank\neval $blank\n", "2");
}

#[test]
fn a_script_does_not_read_what_it_stores_later() {
    check("eval $v\nset v [gets stdin]\neval $v\n", &["3:6"]);
    // The callback runs while the script waits.
    check_line(
        "proc cb {} {set ::data [gets stdin]; set ::done 1}\nafter 0 cb\nvwait done\neval $data\n",
        "4",
    );
}

#[test]
fn issue_3688_a_script_reads_what_a_procedure_left_by_name() {
    let program = |body: &str| {
        format!("proc q {{n}} {{upvar 1 $n v; {body}}}\nset a [gets stdin]\nq a\neval $a\n")
    };
    check(&program("set v list"), &[]);
    for body in [
        "if {[pid]} {set v list}",
        "append v x",
        "set v [gets stdin]",
    ] {
        check_line(&program(body), "4");
    }
    // Another procedure stores it too.
    let stored = program("set v list; r") + "proc r {} {set ::a [gets stdin]}\n";
    check_line(&stored, "4");
}

#[test]
fn issue_3736_text_in_braces_is_no_input() {
    let start = "set f [open x]\n\
        proc id {s} {return $s}\n\
        proc trimmed {s} {set r [string trim $s]; lappend r b; return $r}\n\
        proc store {n s} {upvar 1 $n v; set v [string trim $s]; return}\n\
        proc substituted {s} {return [subst $s]}\n\
        proc run {s} {return [string trim [uplevel 1 $s]]}\n\
        proc outer {s} {return [string trim [inner $s]]}\n\
        proc inner {s} {return [uplevel 2 $s]}\n\
        proc given {c s} {return [$c $s]}\n\
        proc computed {s} {return [expr $s]}\n\
        proc run_into {n s} {upvar 1 $n v; set v [uplevel 1 $s]; return}\n";
    let line = (start.lines().count() + 2).to_string();
    let program = |command: &str| format!("{start}{command}\nexec -- $q\n");
    for text in [
        "set q [string tolower {puts [read $f]}]",
        "set q [string tolower [string trim {puts [read $f]}]]",
        "set q [list a {puts [read $f]}]",
        "set d [read $f]; lappend q {puts $d}",
        "append q {puts [read $f]}",
        "regsub a b {[read $f]} q",
        "lassign {[read $f] b} q",
        "variable q {puts [read $f]}",
        "set q [id {puts [read $f]}]",
        "set q [trimmed {puts [read $f]}]",
        "store q {puts [read $f]}",
    ] {
        assert_eq!(t100(&program(text), "tcl8.6"), [""; 0], "{text}");
    }
    for code in [
        "set q [string tolower [read $f]]",
        "set q [string tolower \"puts [read $f]\"]",
        "set q [list {a [read $f]} [read $f]]",
        "set q [subst {puts [read $f]}]",
        "set q [expr {[read $f]}]",
        "set q [if 1 {string tolower [read $f]}]",
        "set q [namespace eval :: {string tolower [read $f]}]",
        "set q [apply {f {string tolower [read $f]}} $f]",
        "set q [switch a a {string tolower [read $f]}]",
        "set q [coroutine c eval {string tolower [read $f]}]",
        "set q [unknown_here {string tolower [read $f]}]",
        "set q [id [read $f]]",
        "store q [read $f]",
        "set q [substituted {puts [read $::f]}]",
        "set q [run {string tolower [read $f]}]",
        "set q [outer {string tolower [read $f]}]",
        "set q [given eval {string tolower [read $::f]}]",
        "set q [computed {[read $::f]}]",
        "run_into q {string tolower [read $f]}",
    ] {
        let found = t100(&program(code), "tcl8.6");
        let at_exec = |at: &String| at.split(':').next() == Some(&line);
        assert!(found.iter().any(at_exec), "{code}: {found:?}");
    }
}

#[test]
fn issue_3736_an_imported_command_takes_text_in_a_test() {
    let program = |command: &str| {
        format!(
            "package require tcltest\nnamespace import ::tcltest::*\n\
             set p [{command}]\ntest e r -body {{\n exec tclsh $p\n}} -result {{}}\n"
        )
    };
    check(&program("makeFile {puts [read stdin]} cat"), &[]);
    check_line(&program("makeFile [read stdin] cat"), "5");
}

#[test]
fn issue_3736_a_script_keeps_what_it_held_across_a_call() {
    let import = "package require tcltest\nnamespace import ::tcltest::*\n";
    let tests = "test a s -setup {\n set d x\n} -body {\n $d get\n} -cleanup {\n $d close\n} \
                 -result {}\ntest b s -body {\n set d [read stdin]\n} -result {}\n";
    check(&format!("{import}{tests}"), &[]);
    check("set d a\nother\n$d close\nset d [read stdin]\n", &[]);
    for later in [
        "set d(x) [read stdin]",
        "array set d [read stdin]",
        "set d([pid]) [read stdin]",
    ] {
        check(&format!("set d(x) b\nother\neval $d(x)\n{later}\n"), &[]);
    }
    for (source, line) in [
        ("set d [read stdin]\nother\nother\neval $d\n", "4"),
        (
            "set d a\nif {[pid]} {set d [read stdin]}\nset r [other]\neval $d\n",
            "4",
        ),
        ("while 1 {\n other\n eval $d\n set d [read stdin]\n}\n", "3"),
        ("set d(x) [read stdin]\nother\neval $d(x)\n", "3"),
        ("array set d [read stdin]\nother\neval $d(x)\n", "3"),
        (
            "set d(x) b\nset d([pid]) [read stdin]\nother\neval $d(x)\n",
            "4",
        ),
        (
            "upvar #0 d e\nset e(x) [read stdin]\nother\neval $d(x)\n",
            "4",
        ),
        ("upvar #0 d e\nset e [read stdin]\nother\neval $d\n", "4"),
        (
            "proc p {} {set ::d [read stdin]}\nset d a\np\neval $d\nset d [read stdin]\n",
            "4",
        ),
    ] {
        check_line(source, line);
    }
    let by_a_procedure = "proc p {} {set ::d(x) [read stdin]}\nset d(x) a\np\neval $d(x)\n\
                          set d(x) [read stdin]\n";
    assert!(!t100(by_a_procedure, "tcl8.6").is_empty());
}

#[test]
fn issue_3736_a_script_for_another_interpreter_reads_its_own_variable() {
    let lines = |command: &str| {
        let source = format!("set x [read stdin]\nset i [interp create]\n{command}\n");
        let found = findings("T105", &source, "tcl8.6");
        let lines = found.iter().filter_map(|at| at.split(':').next());
        lines.map(str::to_owned).collect::<Vec<_>>()
    };
    for command in [
        "interp eval $i {puts $x}",
        "interp eval $i puts {$x}",
        "set r [interp eval $i {puts $x}]",
        "interp eval child {proc readX {} {global x; return $x}}",
        "console eval {puts $x}",
    ] {
        assert_eq!(lines(command), [""; 0], "{command}");
    }
    for command in [
        "interp eval $i \"puts $x\"",
        "interp eval $i puts $x",
        "interp eval $i {puts $x} $x",
        "interp eval {} {eval $x}",
        "console eval $x",
    ] {
        assert_eq!(lines(command), ["3"], "{command}");
    }
}

#[test]
fn issue_3736_input_given_to_another_interpreter_is_followed() {
    let lines = |script: &str| {
        let source = format!("set x [gets stdin]\n{script}\n");
        let found = findings("T105", &source, "tcl8.6");
        let lines = found.iter().filter_map(|at| at.split(':').next());
        lines.map(str::to_owned).collect::<Vec<_>>()
    };
    let run = "interp eval $i {eval $x}";
    for script in [
        format!("interp eval $i [list set x $x]\n{run}"),
        format!("$i eval [list set x $x]\n{run}"),
        format!("interp eval $i [list set ::x $x]\n{run}"),
        format!("interp eval $i {{set x [gets stdin]}}\n{run}"),
        format!("interp eval $i {{gets stdin x}}\n{run}"),
        format!("interp eval $i [list set y $x]\ninterp eval $i {{set x $y}}\n{run}"),
        format!("set r [interp eval $i [list set x $x]]\n{run}"),
    ] {
        let last = script.lines().count() + 1;
        assert!(lines(&script).contains(&last.to_string()), "{script}");
    }
    for script in [
        "interp eval $i {set x [gets stdin]; eval $x}",
        "set z [interp eval {} {eval $x}]",
        "set z [interp eval \"\" {eval $x}]",
    ] {
        assert_eq!(lines(script), ["2"], "{script}");
    }
    for script in [
        format!("interp eval $i [list set y $x]\n{run}"),
        format!("interp eval $i {{set x 1}}\n{run}"),
        format!("interp eval $i {{set y [gets stdin]}}\n{run}"),
        format!("puts [list set x $x]\n{run}"),
    ] {
        assert_eq!(lines(&script), [""; 0], "{script}");
    }
}

/// Ending a trace says nothing of where a variable's value comes from (#2577).
#[test]
fn issue_2577_the_end_of_a_trace_taints_nothing() {
    let loops = "proc test {} {\n\
                 for {set i 0} {$i < 10} {incr i} { }\n\
                 for {set i 10} {$i > 0} {incr i} { }\n}";
    for body in [
        "set vinfo [lindex [trace info variable [lindex $args 0]] 0 1]\n\
         trace remove variable [lindex $args 0] read [list {*}$vinfo]\n return {}",
        "lassign $args n c; trace remove variable $n read $c",
        "lassign $args n c; trace remove variable $n {*}$c",
        "trace remove variable {*}$args",
        "lassign $args n c; ::trace rem var $n read $c",
        "trace remove variable i read cb",
    ] {
        check(&format!("proc test2 {{args}} {{\n{body}\n}}\n{loops}"), &[]);
    }
    let legacy = format!("proc test2 {{n c}} {{\ntrace vdelete $n r $c\n}}\n{loops}");
    assert!(t100(&legacy, "tcl8.6").is_empty(), "{legacy}");
}

/// A trace that is set may still write input, also where another one ends.
#[test]
fn issue_2577_a_trace_that_is_set_still_taints() {
    for body in [
        "trace add variable $n read cb",
        "trace add variable $n {*}$c",
        "trace variable $n r cb",
        "trace add variable i read cb",
        "trace remove variable $n read cb; trace add variable $n read cb",
        "trace remove variable i read cb; trace add variable i read cb",
    ] {
        let source = format!(
            "proc cb args {{upvar #0 i i; gets stdin i}}\n\
             proc watch {{n c}} {{{body}}}\n\
             set i 1\nwatch i {{read cb}}\nif $i {{puts a}}"
        );
        assert!(!t100(&source, "tcl8.6").is_empty(), "{body}");
    }
}

/// Each level of `[catch {…}]` once doubled the time: 24 took hours (#3773).
#[test]
fn issue_3773_nested_catches_are_read_once() {
    let nest = |word: &str, level: usize| format!("set r{level} [catch {{{word}}} m{level}]");
    let deep = |script: &str| (0..24).fold(script.to_owned(), |word, level| nest(&word, level));
    let clean = deep("set x 1");
    check(&format!("{clean}\neval $x"), &[]);
    check(&format!("proc p {{}} {{\n{clean}\neval $x\n}}\np"), &[]);
    let input = deep("set x [gets stdin]");
    check_line(&format!("{input}\neval $x"), "2");
    check_line(&format!("proc p {{}} {{\n{input}\neval $x\n}}\np"), "3");
}

/// What the body of a `catch` stores is what the script reads next.
#[test]
fn issue_3773_a_catch_reads_what_its_body_did() {
    for script in [
        "set r [catch {set a [set b [gets stdin]]} m]\neval $b",
        "set r [catch {set a [set b [gets stdin]]} m]\neval $a",
        "if {[catch {set a [set b [gets stdin]]}]} {}\neval $b",
        "set r [catch {set b [gets stdin]; set a [set b 1]} m]\neval $b",
    ] {
        check_line(script, "2");
    }
    for script in [
        "set r [catch {set a [set b 1]} m]\neval $b",
        "set r [catch {set m [set b [gets stdin]]; list a} m]\neval $m",
    ] {
        check(script, &[]);
    }
}

/// `makeFile` takes its text as it stands, by its imported name too (#3771).
#[test]
fn issue_3771_text_for_an_imported_command_is_no_input() {
    let import = "package require tcltest\nnamespace import ::tcltest::*\n";
    let read = "proc g {} {\nglobal p\nexec tclsh $p\n}\ng";
    for (text, lines) in [("{puts [read stdin]}", &[][..]), ("[read stdin]", &["6"])] {
        for command in ["makeFile", "tcltest::makeFile"] {
            let source = format!("{import}set p [{command} {text} cat]\n{read}");
            let found = t100(&source, "tcl8.6");
            let found: Vec<_> = found.iter().filter_map(|at| at.split(':').next()).collect();
            assert_eq!(found, lines, "{source}");
        }
    }
    let local = "proc g {} {\nset p [makeFile {puts [read stdin]} cat]\nexec tclsh $p\n}\ng";
    check(&format!("{import}{local}"), &[]);
    let own = "proc makeFile {text name} {uplevel #0 set x $text}\n";
    let source = format!("{own}set p [makeFile {{[read stdin]}} cat]\n{read}");
    check_line(&source, "1");
}

/// A `namespace eval` that runs once does not hold yet what it stores later.
#[test]
fn issue_3771_a_namespace_script_does_not_read_what_it_stores_later() {
    let body = "set d a\nother\n$d close\nset d [read stdin]";
    for source in [
        format!("namespace eval n {{\n{body}\n}}"),
        format!("namespace eval n {{\nnamespace eval m {{\n{body}\n}}\n}}"),
        format!(
            "if {{$tcl_platform(platform) eq {{unix}}}} {{\nnamespace eval n {{\n{body}\n}}\n}}"
        ),
    ] {
        check(&source, &[]);
    }
    let body = "variable d\nother\n$d close\nset d [read stdin]";
    for (source, line) in [
        (
            format!("foreach i {{1 2}} {{\nnamespace eval n {{\n{body}\n}}\n}}"),
            "5",
        ),
        (
            format!("proc p {{}} {{\nnamespace eval n {{\n{body}\n}}\n}}\np\np"),
            "5",
        ),
        (
            format!("namespace eval n {{set d [read stdin]}}\nnamespace eval n {{\n{body}\n}}"),
            "5",
        ),
        (
            format!("proc n::p {{}} {{variable d; gets stdin d}}\nnamespace eval n {{\n{body}\n}}"),
            "5",
        ),
        (
            format!("set n::d [read stdin]\nnamespace eval n {{\n{body}\n}}"),
            "5",
        ),
    ] {
        check_line(&source, line);
    }
    let looped =
        "namespace eval n {\nset d a\nwhile 1 {\nother\n$d close\nset d [read stdin]\n}\n}";
    check_line(looped, "5");
}

/// An element is reported under its own name, and not as its array too.
#[test]
fn issue_3740_an_element_is_reported_once() {
    let source = |sink: &str| {
        format!("proc p {{}} {{set ::d(x) [read stdin]}}\nset d(x) a\nset d(y) b\np\n{sink}")
    };
    for sink in [
        "eval $d(x)",
        "eval \"a $d(x)\"",
        "exec $d(x)",
        "eval $d($i)",
        "eval [array get d]",
    ] {
        let found = t100(&source(sink), "tcl8.6");
        let elements = !sink.contains("$i") && !sink.contains("array");
        assert!(!found.is_empty(), "{sink}");
        assert!(!elements || found.len() == 1, "{sink}: {found:?}");
    }
}

/// A trace on a computed name reaches the locals of other procedures only by a
/// name they hand out.
#[test]
fn issue_3780_a_trace_elsewhere_taints_no_private_local() {
    let watch = "proc watch {n} {trace add variable $n write note}\n\
                 proc note args {puts changed}\n";
    for body in [
        "for {set i 0} {$i < 10} {incr i} {puts $i}",
        "set i [llength $args]\nif {$i > 1} {puts many}",
        "foreach i {1 2} {if $i {puts yes}}",
    ] {
        check(
            &format!("{watch}proc test args {{\n{body}\n}}\nset x 1\nwatch x\ntest"),
            &[],
        );
    }
}

#[test]
fn issue_3780_a_trace_reaches_a_name_that_is_handed_out() {
    let watch = "proc watch {n} {upvar 1 $n $n; trace add variable $n read cb}\n\
                 proc cb {n a o} {upvar 1 $n v; gets stdin v}\n";
    for body in [
        "set i 1\nwatch i",
        "set i 1\nset n i; watch $n",
        "set i 1\nforeach n {i j} {watch $n}",
        "set i 1\nforeach n [info locals] {watch $n}",
        "set i 1\neval {watch i}",
        "set i 1\nif {[watch i] eq {}} {}",
        "set n i; set i 1\ntrace add variable $n read cb",
        "\nglobal i",
        "\nupvar #0 i i",
    ] {
        let source = format!(
            "{watch}proc test {{}} {{\n{body}\nif $i {{puts yes}}\n}}\nset i 1\nwatch i\ntest"
        );
        check_line(&source, "6");
    }
    let uplevel = "proc watch {} {uplevel 1 {trace add variable $n read cb}}\n\
                   proc cb {n a o} {upvar 1 $n v; gets stdin v}\n\
                   proc test {n} {\nset i 1\nwatch\nif $i {puts yes}\n}\ntest i";
    check_line(uplevel, "6");
}

/// A trace on a computed name reaches the locals of a caller whose names the
/// procedure that sets it knows or lists.
#[test]
fn issue_3780_a_trace_may_know_the_name_itself() {
    let callback = "proc cb {a e op} {upvar 1 $a v; set v [gets stdin]}\n";
    let set = "trace add variable v$n read cb";
    for watch in [
        format!("proc watch {{}} {{foreach n {{i j}} {{upvar 1 $n v$n; {set}}}}}"),
        format!("proc watch {{{{n j}}}} {{upvar 1 $n v$n; {set}}}"),
        format!("proc watch {{}} {{global n; upvar 1 $n v$n; {set}}}; set n j"),
        format!("proc watch {{}} {{foreach n [uplevel 1 info locals] {{upvar 1 $n v$n; {set}}}}}"),
        "proc other {n} {trace add variable $n read cb}; \
         proc watch {} {foreach n [uplevel 1 {info vars}] \
         {uplevel 1 [list trace add variable $n read cb]}}"
            .to_owned(),
        "proc other {n} {trace add variable $n read cb}; \
         proc watch {} {foreach n {i j} {uplevel 1 [list trace add variable $n read cb]}}"
            .to_owned(),
    ] {
        let source = format!(
            "{callback}{watch}\nproc main {{}} {{set j [lindex {{1}} 0]; watch; eval $j}}\nmain"
        );
        check_line(&source, "3");
    }
    for watch in [
        "proc watch {} {foreach n {i j} {variable $n; trace add variable $n read cb}}",
        "proc watch {} {foreach n {i j} {upvar #0 $n v$n; trace add variable v$n read cb}}",
        "proc watch {} {global m; foreach n {i j} \
         {switch $m {a {variable $n; trace add variable $n read cb}}}}; set m a",
        "proc watch {} {foreach n {i k} {upvar 1 $n v$n; trace add variable v$n read cb}}",
    ] {
        let source = format!(
            "{callback}{watch}\nproc main {{}} {{set j [lindex {{1}} 0]; watch; eval $j}}\nmain"
        );
        check(&source, &[]);
    }
}

/// The lines of the findings T100 to T106.
fn taint_lines(source: &str) -> Vec<String> {
    let codes = ["T100", "T101", "T102", "T103", "T104", "T105", "T106"];
    let found = codes
        .iter()
        .flat_map(|code| findings(code, source, "tcl8.6"));
    found
        .filter_map(|at| at.split(':').next().map(str::to_owned))
        .collect()
}

/// Tcl makes up the name of a socket; only what is read from it is input.
#[test]
fn issue_3688_the_handle_of_a_socket_is_no_input() {
    let procs = "proc id {x} {return $x}\n";
    let own =
        |body: &str| format!("{procs}proc p {{c}} {{\nset s [socket localhost 9]\n{body}\n}}\np 1");
    let global = |body: &str| {
        format!(
            "{procs}proc mk {{}} {{global s; set s [socket localhost 9]}}\nmk\n\
             proc p {{c}} {{\nglobal s\n{body}\n}}\np 1"
        )
    };
    for body in [
        "eval \"puts $s hello\"",
        "set cmd \"puts $s hello\"; eval $cmd",
        "set l [list $s]; eval \"puts $l\"",
        "append cmd \"puts $s\"; eval $cmd",
        "set d(h) $s; eval \"puts $d(h)\"",
        "if {$s != \"\"} {close $s}",
        "puts \"opened $s\"",
        "exec cat <@$s",
        "regexp $s a",
        "socket localhost [lindex [fconfigure $s -sockname] 2]",
        "foreach {ip host port} [fconfigure $s -peername] break; puts $port",
    ] {
        for source in [own(body), global(body)] {
            let found = taint_lines(&source);
            assert!(found.is_empty(), "{found:?}\n{source}");
        }
    }
    for body in [
        "eval [gets $s]",
        "puts \"got [gets $s]\"",
        "set l [read $s]; eval $l",
        "gets $s l; eval $l",
        "set s [gets $s]; eval $s",
        "set x $s; if {$c} {set x [gets $s]}; eval $x",
        "set x $s; append x [gets $s]; eval $x",
        "eval \"$s [gets stdin]\"",
        "set x [unknown $s]; eval $x",
        "puts \"peer [fconfigure $s -peername]\"",
        "set a [fconfigure $s]; puts \"all $a\"",
        "foreach {ip host port} [fconfigure $s -peername] break; puts $host",
    ] {
        assert_eq!(taint_lines(&own(body)), ["4"], "{body}");
    }
}

#[test]
fn issue_3688_a_checked_number_is_no_input() {
    let read = "set n [gets stdin]; set m [gets stdin]\n";
    for body in [
        "if {![string is integer -strict $n]} {error bad}\neval \"after $n\"",
        "if {[string is integer -strict $n]} {eval \"after $n\"}",
        "if {[string is double -strict $n]} {set c \"after $n\"; eval $c}",
        "if {[string is integer -strict $n] && [string is integer -strict $m]} {\n\
         for {set i $n} {$i <= $m} {incr i} {puts $i}\n}",
    ] {
        check(&format!("{read}{body}"), &[]);
    }
    for body in [
        "if {[string is integer -strict $n]} {error bad}\neval \"after $n\"",
        "if {![string is integer $n]} {error bad}\neval \"after $n\"",
        "if {![string is list $n]} {error bad}\neval \"after $n\"",
        "if {![string is integer -strict $n]} {puts bad}\neval \"after $n\"",
        "if {![string is integer -strict $n] && $m eq {}} {error bad}\neval \"after $n\"",
        "if {![string is integer -strict $n]} {error bad}\neval \"after $m\"",
        "if {![string is integer -strict $n]} {error bad}; gets stdin n\neval \"after $n\"",
        "if {[string is integer -strict $n]} {\n} else {eval \"after $n\"}",
    ] {
        check_line(&format!("{read}{body}"), "3");
    }
    let own = "proc string args {return 1}\n";
    check_line(
        &format!("{own}{read}if {{[string is integer -strict $n]}} {{eval $n}}"),
        "3",
    );
}

#[test]
fn issue_3688_a_parameter_called_argv_is_not_the_global() {
    for source in [
        "proc p argv {\nforeach {name} $argv break\nopen $name r\n}\np /etc/hostname",
        "proc p {x {argv {}}} {eval $argv}\np 1",
        "proc p argv {eval $argv}\ncatch {p 1}\nputs $argc",
        "proc p argv {\ncatch {p $argv}\neval $argv\n}\np 1",
    ] {
        check(source, &[]);
    }
    for source in [
        "set x 1\nproc p argv {open $argv r}\np $argv",
        "set x 1\nproc p argv {open $argv r}\np [gets stdin]",
        "set x 1\nproc p argv {eval $::argv}\np 1",
        "set x 1\nproc p x {global argv; eval $argv}\np 1",
        "set x 1\nproc p argv {eval $argv}\nif {[catch {p $argv} r]} {puts $r}",
        "set x 1\nproc p argv {eval $argv}\nif [catch { p [lrange $::argv 1 end] } r] {puts $r}",
        "set x 1\nproc p argv {eval $argv}\nafter 0 [list p $argv]",
        "# see [p] for the program\nproc p argv {eval $argv}\nnamespace export p",
    ] {
        check_line(source, "2");
    }
}

/// `$c($key,path)` was also reported as `$c(valid)`.
#[test]
fn issue_3688_another_element_is_not_named() {
    let source = "proc show {key} {\nglobal c\nif {[llength $c($key,path)] == 0} {\n\
                  set c(valid) 0\n} else {\nputs \"path $c($key,path)\"\n}\n}\n\
                  proc browse {key} {global c; set c($key) [gets stdin]}\nbrowse a; show a";
    let found = findings("T101", source, "tcl8.6");
    assert_eq!(found.len(), 1, "{found:?}");
}

/// Input that a script reads in another interpreter is followed there.
#[test]
fn issue_3747_input_read_in_another_interpreter_is_followed() {
    let create = "set i [interp create]\n";
    for (calls, line) in [
        (
            "$i eval {set y [gets stdin]}\ninterp eval $i {eval $y}",
            "3",
        ),
        ("interp eval $i {set y [gets stdin]; eval $y}", "2"),
        ("$i eval {gets stdin y}\n$i eval {if 1 {exec $y}}", "3"),
        (
            "$i eval {proc p {} {gets stdin ::y}}\n$i eval {p; eval $y}",
            "3",
        ),
        (
            "interp create kid; kid eval {gets stdin y}\ninterp eval kid {eval $y}",
            "3",
        ),
    ] {
        let source = format!("{create}{calls}");
        let found = findings("T105", &source, "tcl8.6");
        let found: Vec<_> = found.iter().filter_map(|at| at.split(':').next()).collect();
        assert_eq!(found, [line], "{source}");
    }
    for calls in [
        "$i eval {set y 1; set z [gets stdin]}\ninterp eval $i {eval $y}",
        "$i eval {eval $y}\n$i eval {set y [gets stdin]}",
        "$i eval {set y [gets stdin]}\nset i [interp create]\n$i eval {eval $y}",
        "set j [interp create]; $i eval {set y [gets stdin]}\n$j eval {eval $y}",
        "$i eval {set y [gets stdin]}\n$i eval {puts $y; if {$y > 1} {}}",
        "$i eval {set y [gets stdin]; set y 1}\n$i eval {eval $y}",
        "$db eval {set y [gets stdin]}\n$db eval {eval $y}",
    ] {
        let source = format!("{create}{calls}");
        assert!(findings("T105", &source, "tcl8.6").is_empty(), "{source}");
    }
}

/// `eval [append s x]` runs what `s` holds.
#[test]
fn issue_3689_the_new_value_that_a_command_returns_is_followed() {
    for call in [
        "eval [append s x]",
        "eval [lappend s x]",
        "set r [append s x]; eval $r",
    ] {
        let source = |value: &str| format!("proc p {{}} {{\nset s {value}\n{call}\n}}\np");
        check_line(&source("[gets stdin]"), "3");
        check(&source("x; gets stdin y"), &[]);
    }
}

#[test]
fn issue_3689_a_script_in_a_variable_is_read() {
    for call in [
        "catch $b",
        "catch $b result",
        "eval $b",
        "if 1 $b",
        "time $b",
        "foreach x 1 $b",
        "uplevel 0 $b",
    ] {
        let source = |value: &str| {
            format!("proc p {{}} {{\nset a {value}\nset b {{eval $a}}\n{call}\n}}\np")
        };
        check_line(&source("[gets stdin]"), "4");
        check(&source("1"), &[]);
    }
    // These run it in another frame, interpreter or at another time.
    for call in ["uplevel 1 $b", "interp eval $i $b", "after 10 $b", "foo $b"] {
        let source = format!(
            "proc p {{i}} {{\nset a [gets stdin]\nset b {{eval $a}}\n{call}\n}}\np [interp create]"
        );
        check(&source, &[]);
    }
}

#[test]
fn issue_3689_a_script_in_the_words_of_a_command_is_read() {
    for call in [
        "return [eval $a]",
        "return [list [eval $a]]",
        "return \"a [eval $a]\"",
        "set x [list [eval $a]]",
        "foo [list [eval $a]]",
    ] {
        check_line(&format!("proc q {{a}} {{\n{call}\n}}\nq [gets stdin]"), "2");
        check(&format!("proc q {{a}} {{\n{call}\n}}\nq 1"), &[]);
    }
}

#[test]
fn issue_3689_a_list_after_the_start_of_a_script_stays_an_argument() {
    let source =
        |words: &str| format!("proc q {{a cb}} {{\nreturn [eval {words}]\n}}\nq [gets stdin] foo");
    check(&source("$cb [list x $a]"), &[]);
    check(&source("[linsert $cb 0 x $a]"), &[]);
    for words in [
        "[linsert $a 0 x]",
        "$cb $a",
        "$a [list $a]",
        "[list $a x]",
        "$cb [concat x $a]",
    ] {
        check_line(&source(words), "2");
    }
}

#[test]
fn issue_3689_input_after_the_command_word_of_a_list_stays_an_argument() {
    let source = |value: &str, parameter: &str| {
        format!("proc q {{{parameter}}} {{\nset c {value}\nreturn [eval $c]\n}}\nq [gets stdin]")
    };
    check(&source("[concat foo $args]", "args"), &[]);
    check(&source("[list foo $a]", "a"), &[]);
    for (value, parameter) in [
        ("[concat foo $a]", "a"),
        ("[concat $args foo]", "args"),
        ("[list $a foo]", "a"),
    ] {
        check_line(&source(value, parameter), "3");
    }
}

#[test]
fn issue_3689_a_script_for_the_global_frame_is_read() {
    for script in ["eval $a", "set b $a; eval $b", "if 1 {eval $a}"] {
        let source =
            |value: &str| format!("set a {value}\nproc p {{}} {{\nuplevel #0 {{{script}}}\n}}\np");
        check_line(&source("[gets stdin]"), "3");
        check(&source("1"), &[]);
    }
}

/// The caller names the variable that `y` stands for.
#[test]
fn issue_3689_a_write_through_an_alias_named_at_run_time_is_followed() {
    let source = |code: &str, call: &str| {
        format!("proc p {{n}} {{\nset x ok; set z 1\nupvar 0 $n y\n{code}\n}}\n{call}")
    };
    check_line(&source("set y [gets stdin]; eval $x", "p x"), "4");
    for (code, call) in [
        ("set y [gets stdin]; eval $z", "p x"),
        ("set y [gets stdin]; eval $x", "p w"),
        ("set y 1; eval $x", "p x"),
        ("set y [gets stdin]; set x 1; eval $x", "p x"),
        ("eval $x; set y [gets stdin]", "p x"),
    ] {
        check(&source(code, call), &[]);
    }
}

#[test]
fn issue_3689_a_write_to_another_computed_element_keeps_the_taint() {
    let source = |read: &str| {
        format!(
            "proc p {{t u}} {{\nset d($t,line) [gets stdin]\nset d($t,size) 1\n{read}\n}}\np a b"
        )
    };
    check_line(&source("eval $d($t,line)"), "4");
    for read in [
        "eval $d($t,size)",
        "set d($t,line) 1; eval $d($t,line)",
        "set d($u) 1; set t c; eval $d($t,line)",
    ] {
        check(&source(read), &[]);
    }
}

/// Tcl gives the callback the name of the channel, a numeric address and a port:
/// the client can put no code in them.
#[test]
fn issue_3689_the_words_for_the_callback_of_a_server_socket_hold_no_code() {
    for word in ["ch", "host", "port"] {
        let body = format!("proc accept {{ch host port}} {{eval ${word}}}");
        check(&format!("{body}\nsocket -server accept 9000"), &[]);
    }
}

#[test]
fn issue_3689_a_condition_that_is_not_in_braces_is_read() {
    for test in [
        "if $s(a) {return 1}",
        "if {$s(a)} {return 1}",
        "while $s(a) {break}",
    ] {
        let source = |value: &str| {
            format!(
                "proc fill {{t}} {{upvar #0 $t s; set s(a) {value}}}\n\
                 proc use {{t}} {{\nupvar #0 $t s\n{test}\n}}\nfill T\nuse T"
            )
        };
        check_line(&source("[gets stdin]"), "4");
        check(&source("1"), &[]);
    }
    check_line(
        "proc p {} {\nset s(a) [gets stdin]\nwhile $s(a) {break}\n}\np",
        "3",
    );
}

/// A loop whose condition is a command that the file does not define is kept
/// whole by the compiler.
#[test]
fn issue_3689_what_a_loop_brings_to_its_next_round_is_followed() {
    let source = |end: &str| {
        format!(
            "set a [gets stdin]\nset b /x\nwhile {{[foo]}} {{\nset t $a\nset a $b\n\
             set b {end}\neval $a\n}}"
        )
    };
    check_line(&source("$t"), "7");
    check(&source("1"), &[]);
    check_line(
        "set b x\nwhile {[foo]} {\neval $b\nset b [gets stdin]\n}",
        "3",
    );
    check_line(
        "for {set b x} {[foo]} {set b [gets stdin]} {\neval $b\n}",
        "2",
    );
}

/// The trace is set on a link, by the procedure that makes it or by one it calls.
#[test]
fn issue_3824_a_trace_on_a_link_reaches_the_variable_it_stands_for() {
    let callback = "proc cb {name args} {upvar 1 $name v; set v [gets stdin]}";
    let trace = "trace add variable v read cb";
    for link in [
        format!("proc link {{n}} {{upvar 1 $n v; {trace}}}"),
        format!(
            "proc watch {{}} {{uplevel 1 {{{trace}}}}}; proc link {{n}} {{upvar 1 $n v; watch}}"
        ),
    ] {
        let source = |read: &str| {
            format!(
                "{callback}\n{link}\nproc p {{}} {{\nset x 1; set y 1\nlink x\neval ${read}\n}}\n\
                 proc q {{}} {{set x 1; eval $x}}\np\nq"
            )
        };
        check_line(&source("x"), "6");
        check(&source("y"), &[]);
    }
    let ended = "proc link {n} {upvar 1 $n v; trace remove variable v read cb}";
    check(
        &format!("{callback}\n{ended}\nproc p {{}} {{set x 1; link x; eval $x}}\np"),
        &[],
    );
}

/// Tk puts the typed character for `%A`. The name of the widget and the key's
/// own name hold no free text.
#[test]
fn issue_3812_the_character_that_a_binding_passes_is_input() {
    let source = |script: &str| {
        format!("package require Tk\nproc key {{k}} {{\neval $k\n}}\nbind . <Key> {script}")
    };
    check_line(&source("{key %A}"), "3");
    check_line(&source("[list key %A]"), "3");
    check_line(&source("{set k %A; eval $k}"), "5");
    for script in [
        "{key %W}",
        "{key %K}",
        "{key 1}",
        "{if {[string length %A]} {bell}}",
    ] {
        check(&source(script), &[]);
    }
}

/// A parameter is a widget of a known class where every call passes one.
#[test]
fn issue_3812_text_typed_into_a_widget_that_a_parameter_names_is_input() {
    let source = |calls: &str| {
        format!("package require Tk\nproc go {{w}} {{\nset v [$w get]\neval $v\n}}\n{calls}")
    };
    for calls in [
        "go [entry .e]",
        "entry .e\ngo .e",
        "go [entry .e]\nif 1 {go [entry .f]}",
    ] {
        check_line(&source(calls), "4");
    }
    for calls in [
        "",
        "go [label .s]",
        "go [entry .e]\ngo [label .s]",
        "go [entry .e]\ngo $x",
    ] {
        check(&source(calls), &[]);
    }
}

/// A global that a procedure writes holds what is stored there, not what the
/// procedure returns (`return [exec $::exe]` after a default).
#[test]
fn a_global_does_not_hold_the_result_of_the_procedure_that_writes_it() {
    for (link, name) in [
        ("", "::exe"),
        ("global exe", "exe"),
        ("variable exe", "exe"),
        ("upvar #0 exe e", "e"),
        ("", "::n::exe"),
    ] {
        for store in [
            "if {![info exists NAME]} {set NAME VALUE}",
            "if {$::q} {} else {set NAME VALUE}",
            "switch -- $::q {a {set NAME VALUE}}",
            "catch {set NAME VALUE}",
        ] {
            for call in ["f", "puts [f]"] {
                let source = |value: &str| {
                    let store = store.replace("NAME", name).replace("VALUE", value);
                    format!(
                        "namespace eval n {{}}\nproc f {{}} {{\n{link}\n{store}\nreturn [exec ${name} x]\n}}\n{call}"
                    )
                };
                check(&source("fossil"), &[]);
                check_line(&source("[gets stdin]"), "5");
            }
        }
    }
}

/// Nor does code that the words of a command hide run one.
#[test]
fn a_global_set_to_a_constant_is_clean_in_a_hidden_script() {
    for body in [
        "if {$::q} {set ::exe ls}\nreturn [exec ls $::exe]",
        "puts [eval [list $::exe a]]\nset ::exe ls\nreturn [exec ls]",
    ] {
        for call in ["f", "puts [f]", "proc g {} {f}\ng"] {
            check(&format!("proc f {{}} {{\n{body}\n}}\n{call}"), &[]);
        }
    }
}

/// A constant is one in a script that no solve follows too, and under a name
/// that the procedure computes (#3852).
#[test]
fn issue_3852_a_constant_written_out_of_sight_leaves_a_global_clean() {
    for store in [
        "set ::exe ls",
        "uplevel #0 {set exe ls}",
        "uplevel #0 [list set exe ls]",
        "uplevel 1 {set ::exe ls}",
        "time {set ::exe ls}",
        "while {[g]} {set ::exe ls}",
        "catch {if {$::q} {set ::exe ls}}",
        "set ::$::n ls",
        "upvar #0 $::n e; set e ls",
        "proc k {} {set ::exe ls}; k",
    ] {
        for (result, call) in [
            ("[gets stdin]", "f"),
            ("[gets stdin]", "puts [f]"),
            ("[exec $::exe x]", "f"),
            ("[exec $::exe x]", "proc h {} {f}; h"),
        ] {
            let source = format!(
                "set exe ls\nproc g {{}} {{return 0}}\nproc f {{}} {{\n{store}\nreturn {result}\n}}\n{call}\nexec $::exe x"
            );
            check(&source, &[]);
        }
    }
}

/// Where the procedure may also write the global in a way that the solve does
/// not follow, its result still counts.
#[test]
fn a_global_that_may_be_written_out_of_sight_keeps_the_result() {
    for hidden in [
        "eval [list set ::exe [gets stdin]]",
        "catch {gets stdin} ::exe",
        "after 0 {set ::exe [gets stdin]}; update",
        "upvar #0 $::n e; set e [gets stdin]",
        "upvar 1 $::n e; set e [gets stdin]",
        "set ::$::n [gets stdin]",
        "eval $::code",
        "source $::file",
        "h",
        "k",
        "while {[llength $::a]} {set ::exe [lindex $::argv 1]; break}",
        "upvar 1 exe e; set e [gets stdin]",
        "set m ::exe; n $m [gets stdin]",
        "eval set ::exe [list [gets stdin]]",
        "time {set t [gets stdin]}; set ::exe $t",
        "set c n; $c ::exe [gets stdin]",
        "coroutine co apply {{} {set ::exe [gets stdin]}}",
        "set ::$::n ls; uplevel #0 {set exe [gets stdin]}",
        "vwait ::done",
    ] {
        for call in ["f", "puts [f]"] {
            let source = format!(
                "proc h {{}} {{set ::$::n [gets stdin]}}; proc n {{v a}} {{upvar 1 $v x; set x $a}}\nproc k {{}} {{h}}\nproc f {{}} {{\nset ::exe ls\n{hidden}\nreturn [gets stdin]\n}}\n{call}\nexec $::exe x"
            );
            let found = t100(&source, "tcl8.6");
            assert!(found.iter().any(|at| at.starts_with("9:")), "{source}");
        }
    }
}

/// Input that reaches the global through an argument of a call in brackets.
#[test]
fn a_hidden_script_runs_a_global_stored_from_an_argument() {
    for call in ["f [gets stdin]", "puts [f [gets stdin]]", "h"] {
        check_line(
            &format!(
                "proc f {{a}} {{\nset ::exe $a\nreturn $a\n}}\nproc h {{}} {{return [f [gets stdin]]}}\nproc g {{}} {{\n{call}\nreturn [exec $::exe x]\n}}\ng"
            ),
            "8",
        );
    }
}

/// A script that a command runs here is read like the statements around it.
#[test]
fn issue_3841_a_script_that_catch_runs_is_read() {
    for run in [
        "catch {eval $a}",
        "catch {eval $a} r",
        "catch {set z 1; eval $a}",
        "catch {if 1 {eval $a}}",
        "if {[catch {eval $a} r]} {exit}",
        "if {$z && [catch {eval $a}]} {exit}",
        "set r [catch {eval $a}]",
        "return [catch {eval $a}]",
        "catch {uplevel #0 $a}",
        "catch {exec sh -c $a}",
        "catch {open $a}",
        "catch {subst $a}",
        "catch {set b $a; eval $b}",
        "catch {catch {eval $a}}",
        "foreach q {1 2} {catch {eval $a}}",
        "catch {while {[g]} {eval $a}}",
        "catch $a",
        "time {eval $a}",
    ] {
        check_line(&format!("set z 1\nset a [gets stdin]\n{run}"), "3");
        let source = format!("proc f {{z}} {{\nset a [gets stdin]\n{run}\n}}\nf 1");
        check_line(&source, "3");
    }
    let source = "set a [gets stdin]\ncatch {puts \"x $a\"}";
    assert_eq!(taint_lines(source), ["2"]);
}

#[test]
fn issue_3841_a_caught_script_without_input_is_clean() {
    for run in [
        "catch {eval $b}",
        "catch {set a ls; eval $a}",
        "catch {string length $a}",
        "catch {eval [list puts $a]}",
        "catch [list string length $a]",
        "catch {set n [string length $a]; eval $n}",
        "if {[catch {eval $b} r]} {exit}",
        "after 1 {catch {eval $a}}",
    ] {
        let source = format!("proc f {{}} {{\nset a [gets stdin]; set b ls\n{run}\n}}\nf");
        check(&source, &[]);
    }
}

/// A script in braces for this interpreter is read, and not reported for what
/// it only names.
#[test]
fn issue_3841_input_that_a_caught_script_gives_an_interpreter_is_found() {
    let lines = |run: &str| {
        let source = format!("proc f {{c}} {{\nset a [gets stdin]\n{run}\n}}\nf x");
        findings("T105", &source, "tcl8.6").len()
    };
    for run in [
        "catch {interp eval $c $a}",
        "set r [catch {set b 1; interp eval $c $a}]",
        "catch {set b 1; interp eval {} {interp eval $c $a}}",
    ] {
        assert_eq!(lines(run), 1, "{run}");
    }
    for run in [
        "catch {interp eval {} {set b $a; set a 1}}",
        "set r [catch {interp eval {} {string length $a}}]",
        "catch {interp eval $c {eval $a}}",
    ] {
        assert_eq!(lines(run), 0, "{run}");
    }
}

#[test]
fn issue_3824_a_trace_set_through_an_alias_reaches_the_variable() {
    let source = |alias: &str, body: &str| {
        format!(
            "proc cb args {{uplevel 1 {{set v [gets stdin]}}}}\ninterp alias {{}} watch {{}} trace {alias}\n\
             proc link {{n}} {{upvar 1 $n v; watch v read cb}}\nproc p {{}} {{\nset v 1; set w 1\n{body}\n}}\np"
        )
    };
    for (alias, body) in [
        ("add variable", "watch v read cb; eval $v"),
        ("add variable", "::watch v read cb; eval $v"),
        ("add", "watch variable v read cb; eval $v"),
        ("add variable v", "watch read cb; eval $v"),
        ("add variable", "link w; eval $w"),
    ] {
        check_line(&source(alias, body), "6");
    }
    for (alias, body) in [
        ("remove variable", "watch v read cb; eval $v"),
        ("add variable", "watch v read cb; eval $w"),
    ] {
        check(&source(alias, body), &[]);
    }
}

#[test]
fn issue_3824_input_of_another_procedure_reaches_a_shared_interpreter() {
    let source = |read: &str, run: &str| {
        format!(
            "set i [interp create]\nproc r {{}} {{global i; {read}}}\nproc u {{}} {{\nglobal i\n{run}\n}}\nr\nu"
        )
    };
    let lines = |source: &str| findings("T105", source, "tcl8.6");
    let read = "$i eval {set y [gets stdin]}";
    for (read, run) in [
        (read, "interp eval $i {eval $y}"),
        (read, "$i eval {eval $y}"),
        (read, "$i eval {set z $y; eval $z}"),
        (
            "interp eval $i {set y [gets stdin]}",
            "interp eval $::i {eval $y}",
        ),
        (
            "$i eval {set z [gets stdin]}; $i eval {set y $z}",
            "$i eval {eval $y}",
        ),
    ] {
        let found = lines(&source(read, run));
        assert!(
            found.len() == 1 && found[0].starts_with("5:"),
            "{read}; {run}: {found:?}"
        );
    }
    for (read, run) in [
        (read, "interp eval $i {puts $y}"),
        (read, "interp eval $i {set y 1; eval $y}"),
        (read, "interp eval $i {eval $z}"),
        (read, "set j [interp create]; interp eval $j {eval $y}"),
        ("$i eval {set y 1}", "interp eval $i {eval $y}"),
        ("set y [gets stdin]", "interp eval $i {eval $y}"),
    ] {
        assert!(lines(&source(read, run)).is_empty(), "{read}; {run}");
    }
}

#[test]
fn issue_3824_the_window_of_a_binding_is_followed() {
    let source = |calls: &str| {
        format!("package require Tk\nproc go {{w}} {{\nset v [$w get]\neval $v\n}}\n{calls}")
    };
    for calls in [
        "entry .e\nbind .e <Key> {go %W}",
        "entry .e\nbind .e <Key> {\n  go %W\n}",
        "entry .e\nbind .e <Key> [list go %W]",
        "bind Entry <Key> {go %W}",
        "bind TEntry <Key> {go %W}",
        "proc b {} {bind Entry <Key> {go %W}}",
    ] {
        check_line(&source(calls), "4");
    }
    for calls in [
        "bind . <Key> {go %W}",
        "bind all <Key> {go %W}",
        "bind Label <Key> {go %W}",
        "label .e\nbind .e <Key> {go %W}",
        "entry .e\nbind .e <Key> {go %W}\nbind $x <Key> {go %W}",
        "entry .e\nbind .e <Key> {go %K}",
    ] {
        check(&source(calls), &[]);
    }
}

/// `regexp` looks for no switch after a pattern that starts with no `-`.
#[test]
fn issue_3824_text_after_a_plain_pattern_is_no_option() {
    let source = |run: &str, calls: &str| {
        format!("proc get {{re}} {{\nset buff [gets stdin]\n{run}\nreturn 1\n}}\n{calls}")
    };
    let lines = |source: &str| findings("T102", source, "tcl8.6").len();
    let run = "regexp $re $buff token";
    for (run, calls) in [
        (run, "get {^[^ ]+}"),
        (run, "get abc; puts [get {[a-z]}]"),
        (run, "set r {^[a-z]}; get $r"),
        (run, "set r {^[a-z]}; set r [subst -nocommands $r]; get $r"),
        ("regexp -nocase $re $buff token", "get abc"),
        ("set r [regexp $re $buff]", "get abc"),
    ] {
        assert_eq!(lines(&source(run, calls)), 0, "{run}; {calls}");
    }
    for (run, calls) in [
        (run, ""),
        (run, "get -nocase"),
        (run, "get abc; get -all"),
        (run, "get abc; after 1 {get $x}"),
        (run, "get abc; set c {get -all}"),
        (run, "set r {[a-z]}; set r [subst $r]; get $r"),
        (run, "set r -all; get $r"),
        ("set re -$re; regexp $re $buff", "get abc"),
        ("regexp $buff $re", "get abc"),
    ] {
        assert_eq!(lines(&source(run, calls)), 1, "{run}; {calls}");
    }
    // The pattern may be a switch itself.
    assert_eq!(lines(&source(run, "get abc; get $argv")), 2);
}

#[test]
fn issue_3824_a_condition_reads_the_element_it_names() {
    let source = |body: &str| format!("proc p {{n}} {{\n{body}\n}}\np [gets stdin]");
    let run = "if {[eval puts $ftp(conn)]} {}";
    for before in [
        "set ftp(Name) \"up $n\"",
        "set ftp(conn) 1; set ftp(Name) \"up $n\"",
        "global ftp; set ftp(Name) \"up $n\"",
    ] {
        check(&source(&format!("{before}\n{run}")), &[]);
    }
    for before in [
        "set ftp(conn) $n",
        "set ftp($n) $n",
        "array set ftp $n",
        "set ftp(Name) 1; append ftp(conn) $n",
        "set ftp(Name) $n; array set ftp $n",
    ] {
        check_line(&source(&format!("{before}\n{run}")), "3");
    }
    check_line(
        &source("set ftp(Name) $n; set k Name\nif {[eval puts $ftp($k)]} {}"),
        "3",
    );
}
