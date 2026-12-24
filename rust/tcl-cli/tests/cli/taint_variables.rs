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
    let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
        .args(["diag", "--json", "--dialect", dialect, "--source", source])
        .output()
        .expect("run tcl diag");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    report[0]["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|item| item["code"] == "T100")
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
fn issue_3095_a_later_clean_write_through_another_name_wins() {
    check(
        "proc p {} {\n upvar 0 x y\n set y [gets stdin]\n set x {puts clean}\n eval $y\n}\np\n",
        &[],
    );
    check(
        "proc p {} {\n set x [gets stdin]\n upvar 0 x y\n set y {puts clean}\n eval $x\n}\np\n",
        &[],
    );
}

#[test]
fn issue_3158_an_element_written_through_an_array_alias_is_followed() {
    check(
        "proc p {} {\n array set a {k {puts clean}}\n upvar 0 a b\n set b(k) [gets stdin]\n eval $a(k)\n}\np\n",
        &["5:7"],
    );
}

#[test]
fn issue_3094_a_later_write_in_the_loop_reaches_the_next_pass() {
    check_line(
        "proc p {} {\n set x {puts clean}\n foreach i {1 2} {\n  eval $x\n  set x [gets stdin]\n }\n}\np\n",
        "4",
    );
}

#[test]
fn issue_3156_writes_that_never_run_are_ignored() {
    for write in [
        "foreach i {} {set y [gets stdin]}",
        "while 0 {set y [gets stdin]}",
        "for {set i 0} {$i < 0} {incr i} {set y [gets stdin]}",
        "if 0 {set y [gets stdin]}",
        "set c 0; if {$c} {set x [gets stdin]}",
    ] {
        check(
            &format!(
                "proc p {{}} {{\n set x {{puts clean}}\n upvar 0 x y\n {write}\n eval $x\n}}\np\n"
            ),
            &[],
        );
    }
    check(
        "proc p {c} {\n set x {puts clean}\n if {$c} {set x [gets stdin]}\n eval $x\n}\np 1\n",
        &["4:7"],
    );
}

/// Before Tcl 9, `set x` in the namespace falls back to the existing `::x`.
#[test]
fn issue_3157_global_in_namespace_eval_makes_no_link() {
    let source = "set ::x {puts clean}\nnamespace eval nq {\n global x\n set x [gets stdin]\n eval $::x\n}\n";
    assert_eq!(t100(source, "tcl8.4"), ["5:7"]);
    assert_eq!(t100(source, "tcl8.6"), ["5:7"]);
    assert_eq!(t100(source, "tcl9.0"), Vec::<String>::new());
}

#[test]
fn a_global_holds_what_the_file_stores_in_it() {
    let readers = [
        ("proc p {} {\n eval $::n\n}\np\n", "3:7"),
        ("proc p {} {\n global n; eval $n\n}\np\n", "3:17"),
        ("proc p {} {\n set y $::n; eval $y\n}\np\n", "3:19"),
        ("namespace eval a {\n eval $::n\n}\n", "3:7"),
        ("proc p {} {\n expr {$::n + 1}\n}\np\n", "3:8"),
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

/// Each write reaches `::y` in a way that gives no single stored value.
#[test]
fn a_global_written_indirectly_is_not_called_clean() {
    for write in [
        "uplevel #0 {set y [gets stdin]}",
        "set n y; set $n [gets stdin]",
        "set d [dict create y [gets stdin]]; dict with d {}",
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

/// Code that no analysis follows names its variables with Tcl's word rules.
#[test]
fn a_global_with_a_quoted_name_is_not_called_clean() {
    let source = |write: &str| {
        format!(
            "proc p {{}} {{\n fill; eval ${{::two words}}\n}}\nproc fill {{}} {{uplevel #0 {{{write}}}}}\np\n"
        )
    };
    for write in [
        "set {two words} [gets stdin]",
        "set two\\ words [gets stdin]",
        "set \"two words\" [gets stdin]",
        "foreach {{two words}} [gets stdin] {}",
        "if {[catch {set {two words} [gets stdin]}]} return",
        "set n [gets stdin]; set $n [gets stdin]",
        "set n [gets stdin]; incr {*}$n",
        "set n [gets stdin]; dict $n d k v",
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

/// Event handlers of one connection share their variables, so a handler sees
/// what another one stored.
#[test]
fn a_value_stored_in_another_event_decides() {
    let handlers = |store: &str, read: &str| {
        format!("when HTTP_REQUEST {{\n {store}\n}}\nwhen HTTP_RESPONSE {{\n {read}\n}}\n")
    };
    for store in [
        "set a [HTTP::uri]",
        "set b [HTTP::uri]; set a $b",
        "regexp {x(.*)} [HTTP::uri] -> a",
        "foreach a [split [HTTP::uri] /] {}",
    ] {
        let source = handlers(store, "eval $a");
        assert_eq!(t100(&source, "f5-irules"), ["5:2"], "{source}");
    }
    for (store, read) in [
        ("set a 0", "if {$a} { log local0. x }"),
        ("set a 0", "eval $a"),
        (
            "set a [string length [HTTP::uri]]",
            "if {$a > 1} { log local0. x }",
        ),
        ("set a 1; set b [HTTP::uri]", "eval $a"),
        ("set a [HTTP::uri]", "set a 1; eval $a"),
    ] {
        let source = handlers(store, read);
        assert!(t100(&source, "f5-irules").is_empty(), "{source}");
    }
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
        "gets stdin b; while {[regexp {(.*)} $b -> a]} {eval $a}",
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
