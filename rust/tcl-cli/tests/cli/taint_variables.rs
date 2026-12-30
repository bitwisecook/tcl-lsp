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

use std::fmt::Write as _;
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

#[test]
fn a_number_scanned_in_a_substitution_is_clean() {
    let program = |format: &str| {
        format!("proc p {{}} {{\n gets stdin a\n set k [scan $a {format} b c]\n eval $b\n}}\np\n")
    };
    check(&program("%d,%x"), &[]);
    check_line(&program("%d,%s"), "4");
}

/// `destroy` deletes the widget's command, so the read is an error in wish 8.6
/// and the `eval` never runs.
#[test]
fn a_destroyed_widget_gives_no_input() {
    let program = |between: &str| {
        format!(
            "package require Tk; entry .e\n{between}\nproc p {{}} {{\n set v [.e get]\n eval $v\n}}\np\n"
        )
    };
    check(&program("destroy .e"), &[]);
    check_line(&program(""), "5");
    check_line(&program("destroy .f"), "5");
    check_line(&program("destroy .e; entry .e"), "5");
    check_line(&program("if {[clock seconds] % 2} {destroy .e}"), "5");
}

/// Values from tclsh 8.6. The input never reaches `b`.
#[test]
fn issue_3475_a_value_replaced_in_a_substitution_is_followed() {
    for clean in [
        "set r [foreach i {1 2} {gets stdin a; set b $a; set b [string length $a]}]",
        "set r [if 1 {gets stdin a; set b $a; set b 1}]",
        "set r [catch {set b 1}]",
        "set r [string length [set b 1]]",
        "gets stdin b; set r [string length [set b 1]]",
        "set r [while {[incr n] < 3} {set b $n}]",
        "gets stdin a; set r [switch -- $a {x {set b 1} default {set b 2}}]",
        "if {[string length [set b 1]]} {}",
        "gets stdin b; set r [catch {set b 1; set n 0; open f}]",
        "gets stdin a; set b \"[set a 1]$a\"",
        "gets stdin b; set r [catch {set b 1; eval $b}]",
    ] {
        check(&format!("proc p {{}} {{\n{clean}\neval $b\n}}\np\n"), &[]);
    }
    for tainted in [
        "set r [foreach i {1 2} {gets stdin a; set b $a; if {$i} break; set b 1}]",
        "set r [catch {gets stdin a; set b $a; open $a; set b 1}]",
        "gets stdin b; set r [if {[pid]} {set b 1}]",
        "set c 1; gets stdin a; set r [foreach i {1 2} {set b $c; set c $a}]",
        "gets stdin a; set r [string length [set b [string trim $a]]]",
        "gets stdin b; if {[pid] && [set b 1]} {}",
        "gets stdin a; set r [foreach b $a {}]",
        "gets stdin a; set r [list [set c $a] [set b $c]]",
        "set r [string length [set b [read stdin]]]",
        "set r [string length [set b [q]]]",
        "gets stdin a; set n b; set r [if 1 {set b 1; set $n $a}]",
        "gets stdin b; set r [catch {open f r; set b 1; set n 0}]",
        "gets stdin a; set b \"$a[set a 1]\"",
        "gets stdin a; set b [format %s%s $a [set a 1]]",
        "gets stdin a; set r [set b \"$a[set a 1]\"]",
        "gets stdin a; set r [set b \"[string trim $a][set a 1]\"]",
        "gets stdin a; set r [set b [format %s%s $a [set a 1]]]",
        "set r [set b [if 1 {gets stdin a; format %s%s $a [set a 1]}]]",
        "gets stdin a; set r [foreach b \"$a[set a 1]\" {}]",
    ] {
        check_line(
            &format!(
                "proc q {{}} {{return [gets stdin]}}\nproc p {{}} {{\n{tainted}\neval $b\n}}\np\n"
            ),
            "4",
        );
    }
}

/// The only value `x` ever holds is spelt in the script.
#[test]
fn issue_3538_a_constant_set_in_another_frame_is_clean() {
    let dir = std::env::temp_dir().join(format!("tcl-cli-3538-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the directory");
    std::fs::write(dir.join("f.tcl"), "set ::x 1\n").expect("write f.tcl");
    let main = dir.join("main.tcl");
    for clean in [
        "namespace eval q {set ::x 1}",
        "uplevel #0 {set x 1}",
        "namespace eval q {source f.tcl}",
    ] {
        std::fs::write(&main, format!("{clean}\nputs $x\n")).expect("write main.tcl");
        let output = Command::new(env!("CARGO_BIN_EXE_tcl"))
            .args(["diag", "--dialect", "tcl8.6"])
            .arg(&main)
            .output()
            .expect("run tcl diag");
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(
            !shown.contains("W210") && !shown.contains("T101"),
            "{clean}\n{shown}"
        );
    }
    std::fs::remove_dir_all(&dir).expect("remove the directory");
    for clean in [
        "namespace eval q {set ::x 1}",
        "uplevel #0 {set x 1}",
        "uplevel #0 {if {[pid]} {set x 1} else {set x 2}}",
        "uplevel #0 {if {[pid]} { set x {a b} } else { set x \"a b\" }}",
    ] {
        check(&format!("{clean}\neval $x\n"), &[]);
    }
    for tainted in [
        "uplevel #0 {set x [gets stdin]}",
        "uplevel #0 {set x 1; gets stdin x}",
        "set x [gets stdin]; uplevel #0 {append x 1}",
        "namespace eval q {set ::x [gets stdin]}",
    ] {
        check_line(&format!("{tainted}\neval $x\n"), "2");
    }
}

#[test]
fn input_that_every_branch_appends_to_is_still_input() {
    let program =
        |change: &str, input: &str| format!("proc p b {{\n{change}\neval $b\n}}\np {input}\n");
    for change in [
        "if {[pid]} {append b 1} else {append b 2}",
        "if {[pid]} {lappend b 1} else {set b 1}",
        "switch -- [pid] {1 {append b 1} default {append b 2}}",
    ] {
        check_line(&program(change, "[gets stdin]"), "3");
        // Tcl 8.4 does not compile `switch`, so its arms stay unknown there.
        if change.starts_with("if") {
            check(&program(change, "x"), &[]);
        }
    }
}

/// Without `--`, Tcl 8.4 may take a computed word for an option.
#[test]
fn a_constant_set_in_every_arm_of_a_switch_is_clean() {
    let program = |arms: &str| {
        format!("proc p b {{\nswitch -- [pid] {{{arms}}}\neval $b\n}}\np [gets stdin]\n")
    };
    check(&program("1 {set b 1} default {set b 2}"), &[]);
    check_line(&program("1 {set b 1} 2 {set b 2}"), "3");
    check_line(&program("1 {set b 1} default {append b 2}"), "3");
    check_line(
        "proc p b {\nswitch [pid] {1 {set b 1} 2 {set b 2}}\neval $b\n}\np [gets stdin]\n",
        "3",
    );
}

#[test]
fn issue_3533_a_nested_incr_takes_no_taint_from_the_other_words() {
    let program = |read: &str| {
        format!(
            "proc p {{}} {{\nset d [gets stdin]\nset n 0\ng $d [incr n 64]\neval {read}\n}}\np\n"
        )
    };
    check(&program("[expr {$n + 1}]"), &[]);
    check(&program("$n"), &[]);
    check_line(&program("$d"), "5");
}

#[test]
fn issue_3563_input_in_a_global_linked_by_a_computed_name_is_followed() {
    let source = |store: &str, read: &str| {
        format!(
            "proc reader {{tok}} {{upvar #0 $tok state; {store}}}\n\
             proc caller {{tok}} {{upvar #0 $tok state; \
             fileevent $state(sock) readable [list reader $tok]; vwait ${{tok}}(state)\n\
             {read}\n}}\n"
        )
    };
    let read = "if {$state(code) >= 300} {return error}";
    for store in [
        "set state(code) [gets $state(sock)]",
        "gets $state(sock) state(code)",
        "set line [gets stdin]; set state(code) $line",
    ] {
        check_line(&source(store, read), "3");
    }
    check_line(
        "proc reader {tok} {upvar #0 $tok state; set state(code) [gets stdin]}\n\
         proc caller {tok} {upvar #0 $tok state\nset n [expr {$state(code) + 1}]\n}\n",
        "3",
    );
    for store in [
        "set state(code) 200",
        "set state(code) $state(old)",
        "set state(line) [gets $state(sock)]",
        "set state(code) [string length [gets stdin]]",
    ] {
        check(&source(store, read), &[]);
    }
    let reader = |link: &str, before: &str| {
        format!(
            "proc reader {{tok}} {{upvar #0 $tok state; set state(code) [gets stdin]}}\n\
             proc caller {{tok}} {{{link}\n{before}\n{read}\n}}\n"
        )
    };
    let linked = "upvar #0 $tok state";
    for before in [
        "",
        "set state(code) {}; vwait ${tok}(state)",
        "set state(code) [gets stdin]",
        "set state(code) 200; set x [reader $tok]",
    ] {
        check_line(&reader(linked, before), "4");
    }
    check(&reader(linked, "set state(code) 200; set x 1"), &[]);
    check(&reader("upvar 1 $tok state", ""), &[]);
    check(&reader("upvar 1 $tok state", "set state(code) 200"), &[]);
}

/// tcllib's `graphops.tcl` copies a parameter after a computed `upvar`.
#[test]
fn a_parameter_copied_after_a_computed_upvar_is_clean() {
    let linked = |value: &str| {
        format!(
            "proc cut {{G Uvar param}} {{\n    upvar $Uvar U\n    set max {value}\n    \
             if {{$max > 3}} {{puts a}}\n}}\n"
        )
    };
    check(&linked("$param"), &[]);
    check_line(&linked("[gets stdin]"), "4");

    let copies = |value: &str| {
        let mut source = format!(
            "namespace eval ::graph {{}}\nproc ::graph::cut {{G Uvar param}} {{\n    \
             upvar $Uvar U\n    set v0 {value}\n    foreach v [$G nodes] {{}}\n"
        );
        for at in 1..8 {
            let _ = writeln!(
                source,
                "    set v{at} $v{}\n    foreach v [$G nodes] {{}}",
                at - 1
            );
        }
        source + "    if {$v7 > $param} {puts a}\n}\n"
    };
    check(&copies("$param"), &[]);
    check_line(&copies("[gets stdin]"), "20");
}

/// SSA keeps the arms of a `switch -glob` inside one statement.
#[test]
fn a_value_an_opaque_switch_arm_sets_is_followed() {
    let program = |arm: &str, read: &str| {
        format!(
            "proc p {{c}} {{\nset s [gets stdin]\nset a 0\n\
             switch -glob -- $c {{ q* {{ {arm} }} }}\n{read}\n}}\n"
        )
    };
    for read in ["if {$a} {puts x}", "eval $a"] {
        for arm in [
            "set a 1",
            "set a $c",
            "append a x",
            "set a [string length $s]",
        ] {
            check(&program(arm, read), &[]);
        }
        for arm in [
            "set a [gets stdin]",
            "gets stdin a",
            "set a $s",
            "append a $s",
        ] {
            check_line(&program(arm, read), "5");
        }
    }
}

#[test]
fn a_value_held_when_an_opaque_switch_arm_ends_early_is_kept() {
    let program = |around: &str, arm: &str| {
        format!(
            "proc p {{c d}} {{\nset s [gets stdin]\nset a clean\n\
             {around} {{ switch -glob -- $c {{ q* {{ {arm} }} }} }}\neval $a\n}}\n"
        )
    };
    for (around, arm) in [
        ("foreach i {1}", "set a $s; break; set a clean"),
        ("foreach i {1}", "set a $s; continue; set a clean"),
        ("foreach i {1}", "set a $s; if {$d} {break}; set a clean"),
        ("catch", "set a $s; error x; set a clean"),
        ("catch", "set a $s; incr d; set a clean"),
    ] {
        check_line(&program(around, arm), "5");
    }
    for around in ["foreach i {1}", "catch"] {
        check(&program(around, "set a $s; set a clean"), &[]);
    }
}
