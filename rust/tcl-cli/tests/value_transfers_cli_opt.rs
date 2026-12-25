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

//! The value-transfer design's `tcl opt` witnesses: what the shipped
//! binary rewrites, keeps and prints, under each release, against tclsh.
//! Shared helpers live in `common/mod.rs`.

mod common;

#[path = "common/reports.rs"]
mod reports;

#[path = "common/rewrite.rs"]
mod rewrite;

use common::{RELEASES, absent_config_home, run_tcl, run_tclsh_file, tclshs_from};
use reports::{diagnostics_at, run_tclsh};
use rewrite::{opt_under, rewrite_behaves_alike, rewrite_behaves_alike_under, statements_of};
use std::fmt::Write as _;
use std::path::Path;

#[test]
fn string_is_double_folds_under_the_selected_release() {
    let source = "puts [string is double 09]\nputs [string is double 0x1p3]\n";
    for (series, tclsh) in tclshs_from("8.4") {
        rewrite_behaves_alike(source, series, &tclsh);
    }
}

/// Direct forwarding must preserve the compiled increment dispatch chosen by
/// Tcl, whether the candidate edit changes the amount, the head, or both.
#[test]
fn direct_increment_forwarding_preserves_dispatch() {
    let programs = [
        "rename incr plus\nproc p {} {set n 9223372036854775807; set d 1; plus n $d; puts $n}\np\n",
        "proc p {} {set n 9223372036854775807; set d 1; set cmd incr; $cmd n $d; puts $n}\np\n",
        "proc p {} {set n 9223372036854775807; set cmd incr; $cmd n 1; puts $n}\np\n",
        "proc p {} {set n 9223372036854775807; set d 1; incr n $d; puts $n}\np\n",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for source in programs {
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            let optimised = run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                "off",
                "--enable",
                "O102",
                "--dialect",
                &format!("tcl{series}"),
            ]);
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
        }
    }
}

#[test]
fn direct_interpolation_keeps_dynamic_increment_heads() {
    let programs = [
        (
            "proc p {} {set n 9223372036854775807; set prefix in; \"${prefix}cr\" n 1; puts $n}\np\n",
            false,
        ),
        (
            "proc p {} {set n 9223372036854775807; set argv {incr n 1}; {*}$argv; puts $n}\np\n",
            true,
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        let dialect = format!("tcl{series}");
        for (source, expands) in programs {
            if expands && series == "8.4" {
                continue;
            }
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            let optimised = run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                "off",
                "--enable",
                "O100",
                "--dialect",
                &dialect,
            ]);
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
        }
        let control = "proc p {} {set d 42; puts \"value=$d\"}\np\n";
        let optimised = run_tcl(&[
            "opt",
            "--source",
            control,
            "--profile",
            "off",
            "--enable",
            "O100",
            "--dialect",
            &dialect,
        ]);
        assert!(
            optimised.contains("puts \"value=42\""),
            "tclsh{series}:\n{optimised}"
        );
    }
}

/// `tcl opt --profile full --dialect tcl8.6` forwards program
/// (3)'s constant return into its call site (O100 / O103).
#[test]
fn opt_forwards_program_three() {
    let out = run_tcl(&[
        "opt",
        "--source",
        "proc p {} {set n 1; incr n; incr n 2; return $n}\nputs [p]",
        "--profile",
        "full",
        "--dialect",
        "tcl8.6",
    ]);
    assert!(out.contains("puts 4"), "{out}");
}

/// A value-position cell update whose read the host statement does
/// not hold keeps its store — `set n 1` stays ahead of `set result [incr
/// n]` rather than being read by a join the optimiser cannot see through.
#[test]
fn opt_keeps_the_store_behind_a_nested_increment() {
    let out = run_tcl(&[
        "opt",
        "--source",
        "proc p {} {set n 1; set result [incr n]; puts $result; puts $n}\np",
        "--profile",
        "full",
        "--dialect",
        "tcl8.6",
    ]);
    assert!(out.contains("set n 1"), "{out}");
}

/// A command in an array index, or in quotes that open on a brace, writes what
/// it writes: a later read keeps its own value (#3295).
#[test]
fn a_write_in_an_array_index_or_a_braced_quote_is_seen_3295() {
    for body in [
        "puts $a([incr i]); puts $i",
        "puts ${i}$a([incr i]); puts $i",
        "puts $a($b([incr i])); puts $i",
        "puts [string length $a([incr i])]; puts $i",
        "catch {puts $a([incr i])}; puts $i",
        "set z $a([incr i]); puts $i",
        "set z \"q$a([incr i])\"; puts $i",
        "foreach e $a([incr i]) {puts $i}",
        "set z [expr {$a([incr i])}]; puts $i",
        "if {$a([incr i]) == 1} {puts yes}; puts $i",
        "while {$a([incr i]) != 2} {}; puts $i",
        "puts \"{[incr i]}\"; puts $i",
        "puts \"{$a([incr i])}\"; puts $i",
        "set z \"{[incr i]}\"; puts $i",
        "if {\"{[incr i]}\" eq {x}} {}; puts $i",
        "puts {$a([incr i])}; puts $i",
        "set z [expr {\"{[incr i]}\"}]; set z 2; puts $i$z",
        "set z [expr {\"{[set i 7]}\"}]; set z 2; puts $i$z",
        "set z [expr {\"{[incr i]}\" eq {x}}]; puts [expr {$i + 1}]; puts $z",
        "puts [expr {[clock seconds] < 0 ? $a([set i 1]) : 0}]; puts $i",
        "set z [expr {[clock seconds] < 0 && $a([set i 1])}]; puts $i",
        "if {[clock seconds] < 0 && $a([set i 1])} {}; puts $i",
    ] {
        let source = format!(
            "array set a {{1 1 2 2}}\narray set b {{1 1}}\n\
             proc p {{}} {{global a b; set i 0; {body}}}\np\n"
        );
        rewrites_that_behave_alike(&source, &[]);
    }
}

/// A braced argument is data: the brackets in it write nothing, unless the
/// command evaluates the word in this frame (#3295).
#[test]
fn brackets_in_a_braced_argument_write_only_where_they_run_3295() {
    for body in [
        "puts {[set i 7]}; puts $i",
        "puts {{[set i 7]}}; puts $i",
        "show {[set i 7]}; puts $i",
        "show {{[set i 7]}}; puts $i",
        "eval puts {{[set i 7]}}; puts $i",
        "regsub a abc {[set i 7]} z; puts $z$i",
        "regsub a abc {{[set i 7]}} z; puts $z$i",
        "array set q {a [set i 7]}; puts $i$q(a)",
        "lsort -command {order [set i 7]} {b a}; puts $i",
        "run {puts [set i 7]}; puts $i",
        "subst {[set i 7]}; puts $i",
        "subst {{[set i 7]}}; puts $i",
        "expr {[set i 7]}; puts $i",
        "catch {puts [set i 7]}; puts $i",
        "catch {puts {[set i 7]}}; puts $i",
        "eval {puts [set i 7]}; puts $i",
    ] {
        let source = format!(
            "proc show s {{puts <$s>}}\nproc run s {{uplevel 1 $s}}\n\
             proc order args {{return 1}}\nproc p {{}} {{set i 0; {body}}}\np\n"
        );
        rewrites_that_behave_alike(&source, &[]);
    }
}

/// A renamed read-modify-write still reads the incoming cell and changes the
/// value observed by the next command, for both call and assignment hosts.
#[test]
fn renamed_nested_increment_preserves_liveness() {
    let programs = [
        "namespace eval ns {}\nrename incr ns::plus\n\
         proc ::ns::p {} {set unused 33; set n 41; puts [plus n]; puts $n}\nns::p\n",
        "namespace eval ns {}\nrename incr ns::plus\n\
         proc ::ns::p {} {set n 41; set result [plus n]; puts $result; puts $n}\nns::p\n",
        "interp alias {} plus {} incr n\nproc p {} {set n 41; puts [plus]; puts $n}\np\n",
        "namespace eval ns {}\n\
         proc ::ns::p {} {set n 41; puts [rename ::incr ::ns::plus][plus n]; puts $n}\nns::p\n",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for source in programs {
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            assert_eq!(original.stdout, b"42\n42\n", "tclsh{series}: {source}");

            let optimised = statements_of(&opt_under(source, series));
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
            assert!(!optimised.contains("set unused 33"), "{optimised}");
        }
    }
}

/// #3230: the same holds where the substitution sits in a condition, a skipped
/// operand's included: the cell keeps its value when the update never runs.
#[test]
fn renamed_increment_in_a_condition_preserves_liveness() {
    let programs = [
        (
            "proc p {} {set unused 33; set n 41; if {[plus n] > 0} {puts yes}; puts $n}\np\n",
            "yes\n42\n",
        ),
        (
            "proc p {x} {set unused 33; set n 41; \
             if {$x} {puts a} elseif {[plus n] > 0} {puts b}; puts $n}\np 0\np 1\n",
            "b\n42\na\n41\n",
        ),
        (
            "proc p {} {set unused 33; set n 0; while {[plus n] < 5} {}; puts $n}\np\n",
            "5\n",
        ),
        (
            "proc p {x} {set unused 33; set n 41; if {$x || [plus n]} {puts $n}}\np 0\np 1\n",
            "42\n41\n",
        ),
        (
            "interp alias {} bump {} plus n\n\
             proc p {} {set unused 33; set n 41; if {[bump] > 0} {puts yes}; puts $n}\np\n",
            "yes\n42\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (body, expected) in programs {
            let source = format!("rename incr plus\n{body}");
            let original = run_tclsh_file(Path::new(&tclsh), &source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            assert_eq!(
                original.stdout,
                expected.as_bytes(),
                "tclsh{series}: {source}"
            );

            let optimised = statements_of(&opt_under(&source, series));
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
            assert!(!optimised.contains("set unused 33"), "{optimised}");
        }
    }
}

/// #3230: O125 moves no store past a renamed update, whichever word or
/// condition runs it, and still sinks a store where no substitution runs one.
#[test]
fn a_store_does_not_sink_past_a_renamed_increment() {
    let kept = [
        ("if {[plus n]} {puts $n}", "42\n42\n"),
        ("if {[plus n]} {if {$n > 0} {puts $n}}", "42\n42\n"),
        ("switch [plus n] {42 {puts $n}}", "42\n42\n"),
        (
            "if {$x} {set y [plus n]; puts $n} else {puts $n}",
            "41\n42\n",
        ),
        ("if {$x} {while {[plus n] < 50} {}; puts $n}", "50\n"),
        ("if {$x} {puts $n}; set y [plus n]; puts $y", "42\n41\n42\n"),
        (
            "if {$x} {set y [plus n]; puts $y}; catch {if {[info exists n]} {puts e}}",
            "e\n42\ne\n",
        ),
        ("set k -3; if {$x} {while {[plus k]} {}; puts $k}", "0\n"),
        ("catch {set k 1; if {[plus k]} {puts $k}}", "2\n2\n"),
        (
            "switch -glob -- $x {* {set k 1; if {[plus k]} {puts $k}}}",
            "2\n2\n",
        ),
    ];
    let sunk = ("if {$x} {puts $n} else {plus m; puts $m}", "8\n41\n");
    for (series, tclsh) in tclshs_from("8.4") {
        for (body, expected) in kept.into_iter().chain([sunk]) {
            let source =
                format!("rename incr plus\nproc p {{x}} {{set m 7; set n 41; {body}}}\np 0\np 1\n");
            let original = run_tclsh_file(Path::new(&tclsh), &source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            assert_eq!(
                original.stdout,
                expected.as_bytes(),
                "tclsh{series}: {source}"
            );

            let optimised = statements_of(&opt_under(&source, series));
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
            assert_eq!(
                optimised.contains("if {$x} {set n 41; puts $n}"),
                body == sunk.0,
                "tclsh{series}:\n{optimised}"
            );
        }
    }
}

/// #3235's programs, each with whether O125 may sink its store. `N` and `A`
/// become variables of the program's own: sinks of one name in two
/// procedures cancel each other.
fn sink_programs() -> Vec<(String, bool)> {
    const READ: &str = "if {$x} {puts $N}";
    let after = [
        "while {[incr N] < 44} {puts loop}",
        "set y [incr N]; puts $y",
        "catch {set y [incr N]; error x}; puts $y",
        "return [incr N]",
        "foreach i [list [incr N] 2] {puts $i}",
        "for {set i [incr N]} {$i < 44} {incr i} {puts $i}",
        "if {[incr N] > 5} {puts big}",
        "switch [incr N] 42 {puts yes} default {puts no}",
        "expr {[incr N]}",
        "set m 0; incr m [incr N]; puts $m",
        "set y \"v=[set N]\"; puts $y",
        "set y [format %s \"a[set N]\"]; puts $y",
        "set y [catch {unset N}]; puts $y",
        "set y [uplevel 0 {set N}]; puts $y",
        "set y [eval {set N}]; puts $y",
        "catch {set N 5; error x}; puts $N",
        "catch {error x; set N 5}; puts $N",
    ]
    .map(|later| format!("set N 41; {READ}; {later}"));
    let elsewhere = [
        "set N 41; if {$x} {puts $N} else {while {[incr N] < 44} {puts loop}}",
        "set N 41; if {$x} {puts $N} elseif {$x == 0} {set y [set N]; puts $y}",
        "set N 41; switch $x 1 {puts $N} default {set y [incr N]; puts $y}",
        "set N 41; switch -glob -- $x 1* {puts $N} default {set y [incr N]; puts $y}",
        "set N 41; switch -glob -- $x 1* {set y [set N]; puts $y; puts $N}",
        "set N 41; switch -glob -- $x 1* {puts $N}; set y [incr N]; puts $y",
        "set N 41; if {$x} {set y [set N]; puts $y; puts $N}",
        "set N 41; if {$x} {catch {set y [info exists N]}; puts $y; puts $N}",
        "set N 41; if {$x < 2} {if {$x} {puts $N}; set y [set N]; puts $y}",
        "foreach i {1} {set N 41; if {$x} {puts $N}}; puts $N",
        "foreach i {1 2} {if {$i == 1} {set N 41; if {$x} {puts $N}} else {puts $N}}",
        "set N 1; foreach i {1 2} {puts $N; set N 41; if {$x} {puts $N}}",
        "set N 1; while {$N < 9} {set N 41; if {$x} {puts $N}}; puts end",
        "catch {set N 41; if {$x} {puts $N}}; puts $N",
        "set A(k) 41; if {$x} {puts $A(k)}; set y [incr A(k)]; puts $y",
        "set A(k) 41; if {$x} {puts $A(k)}; set y [array get A]; puts $y",
        "set A(k) 41; if {$x} {puts $A(k)}; set i k; set y [set A($i)]; puts $y",
        "set A(k) 41; set i k; if {$x} {puts $A(k)} else {puts $A($i)}",
        "foreach i {1} {set A(k) 41; if {$x} {puts $A(k)}}; puts $A(k)",
    ]
    .map(str::to_owned);
    let sunk = [
        "set N 41; if {$x} {puts $N}; puts z",
        "set N 41; if {$x} {puts $N; set y [incr N]; puts $y}; puts z",
        "set N 41; if {$x} {puts $N; while {$N < 43} {puts $N; incr N}}",
        "foreach i {1 2} {set N 41; if {$x} {puts $N}}; puts z",
        "set N 41; switch -glob -- $x 1* {puts $N} default {puts z}",
        "set A(k) 41; if {$x} {puts $A(k)}; puts z",
    ]
    .map(str::to_owned);
    after
        .into_iter()
        .chain(elsewhere)
        .map(|body| (body, false))
        .chain(sunk.into_iter().map(|body| (body, true)))
        .enumerate()
        .map(|(index, (body, sinks))| {
            let body = body
                .replace('N', &format!("n{index}"))
                .replace('A', &format!("a{index}"));
            (body, sinks)
        })
        .collect()
}

/// #3235: O125 keeps a store that anything outside its target reads: a later
/// statement, another arm, an enclosing script or the next loop iteration.
#[test]
fn a_store_does_not_sink_away_from_another_read() {
    let programs = sink_programs();
    let mut source = String::new();
    for (index, (body, _)) in programs.iter().enumerate() {
        let _ = writeln!(source, "proc p{index} {{x}} {{{body}}}");
    }
    for index in 0..programs.len() {
        let _ = writeln!(
            source,
            "puts \"{index} [p{index} 0]\"\nputs \"{index} [p{index} 1]\""
        );
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let original = run_tclsh_file(Path::new(&tclsh), &source).expect("run original");
        assert!(
            original.success() && original.stderr.is_empty(),
            "{original:?}"
        );
        let optimised = statements_of(&run_tcl(&[
            "opt",
            "--source",
            &source,
            "--profile",
            "off",
            "--enable",
            "O125",
            "--dialect",
            &format!("tcl{series}"),
        ]));
        for (index, (body, sinks)) in programs.iter().enumerate() {
            let proc = optimised
                .lines()
                .find(|line| line.starts_with(&format!("proc p{index} ")))
                .expect("each procedure keeps its line");
            let moved = [
                format!("{{set n{index} 41; puts $n{index}"),
                format!("{{set a{index}(k) 41; puts $a{index}(k)"),
            ]
            .iter()
            .any(|sink| proc.contains(sink));
            assert_eq!(moved, *sinks, "tclsh{series}: {body}\n{proc}");
        }
        let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
        assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
    }
}

/// Runs `source` and its `opt` rewrite under every release, asserts they
/// behave alike, and returns each rewrite with its release.
fn rewrites_that_behave_alike(source: &str, options: &[&str]) -> Vec<(&'static str, String)> {
    tclshs_from("8.4")
        .into_iter()
        .map(|(series, tclsh)| {
            let dialect = format!("tcl{series}");
            let mut args = vec!["opt", "--source", source, "--dialect", &dialect];
            args.extend(options);
            let optimised = statements_of(&run_tcl(&args));
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
            (series, optimised)
        })
        .collect()
}

/// #3244: a store whose `$n` reads were all propagated stays when a
/// substitution in a quoted word or a braced body reads it by name.
#[test]
fn a_propagated_store_stays_for_a_by_name_read_in_a_nested_word() {
    let kept = [
        r#"puts "v=[set N]"; puts $N"#,
        r#"puts "$N [set N]""#,
        "if {$x} {puts [set N]; puts $N}",
        r#"if {$x} {puts "$N [set N]"}"#,
        "if {$x} {puts [info exists N]; puts $N}",
        "if {$x} {puts [expr {[set N] + 1}]; puts $N}",
        "if {$x} {puts [eval {set N}]; puts $N}",
        "if {$x} {puts [subst {[set N]}]; puts $N}",
        "if {$x} {puts [string trim \"]\" {]}][set N]; puts $N}",
        "if {$x} {puts [set \"N\"]; puts $N}",
        "if {$x} {foreach i {1} {puts [set N]}; puts $N}",
        "catch {puts $N; error [set N]} m; puts $m",
        "foreach i {1} {puts [set N]; puts $N}",
        "set i 0; while {$i < 1} {puts [set N]; puts $N; incr i}",
        "switch $x 1 {puts [set N]; puts $N}",
        "switch $x {1 {puts [set N]; puts $N}}",
        "switch -glob -- $x 1* {puts [set N]; puts $N}",
        "switch -glob -- $x 1* {puts $N} default {puts [set N]}",
        "switch -glob -- $x 1* {if {[info exists N]} {puts $N}}",
        "switch -regexp -- $x 1 {puts [set N]; puts $N}",
    ];
    let dropped = [
        r#"puts "N=$N""#,
        "if {$x} {puts $N}",
        r#"if {$x} {puts "N is $N"}"#,
        r#"puts "[string length abc] N $N""#,
        r#"switch -glob -- $x 1* {puts $N} default {puts "N $N"}"#,
    ];
    let programs: Vec<String> = kept
        .iter()
        .chain(&dropped)
        .enumerate()
        .map(|(index, body)| body.replace('N', &format!("n{index}")))
        .collect();
    let mut source = String::new();
    for (index, body) in programs.iter().enumerate() {
        let _ = writeln!(
            source,
            "proc p{index} {{x}} {{\nset n{index} 41\nputs a\n{body}\n}}"
        );
        let _ = writeln!(source, "p{index} 0\np{index} 1");
    }
    for (series, optimised) in rewrites_that_behave_alike(&source, &["--profile", "full"]) {
        for (index, body) in programs.iter().enumerate() {
            assert_eq!(
                optimised.contains(&format!("set n{index} 41")),
                index < kept.len(),
                "tclsh{series}: {body}\n{optimised}"
            );
        }
    }
}

/// #3244: the one bareword a propagated store may leave is its own target, so
/// a quoted or braced target does not hide a by-name read.
#[test]
fn a_store_with_a_quoted_target_stays_for_a_by_name_read() {
    let source = r#"proc quoted {} {set "q" 41; puts a; puts "v=[set q]"; puts $q}
proc braced {} {set {b} 41; puts a; puts "v=[set b]"; puts $b}
proc nested {x} {set "n" 41; puts a; if {$x} {puts [set n]; puts $n}}
quoted
braced
nested 1
"#;
    for (series, optimised) in rewrites_that_behave_alike(source, &["--profile", "full"]) {
        for store in [r#"set "q" 41"#, "set {b} 41", r#"set "n" 41"#] {
            assert!(optimised.contains(store), "tclsh{series}: {optimised}");
        }
    }
}

/// #3281: a command's words are substituted before it writes, so the store
/// feeding a word stays when the command writes the same variable.
#[test]
fn a_store_stays_for_a_command_that_reads_and_writes_its_variable() {
    let bodies = [
        "set N abc; regsub b $N X N; puts $N",
        "set N abc; regsub -all {b} ${N} X N; puts $N",
        "set N abc; regsub b [string toupper $N] X N; puts $N",
        "set N abc; regsub b $N X N; regsub c $N Y N; puts $N",
        "set N abc; set o $N; regsub b $o X o; puts $o$N",
        "set N 1; set M 2; foreach {N M} [list $M $N] break; puts $N$M",
        "if {[info commands lassign] ne {}} {set N {1 2}; lassign $N M N; puts $M$N}",
        "set N abc; regsub b [set N xbx]$N Y N; puts $N",
        "set N {set M 3}; catch $N N; puts $N",
        "set b break; set N 1; set M 2; foreach {N M} [list $M $N] $b; puts $N$M",
    ];
    let mut source = String::new();
    for (index, body) in bodies.iter().enumerate() {
        let body = body
            .replace('N', &format!("n{index}"))
            .replace('M', &format!("m{index}"));
        let _ = writeln!(source, "proc p{index} {{}} {{{body}}}\np{index}");
    }
    let _ = writeln!(
        source,
        "proc dead {{}} {{set gone 1; regsub b xbx X gone; puts $gone}}\ndead"
    );
    for (series, optimised) in rewrites_that_behave_alike(&source, &["--profile", "full"]) {
        assert!(
            !optimised.contains("set gone 1"),
            "tclsh{series}: {optimised}"
        );
    }
}

/// Every read in a `return` value keeps its store: one in an array index, in
/// quotes that open on a brace, or in an expression a nested command takes
/// (#3337, #3368).
#[test]
fn a_read_in_a_return_value_keeps_its_store_3368() {
    for value in [
        "$a($k)",
        "\"v$a($k)\"",
        "$a($b($k))",
        "$a([string length $k])",
        "$a([expr {$k}])",
        "\"{$k}\"",
        "\"{$a($k)}\"",
        "[string length $a($k)]",
        "[g [expr {$k + 1}]]",
        "[format %d [expr {$k + 1}]]",
        "\"v[expr {$k + 1}]\"",
        "[g [format %d [expr {$k + 1}]]]",
    ] {
        for body in [
            format!("if {{$k <= 0}} {{return $k}}; set k 1; return {value}"),
            format!("set k 1; return {value}\nreturn $k"),
            format!("if {{$k > 5}} {{set k 3}} else {{set k 1}}; return {value}"),
            format!("set n $k; set k 0; while {{$n > 0}} {{incr n -1; set k 1}}; return {value}"),
            format!("foreach k {{3 1}} {{}}; return {value}"),
        ] {
            let source = format!(
                "array set a {{1 one 3 three}}\narray set b {{1 1}}\nproc g x {{return $x}}\n\
                 proc p k {{global a b; {body}}}\nputs [p 3]\n"
            );
            rewrites_that_behave_alike(&source, &[]);
        }
    }
}

/// A loop's list and an `incr` amount read what a nested expression reads
/// (#3368).
#[test]
fn a_read_in_a_loop_list_or_an_amount_keeps_its_store_3368() {
    for value in [
        "[g [expr {$k - 1}]]",
        "[expr {$k + 1}]",
        "\"1[g [expr {$k - 1}]]\"",
        "[g [g [expr {$k + 1}]]]",
    ] {
        for body in [
            format!("foreach q {value} {{puts $q}}"),
            format!("foreach a {{1 2}} b {value} {{puts $a$b}}"),
            format!("foreach k {value} {{puts $k}}"),
            format!("dict for {{a b}} [list x {value}] {{puts $a$b}}"),
            format!("puts [lmap q {value} {{set q}}]"),
            format!("set z 1; incr z {value}; puts $z"),
        ] {
            let source = format!(
                "proc g x {{return $x}}\n\
                 proc p k {{if {{$k == 9}} {{return z}}; set k 1; {body}; return}}\nputs [p 3]\n"
            );
            for (series, tclsh) in tclshs_from("8.6") {
                rewrite_behaves_alike(&source, series, &tclsh);
            }
        }
    }
}

/// A variable name written with escapes is the variable Tcl reads it as
/// (#3372, #3375, #3383).
#[test]
fn an_escaped_variable_name_is_that_variable_3372() {
    for body in [
        r"set n 1; set \x6e 5; return $n",
        r"set n 1; set \156 5; return $n",
        r"set n 1; incr \x6e; return $n",
        r#"set n 1; append "\x6e" 5; return $n"#,
        r"set n 1; unset \x6e; return [info exists n]",
        r"set n 1; puts [set \x6e]; set n 4; return $n",
        r"set n 1; return [info exists \x6e]",
        r"set n 1; if {[info exists \x6e]} {return y}; return z",
        r"set n 1; foreach {\x6e m} {5 6} {}; return $n",
        r"set n 1; set z [set \x6e 5]; return $n",
        r"set n 1; catch {error x} \x6e; return $n",
        r"set n 1; regsub a abc b \x6e; return $n",
        r"set n 1; upvar 0 \x6e m; set m 5; return $n",
        r"global \x6e; set n 1; return $::n",
        r"set n 1; for {set \x6e 3} {$n < 5} {incr \x6e} {}; return $n",
        r"set {a b} 1; append a\ b c; return ${a b}",
        r"set v(x\ y) [expr {1 + 2}]; return $v(x\ y)",
        r"set a\{b [expr {1 + 2}]; return [set a\{b]",
        r"set {a$b} 1; set z [set a\$b]; return $z",
        r"set a(b) 1; set a(\x62) 5; return $a(b)",
        r"set a(b) 1; set z $a(\x62); return $z",
        r"set {a(x y)} 1; set z $a(x\ y); return $z",
        r"set {a(x y)} 1; set a(x\ y) 5; return $a(x\ y)",
        r"set \x3a:g 5; return $::g",
        r"set n 1; se\x74 n 5; return $n",
    ] {
        rewrites_that_behave_alike(&format!("proc p {{}} {{{body}}}\nputs [p]\n"), &[]);
    }
}

/// #3087: O125 moves no store past a write in a substitution, to the store's
/// variable in a nested decision's header or to a variable its value reads.
#[test]
fn a_store_does_not_sink_past_a_write_in_a_nested_substitution() {
    let kept = [
        "set N $c; if {$c} {if {[incr c] > 1} {puts $N}}",
        "set N $c; if {$c} {set y [incr c]; puts $N}",
        "set N 2$c; if {$c} {if {[set c 9] > 1} {puts $N}}",
        "set N $c; if {$c} {while {[incr c] < 5} {}; puts $N}",
        "set N $c; if {$c} {switch -- [incr c] 2 {puts $N} default {puts -$N}}",
        "set N $c; if {$c} {catch {set y [incr c]}; puts $N}",
        "set N $c; if {$c} {puts [eval {set c 9}]; puts $N}",
        "set a(k) $c; set N $a(k); if {$c} {puts [array set a {k 9}]; puts $N}",
        "set a(k) $c; set N [expr {$a(k)}]; if {$c} {array set a {k 9}; puts $N}",
    ];
    // Moved, but no further than the decision whose header writes.
    let above = [
        "set N $c; if {$c} {if {[set N 9] > 5} {puts $N}}",
        "set N $c; if {$c} {if {$c < 9} {if {[set N 9] > 5} {puts $N}}}",
        "set N $c; if {$c == 7} {puts seven} elseif {$c} {if {[set N 9] > 5} {puts $N}}",
        "set N $c; if {$c} {if {$c == 7} {puts seven} elseif {[incr N] > 2} {puts $N}}",
    ];
    let below = [
        "set N $c; if {$c} {if {$c > 2} {puts $N}}",
        "set N $c; if {$c} {if {[string length $c] > 0} {puts $N}}",
        "set N $c; if {$c} {set y [incr z]; if {$c > 2} {puts $N}}",
        "set N $c; if {$c} {if {$c > 2} {puts $N; puts [expr {1 + $c}]}}",
    ];
    let programs: Vec<String> = kept
        .iter()
        .chain(&above)
        .chain(&below)
        .enumerate()
        .map(|(index, body)| body.replace('N', &format!("n{index}")))
        .collect();
    let mut source = String::new();
    for (index, body) in programs.iter().enumerate() {
        let _ = writeln!(source, "proc p{index} {{c}} {{set z 0; {body}}}");
        let _ = writeln!(source, "p{index} 0\np{index} 1\np{index} 3");
    }
    let options = ["--profile", "off", "--enable", "O125"];
    for (series, optimised) in rewrites_that_behave_alike(&source, &options) {
        for (index, body) in programs.iter().enumerate() {
            let line = optimised
                .lines()
                .find(|line| line.starts_with(&format!("proc p{index} ")))
                .expect("each procedure keeps its line");
            let beside_the_read = line.contains(&format!("; puts $n{index}"))
                && !line.contains(&format!("{{set z 0; set n{index}"));
            if index < kept.len() {
                assert!(line.contains(body.as_str()), "tclsh{series}: {line}");
            } else {
                let sinks_to_the_read = index >= kept.len() + above.len();
                assert_eq!(beside_the_read, sinks_to_the_read, "tclsh{series}: {line}");
            }
        }
    }
}

/// #2822: a read-modify-write inside a substitution observes an earlier
/// store to the selected element, even when the key is computed.
#[test]
fn computed_key_read_modify_write_keeps_the_element_store() {
    let programs = [
        (
            "proc p {k} { set a(x) 1; puts [incr a($k)] }\np x\n",
            "2\n",
            true,
        ),
        (
            "proc p {k} { set a(x) 1; set r [lappend a($k) y]; puts $r }\np x\n",
            "1 y\n",
            true,
        ),
        (
            "proc p {k} { set a(x) 1; set r [append a($k) y]; puts $r }\np x\n",
            "1y\n",
            true,
        ),
        (
            "proc p {k} { set a(x) 1; puts [incr \"a($k)\"] }\np x\n",
            "2\n",
            true,
        ),
        (
            "proc p {k} { set a(x) 1; incr a($k); puts $a(x) }\np x\n",
            "2\n",
            true,
        ),
        (
            "proc p {} { set a(x) 1; puts [lappend a(y) y] }\np\n",
            "y\n",
            false,
        ),
        (
            "proc p {} { set a(x) 1; puts [lappend {a($k)} y] }\np\n",
            "y\n",
            false,
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, printed, store_used) in programs {
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "{original:?}"
            );
            assert_eq!(
                original.stdout,
                printed.as_bytes(),
                "tclsh{series}: {source}"
            );

            let optimised = statements_of(&opt_under(source, series));
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
            assert_eq!(optimised.contains("set a(x) 1"), store_used, "{optimised}");

            let warnings = diagnostics_at(source, &format!("tcl{series}"), &[]);
            assert_eq!(
                warnings.iter().any(|(_, _, code)| code == "W211"),
                !store_used,
                "{series}: {source}\n{warnings:?}",
            );
        }
    }
}

/// A known array name may contain spaces or punctuation, and some updates
/// can create their array when it is absent.
#[test]
fn computed_key_updates_observe_stores_and_can_create_arrays() {
    let source = "proc p {k} {\n    set a-b(x) 1\n    set {a b(x)} 1\n    \
                  puts [incr a-b($k)]\n    puts [incr \"a b($k)\"]\n    \
                  puts [append new($k) y]\n}\np x\n";
    let optimised = opt_under(source, "8.6");
    assert!(optimised.contains("set a-b(x) 1"), "{optimised}");
    assert!(optimised.contains("set {a b(x)} 1"), "{optimised}");
    let warnings = diagnostics_at(source, "tcl8.6", &[]);
    assert!(
        !warnings
            .iter()
            .any(|(_, _, code)| matches!(code.as_str(), "W210" | "W211")),
        "{warnings:?}"
    );
}

/// #2410: a procedure that hands a callee a name the callee writes through
/// `upvar 1` writes that variable, and a `::` spelling or the caller's own
/// `upvar #0` alias makes it a global, so the top level keeps `set g 1` and
/// reads `g` after the call rather than forwarding the stale value.
#[test]
fn opt_sees_a_global_a_callee_writes_through_a_caller_link() {
    let bump = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n";
    let twice = "proc twice {name} {upvar 1 $name w; bump w; bump w}\n";
    let programs = [
        (
            "set g 1\nproc c {} {bump ::g; return $::g}\nputs [c]\nputs $g\n",
            "2\n2\n",
        ),
        ("set g 1\nproc c {} {bump ::g}\nc\nputs $g\n", "2\n"),
        (
            "set g 1\nproc c {} {upvar #0 g x; bump x}\nc\nputs $g\n",
            "2\n",
        ),
        ("set g 1\nproc c {} {twice ::g}\nc\nputs $g\n", "3\n"),
        (
            "set g 1\nproc c {} {set r [bump ::g]; return $r}\nc\nputs $g\n",
            "2\n",
        ),
        ("set g 1\nproc c {} {global g; bump g}\nc\nputs $g\n", "2\n"),
        ("set g 1\nbump ::g\nputs $g\n", "2\n"),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, printed) in programs {
            let source = format!("{bump}{twice}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {program}"
            );
            let optimised = rewrite_behaves_alike(&source, series, &tclsh);
            assert!(optimised.contains("set g 1"), "tclsh{series}:\n{optimised}");
        }
    }
}

/// #3001 (C52): `ns::inc` writes `::ns::n` through `variable n`, which a
/// caller's own local `n` is not, so the caller's `return $n` folds whether
/// the call is a command, a substitution or a condition. A caller that links
/// its `n` to an outer cell, by any alias or by a runtime-chosen name, keeps
/// reading it.
#[test]
fn opt_folds_a_local_that_a_namespace_callee_cannot_reach() {
    let callees = "namespace eval ns {\n    variable n 0\n    proc inc {} {variable n; incr n}\n}\n\
                   proc inc2 {} {global n; incr n}\n";
    let programs = [
        (
            "proc q {} {set n 1; ns::inc; return $n}\nputs [q]\n",
            "1\n",
            true,
            "8.4",
        ),
        (
            "proc q {} {set n 1; set r [ns::inc]; return $n}\nputs [q]\n",
            "1\n",
            true,
            "8.4",
        ),
        (
            "proc q {} {set n 1; if {[ns::inc]} {}; return $n}\nputs [q]\n",
            "1\n",
            true,
            "8.4",
        ),
        (
            "namespace eval ns {proc r {} {variable n; set n 1; inc; return $n}}\nputs [ns::r]\n",
            "2\n",
            false,
            "8.4",
        ),
        (
            "proc q {} {upvar #0 ns::n n; set n 1; ns::inc; return $n}\nputs [q]\n",
            "2\n",
            false,
            "8.4",
        ),
        (
            "proc q {} {global n; set n 1; inc2; return $n}\nputs [q]\n",
            "2\n",
            false,
            "8.4",
        ),
        (
            "proc q {} {namespace upvar ns n n; set n 1; ns::inc; return $n}\nputs [q]\n",
            "2\n",
            false,
            "8.5",
        ),
        (
            "proc q {{l n}} {namespace upvar ns n $l; set n 1; ns::inc; return $n}\nputs [q]\n",
            "2\n",
            false,
            "8.5",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, printed, folds, from) in programs {
            if series < from {
                continue;
            }
            let source = format!("{callees}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {program}"
            );
            let optimised = rewrite_behaves_alike(&source, series, &tclsh);
            assert_eq!(
                optimised.contains("return 1}"),
                folds,
                "tclsh{series}:\n{optimised}"
            );
        }
    }
}

/// #3168: a call the optimiser cannot resolve to a known body may link the
/// caller's local to a global through `uplevel 1`, so its local stays live.
#[test]
fn opt_keeps_a_local_that_an_unresolved_call_may_link() {
    let callees =
        "proc linkg {} {uplevel 1 {global n}}\nproc ginc {} {global n; incr n}\nset ::n 0\n";
    let oo = "oo::class create C {method l {} {uplevel 1 {global n}}; forward l2 my l}\n";
    let programs = [
        (
            "proc q {} {set c linkg; $c; set n 1; ginc; return $n}\nputs [q]\n",
            "8.4",
        ),
        (
            "proc q {} {linkg; set n 1; ginc; return $n}\nputs [q]\n",
            "8.4",
        ),
        (
            "proc q {} {set c linkg; {*}$c; set n 1; ginc; return $n}\nputs [q]\n",
            "8.5",
        ),
        (
            "namespace eval ens {proc l {} {uplevel 1 {global n}}; namespace export l; namespace ensemble create}\n\
             proc q {} {ens l; set n 1; ginc; return $n}\nputs [q]\n",
            "8.5",
        ),
        (
            "namespace eval ens {proc _l {} {uplevel 1 {global n}}; namespace ensemble create -map {l _l}}\n\
             proc q {} {ens l; set n 1; ginc; return $n}\nputs [q]\n",
            "8.5",
        ),
        (
            "C create o\nproc q {} {o l; set n 1; ginc; return $n}\nputs [q]\n",
            "8.6",
        ),
        (
            "C create o\nproc q {} {o l2; set n 1; ginc; return $n}\nputs [q]\n",
            "8.6",
        ),
        (
            "proc q {} {[C new] l; set n 1; ginc; return $n}\nputs [q]\n",
            "8.6",
        ),
        (
            "proc q {} {o l; set n 1; ginc; return $n}\nC create o\nputs [q]\n",
            "8.6",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, from) in programs {
            if series < from {
                continue;
            }
            let prelude = if from == "8.6" { oo } else { "" };
            let source = format!("{callees}{prelude}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, "2\n".to_owned())),
                "tclsh{series}: {program}"
            );
            let optimised = rewrite_behaves_alike(&source, series, &tclsh);
            assert!(
                !optimised.contains("return 1}"),
                "tclsh{series}:\n{optimised}"
            );
        }
    }
}

/// #3184: a callee that links a caller variable through a computed name
/// (`upvar 1 $v x`) can read and write any caller local, wherever its call
/// sits: an `if` condition defines the caller's `n`, and a store ahead of a
/// call that reads it stays live.
#[test]
fn opt_keeps_a_local_a_computed_upvar_callee_reaches() {
    let callees = "proc ginc {} {set v n; upvar 1 $v x; incr x}\n\
                   proc gread {} {set v n; upvar 1 $v x; return $x}\n";
    let programs = [
        (
            "proc q {} {set n 1; if {[ginc]} {}; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc q {} {set n 1; if {[ginc] > 0} {} else {}; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc q {} {set n 1; if {0} {} elseif {[ginc]} {}; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc q {} {set n 1; ginc; set n 2; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc q {} {set n 5; set r [gread]; set n 2; return $r}\nputs [q]\n",
            "5\n",
        ),
        ("proc q {} {set n 5; puts [gread]; set n 2}\nq\n", "5\n"),
        (
            "proc q {} {set n 5; if {[gread] == 5} {puts yes}; set n 2}\nq\n",
            "yes\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, printed) in programs {
            let source = format!("{callees}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {program}"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// #3191, #3190: `tailcall` runs its command in the caller's frame, so a
/// known callee that tailcalls can link or write any caller local.
#[test]
fn opt_keeps_a_local_a_tailcalling_callee_reaches() {
    let callees = "proc ginc {} {global n; incr n}\nproc lk {} {uplevel 1 {global n}}\n\
                   proc w {} {upvar 1 n x; set x 7}\nset ::n 0\n";
    let programs = [
        (
            "proc t {} {tailcall global n}\nproc q {} {t; set n 1; ginc; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall upvar #0 n n}\nproc q {} {t; set n 1; ginc; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall lk}\nproc q {} {t; set n 1; ginc; set r $n; return $r}\nputs [q]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall {*}[list lk]}\nproc q {} {t; set n 1; ginc; return $n}\nputs [q]\n",
            "2\n",
        ),
        (
            "namespace eval ns2 {variable n 0; proc t {} {tailcall variable n}; \
             proc q {} {t; set n 1; incr ::ns2::n; return $n}}\nputs [ns2::q]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall w}\nproc q {} {set n 1; t; return $n}\nputs [q]\n",
            "7\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.6") {
        for (program, printed) in programs {
            let source = format!("{callees}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {program}"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// #3198: a tailcalled command can read or write an ancestor of the
/// caller's frame. Each intervening ordinary call must carry that effect.
#[test]
fn opt_keeps_ancestor_stores_and_reads_across_tailcalls() {
    let programs = [
        (
            "proc t {} {tailcall uplevel 1 {set n 7}}\nproc q {} {t}\n\
             proc r {} {set n 1; q; return $n}\nputs [r]\n",
            "7\n",
        ),
        (
            "proc w {} {upvar 2 n x; set x 7}\nproc t {} {tailcall w}\nproc q {} {t}\n\
             proc r {} {set n 1; set call [q]; set value $n; return $value}\nputs [r]\n",
            "7\n",
        ),
        (
            "proc t {} {tailcall upvar 1 n x}\nproc q {} {t; incr x}\n\
             proc r {} {set n 1; if {[q] > 0} {}; return $n}\nputs [r]\n",
            "2\n",
        ),
        (
            "proc t {} {tailcall uplevel 2 {set n 7}}\nproc q {} {t}\nproc r {} {q}\n\
             proc s {} {set n 1; r; return $n}\nputs [s]\n",
            "7\n",
        ),
        (
            "proc t {} {tailcall uplevel 1 {puts $n}}\nproc q {} {t}\n\
             proc r {} {set n 5; q; set n 2; return $n}\nputs [r]\n",
            "5\n2\n",
        ),
        (
            "proc t {} {return [tailcall uplevel 1 {set n 7}]}\nproc q {} {t}\n\
             proc r {} {set n 1; q; return $n}\nputs [r]\n",
            "7\n",
        ),
        (
            "proc t {} {uplevel 1 {::tailcall ::uplevel 1 {set n 9}}}\n\
             proc q {} {t}\nproc r {} {q}\nproc s {} {set n 1; r; return $n}\nputs [s]\n",
            "9\n",
        ),
        (
            "interp alias {} tc {} ::tailcall\n\
             proc t {} {uplevel 1 {return [::tc ::uplevel 1 {puts $n}]}}\n\
             proc q {} {t}\nproc r {} {q}\nproc s {} {set n 5; r; set n 2; return $n}\nputs [s]\n",
            "5\n2\n",
        ),
        (
            "interp alias {} tc {} ::tailcall\n\
             proc t {} {uplevel 1 {return [tc ::uplevel 1 {puts $n}]}}\n\
             proc q {} {t}\nproc r {} {q}\nproc s {} {set n 5; r; set n 2; return $n}\nputs [s]\n",
            "5\n2\n",
        ),
        (
            "namespace eval room {interp alias {} ::room::tc {} ::tailcall; proc q {} {::t}}\n\
             proc t {} {uplevel 1 {return [tc ::uplevel 1 {puts $n}]}}\n\
             proc r {} {room::q}\nproc s {} {set n 5; r; set n 2; return $n}\nputs [s]\n",
            "5\n2\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.6") {
        for (program, printed) in programs {
            assert_tclsh_output(&tclsh, program, printed, series);
            for profile in ["full", "aggressive"] {
                rewrite_behaves_alike_under(program, series, &tclsh, profile);
            }
        }
    }
}

/// #3134: a relatively qualified name (`a::b`, `c::d` inside `a`) names a
/// namespace variable that outlives the procedure, as a rooted `::a::b`
/// does, so O126, the manager's const-dead-store coupling and O108
/// (`aggressive`, after the read is folded) keep the store. tclsh 8.4 to 9.1 print the stored value
/// where the rewrite had deleted it. A local array whose index holds `::`
/// is still a local, and its unused store still goes.
#[test]
fn opt_keeps_a_store_to_a_relatively_qualified_variable() {
    let programs = [
        (
            "namespace eval a {}\nproc p {} {set a::b 3; return}\np\nputs $a::b\n",
            "3\n",
        ),
        (
            "namespace eval a {variable b 0}\nproc p {} {set x 1; set a::b $x; set x 2; return}\n\
             p\nputs $a::b\n",
            "1\n",
        ),
        (
            "namespace eval a::c {variable d 0}\nproc p {} {set a::c::d 3; return}\np\n\
             puts $a::c::d\n",
            "3\n",
        ),
        (
            "namespace eval a {namespace eval c {variable d 0}; proc p {} {set c::d 3; return}}\n\
             a::p\nputs $a::c::d\n",
            "3\n",
        ),
        (
            "namespace eval a {variable b 0}\nproc p {} {set a::b 3; set y $a::b; return $y}\n\
             puts [p]\nputs $a::b\n",
            "3\n3\n",
        ),
        (
            "namespace eval a {variable b 0}\nproc p {} {set a::b 3; puts $a::b; return}\n\
             p\nputs $a::b\n",
            "3\n3\n",
        ),
    ];
    let control = "proc p {} {set y(a::b) 3; return 5}\nputs [p]\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, printed) in programs {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {source}"
            );
            for profile in ["full", "aggressive"] {
                rewrite_behaves_alike_under(source, series, &tclsh, profile);
            }
        }
        for profile in ["full", "aggressive"] {
            let optimised = rewrite_behaves_alike_under(control, series, &tclsh, profile);
            assert!(
                !optimised.contains("set y(a::b) 3"),
                "tclsh{series} {profile}:\n{optimised}"
            );
        }
    }
}

/// #2307: a procedure that falls off the end of its body returns its final
/// command's result, so no store in that command is dead, even in a nested
/// arm. A store before the final command that nothing reads still goes.
#[test]
fn opt_keeps_the_stores_that_make_the_implicit_result() {
    let programs = [
        (
            "proc p {} {\n    set go 0\n    for {} {$go} {} { puts x }\n    incr go\n}\nputs [p]\n",
            "1\n",
            Some("incr go"),
        ),
        (
            "proc p {} {set go 0; incr go}\nset c p\nputs [$c]\n",
            "1\n",
            Some("incr go"),
        ),
        (
            "proc p {c} {if {$c} {set x 1} else {set x 2}}\nset f p\nputs [$f 1]\nputs [$f 0]\n",
            "1\n2\n",
            Some("set x 2"),
        ),
        (
            "proc p {} {set v a; append v b}\nset c p\nputs [$c]\n",
            "ab\n",
            // Folding the pair into `set v ab` keeps the result.
            None,
        ),
    ];
    let control = "proc p {} {set u 1; puts hi; return done}\nputs [p]\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, printed, kept) in programs {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, printed.to_owned())),
                "tclsh{series}: {source}"
            );
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            if let Some(kept) = kept {
                assert!(optimised.contains(kept), "tclsh{series}:\n{optimised}");
            }
        }
        let optimised = rewrite_behaves_alike(control, series, &tclsh);
        assert!(
            !optimised.contains("set u 1"),
            "tclsh{series}:\n{optimised}"
        );
    }
}

/// #2263: a nested `[unset x]`, in whatever word it stands, ends the value
/// `x` held, so `tcl opt` forwards no read past it and decides no `info
/// exists` from the store before it. tclsh 8.4 to 9.1 print an empty line for
/// the issue's program and then raise `can't read "x"`, where the rewrite had
/// printed `1`. An `unset` that a `catch` or a short circuit skips, and the
/// `array unset` and `dict unset` writes, keep what the original prints.
#[test]
fn opt_forwards_no_value_past_a_nested_unset() {
    let source = "proc p {} {\n    set x 1\n    puts [unset x]\n    puts $x\n}\np\n";
    let hosts = [
        (source, "puts $x"),
        (
            "proc p {} {set x 1; set r [unset x]; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; if {[unset x] eq \"\"} {puts $x}}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; foreach i [unset x] {}; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; set y [expr {[unset x] eq \"\"}]; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; puts [unset -nocomplain x]; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; switch [unset x] {default {}}; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; puts [string length [unset x]]; puts $x}\np\n",
            "puts $x",
        ),
        (
            "proc p {} {set x 1; puts [unset x] $x}\np\n",
            "[unset x] $x",
        ),
        ("set x 1\nputs [unset x]\nputs $x\n", "puts $x"),
        (
            "proc p {} {puts [unset ::g]}\nset g 1\np\nputs $g\n",
            "puts $g",
        ),
    ];
    let existence = [
        "proc p {} {set x 1; puts [unset x]; if {[info exists x]} {puts yes} else {puts no}}\np\n",
        "proc p {} {set x 1; set r [unset x]; if {[info exists x]} {puts yes} else {puts no}}\np\n",
    ];
    let controls = [
        "proc p {} {set x 1; puts [unset x]; set rc [catch {set x} m]; puts [list $rc $m]}\np\n",
        "proc p {} {set x 1; puts [catch {error stop; unset x}]; puts $x}\np\n",
        "proc p {} {set x 1; puts [expr {0 && [unset x]}]; puts $x}\np\n",
        "proc p {} {set a(k) 1; puts [array unset a]; puts [info exists a(k)]}\np\n",
        "proc p {} {set d {k 1 j 2}; puts [dict unset d k]; puts $d}\np\n",
    ];
    for (program, read) in hosts {
        let optimised = statements_of(&opt_under(program, "8.6"));
        assert!(optimised.contains(read), "{program}---\n{optimised}");
    }
    for program in existence {
        let optimised = statements_of(&opt_under(program, "8.6"));
        assert!(
            !optimised.contains("puts yes\n"),
            "{program}---\n{optimised}"
        );
    }
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((false, "\n".to_owned())),
            "tclsh{series}"
        );
        let programs = hosts.iter().map(|(program, _)| *program);
        for program in programs.chain(existence).chain(controls) {
            rewrite_behaves_alike(program, series, &tclsh);
        }
    }
}

/// `(name, program, prefix run first, printed, store that keeps its place)`;
/// `None` where the store must still sink.
const SINK_CASES: [(&str, &str, &str, &str, Option<&str>); 11] = [
    (
        "write in the target arm",
        "set a 1\nswitch -glob -- $argv x { } default {\n    set a 2\n    \
         if {$a == 1} {puts one} else {puts two}\n}\n",
        "",
        "two\n",
        Some("set a 1\nswitch"),
    ),
    (
        "write in a nested arm",
        "proc p {c d} {\n    set v2 0\n    if {!$c} {\n        puts a\n    } else {\n        \
         set v2 2\n        if {$d} {\n            incr v2\n            puts $v2\n        }\n    \
         }\n}\nforeach c {0 1} {foreach d {0 1} {p $c $d}}\n",
        "",
        "a\na\n3\n",
        Some("set v2 0\n    if {!$c}"),
    ),
    (
        "write in the switch subject",
        "proc p {} {set x 1; switch -- [incr x] {2 {return \"two $x\"} default \
         {return other}}}\nputs [p]\n",
        "",
        "two 2\n",
        Some("set x 1; switch"),
    ),
    (
        "write in a glob switch subject at the top level",
        "set x 1\nswitch -glob -- [incr x] {2 {puts \"two $x\"} default {puts other}}\n",
        "",
        "two 2\n",
        Some("set x 1\nswitch"),
    ),
    (
        "unseen command",
        "set a 1; if {[gets stdin] eq \"x\"} { } else { foo; puts $a }\n",
        "proc foo {} {set ::a 2}\n",
        "2\n",
        Some("set a 1; if"),
    ),
    (
        "computed command",
        "set cmd foo; set a 1; if {[gets stdin] eq \"x\"} { } else { $cmd; puts $a }\n",
        "proc foo {} {set ::a 2}\n",
        "2\n",
        Some("set a 1; if"),
    ),
    (
        "exact switch",
        "set a 1\nswitch -exact -- $argv x {} default {\n    foo\n    puts $a\n}\n",
        "proc foo {} {set ::a 2}\n",
        "2\n",
        Some("set a 1\nswitch"),
    ),
    (
        "upvar callee",
        "proc change {} {upvar 1 a alias; set alias 2}\nproc run {c} {\n    set a 1\n    \
         if {$c eq \"x\"} {} else {\n        change\n        puts $a\n    }\n}\nrun [gets stdin]\n",
        "",
        "2\n",
        Some("set a 1\n    if"),
    ),
    (
        "safe if",
        "set a 1\nif {$argv eq \"x\"} {puts $a} else {\n    set sibling 2\n    puts $sibling\n}\n",
        "set argv x\n",
        "1\n",
        None,
    ),
    (
        "safe glob switch",
        "set a 1\nswitch -glob -- $argv x {puts $a} default {puts no}\n",
        "set argv x\n",
        "1\n",
        None,
    ),
    (
        "safe nested arm",
        "proc p {c d} {\n    set v 0\n    if {$c} {\n        if {$d} {puts $v}\n    }\n}\n\
         p 1 1\n",
        "",
        "0\n",
        None,
    ),
];

/// #2327: O125 never moves a store past a write of its variable — a write in
/// the target arm before the read, in a nested arm, in the `switch` subject,
/// or by code the module cannot see — so that store keeps its place, and
/// still sinks a store whose only reader is one arm.
#[test]
fn sinking_never_moves_a_store_past_a_write() {
    for (series, tclsh) in tclshs_from("8.4") {
        for (name, source, prefix, expected, kept) in SINK_CASES {
            let rewritten = opt_under(source, series);
            let expected = Some((true, expected.to_owned()));
            assert_eq!(
                run_tclsh(&tclsh, &format!("{prefix}{source}")),
                expected,
                "tclsh{series} {name}: original"
            );
            assert_eq!(
                run_tclsh(&tclsh, &format!("{prefix}{}", statements_of(&rewritten))),
                expected,
                "tclsh{series} {name}:\n{rewritten}"
            );
            match kept {
                Some(store) => assert!(
                    statements_of(&rewritten).contains(store),
                    "tclsh{series} {name}:\n{rewritten}"
                ),
                None => assert!(
                    rewritten.contains("# O125"),
                    "tclsh{series} {name}:\n{rewritten}"
                ),
            }
        }
    }
}

/// `(name, program, whether `set r 0` stays)`; `None` checks behaviour only.
const OPAQUE_SWITCH_ARM_READS: [(&str, &str, Option<bool>); 15] = [
    (
        "fall-through arm hides the default arm's read",
        "proc p {y} {set r 0; switch -- $y {y - z {set r YZ} default {lappend r d}}; puts $r}\n\
         p w\np y\n",
        Some(true),
    ),
    (
        "switch without -- whose arm increments",
        "proc p {y} {set r 0; switch $y {a {set r A} default {incr r 3}}}\nputs [p b]\nputs [p a]\n",
        Some(true),
    ),
    (
        "glob arm reads before its own write",
        "proc p {y} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {puts $r; set r 1} \
         default {set r 2}}; puts $r}\np ab\np b\n",
        Some(true),
    ),
    (
        "glob arm appends",
        "proc p {y} {set r 0; switch -glob -- $y {a* {append r x; puts $r} default {puts no}}}\n\
         p ab\np b\n",
        None,
    ),
    (
        "arm-local temporary",
        "proc p {y} {set r 0; switch -glob -- $y {a* {set r 1; puts $r} default {puts no}}}\n\
         p ab\np b\n",
        None,
    ),
    (
        "every arm overwrites before reading",
        "proc p {y} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {set r 1; puts $r} \
         default {set r 2}}; puts $r}\np ab\np b\n",
        Some(false),
    ),
    (
        "store no arm reads",
        "proc p {y} {set r 0; switch -- $y {y - z {puts yz} default {puts d}}}\np w\np y\n",
        Some(false),
    ),
    (
        "nested body writes before it reads",
        "proc p {y c} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {if {$c} {set r 1; puts $r} \
         else {set r 2}} default {set r 3}}; puts $r}\np ab 1\np ab 0\np b 1\n",
        Some(false),
    ),
    (
        "nested body reads before it writes",
        "proc p {y c} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {if {$c} {puts $r; set r 1} \
         else {set r 2}} default {set r 3}}; puts $r}\np ab 1\np ab 0\np b 1\n",
        Some(true),
    ),
    (
        "for initialiser writes before the loop reads",
        "proc p {y} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {for {set r 1} {$r < 3} {incr r} {}; \
         set r 5} default {set r 3}}; puts $r}\np ab\np b\n",
        Some(false),
    ),
    (
        "foreach body reads its loop variable",
        "proc p {y} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {foreach r {x y} {puts $r}; \
         set r 5} default {set r 3}}; puts $r}\np ab\np b\n",
        Some(false),
    ),
    (
        "for body writes before the next script reads",
        "proc p {y c} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {for {} {$c} {puts $r; set c 0} \
         {set r 1}; set r 2} default {set r 3}}; puts $r}\np ab 1\np ab 0\np b 1\n",
        Some(false),
    ),
    (
        "for body may continue to the next script before it writes",
        "proc p {y c} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {for {} {$c} {puts $r; set c 0} \
         {if {$c} continue; set r 1}; set r 2} default {set r 3}}; puts $r}\np ab 1\np ab 0\np b 1\n",
        Some(true),
    ),
    (
        "if condition writes before the body reads",
        "proc p {y c} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {if {[set r 1]} {puts $r}; \
         set r 2} default {set r 3}}; puts $r}\np ab 1\np b 1\n",
        Some(false),
    ),
    (
        "if condition may short-circuit its write",
        "proc p {y c} {set r 0; puts -nonewline {}; switch -glob -- $y {a* {if {$c || [set r 1]} {puts $r}; \
         set r 2} default {set r 3}}; puts $r}\np ab 1\np ab 0\np b 1\n",
        Some(true),
    ),
];

/// #3080: O109 and O126 see a read in every arm of a `switch` the CFG keeps
/// opaque (a fall-through `-` arm, `-glob`, Tcl 8.4 without `--`): a
/// read-modify-write of the variable, or a read after a write that may not
/// run, reads the store before the `switch`. tclsh 8.4 to 9.1 print `0 d`
/// and `3`, where the rewrites printed `d` and raised `can't read "r"`. A store
/// every arm overwrites before reading it, or that no arm reads, still goes.
#[test]
fn opaque_switch_arms_read_the_store_before_them() {
    for (series, tclsh) in tclshs_from("8.4") {
        for (name, source, kept) in OPAQUE_SWITCH_ARM_READS {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            if let Some(kept) = kept {
                assert_eq!(
                    optimised.contains("set r 0"),
                    kept,
                    "tclsh{series} {name}:\n{optimised}"
                );
            }
        }
    }
}

/// `(name, source, whether `set r 0` must stay)`: a write in a condition operand
/// Tcl may skip leaves the earlier store observable.
const SKIPPABLE_CONDITION_WRITES: [(&str, &str, bool); 5] = [
    (
        "right of ||",
        "proc p {c} {set r 0; if {$c || [set r 1]} {puts $r}}\np 1\np 0\n",
        true,
    ),
    (
        "right of &&",
        "proc p {c} {set r 0; if {$c && [set r 1]} {puts $r} else {puts $r}}\np 0\np 1\n",
        true,
    ),
    (
        "ternary branch",
        "proc p {c} {set r 0; if {$c ? [set r 1] : 1} {puts $r}}\np 0\np 1\n",
        true,
    ),
    (
        "while condition right of &&",
        "proc p {c} {set r 0; set i 0; while {$c && [set r [incr i]] < 2} {}; puts $r}\np 0\np 1\n",
        true,
    ),
    (
        "left of || always runs",
        "proc p {c} {set r 0; if {[set r 1] || $c} {puts $r}}\np 0\np 1\n",
        false,
    ),
];

#[test]
fn skippable_condition_writes_keep_the_store_before_them() {
    for (series, tclsh) in tclshs_from("8.4") {
        for (name, source, kept) in SKIPPABLE_CONDITION_WRITES {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert_eq!(
                optimised.contains("set r 0"),
                kept,
                "tclsh{series} {name}:\n{optimised}"
            );
        }
    }
}

/// `(name, first release, statements run before the arm's read of x, sinks)`.
const NESTED_WRITE_CASES: [(&str, &str, &str, bool); 15] = [
    (
        "while body",
        "8.4",
        "set i 0; while {$i<1} {incr i; set x 99}",
        false,
    ),
    (
        "while condition",
        "8.4",
        "set i 0; while {[incr x] < 5} {incr i}",
        false,
    ),
    ("foreach body", "8.4", "foreach v {a b} {set x $v}", false),
    ("catch body", "8.4", "catch {set x 77}", false),
    (
        "catch body after error",
        "8.4",
        "catch {set x 5; error boom} m",
        false,
    ),
    ("catch result variable", "8.4", "catch {list 6} x", false),
    (
        "bare expr substitution",
        "8.4",
        "expr {[incr x] > 0}",
        false,
    ),
    (
        "inner switch arm",
        "8.4",
        "switch -- $c {1 {set x 11} default {}}",
        false,
    ),
    (
        "inner regexp switch arm",
        "8.4",
        "switch -regexp -- $c {^1 {set x 22} default {}}",
        false,
    ),
    ("try body", "8.6", "try {set x 31} finally {}", false),
    (
        "try handler",
        "8.6",
        "try {error boom} on error {} {set x 32}",
        false,
    ),
    ("try finally", "8.6", "try {} finally {set x 33}", false),
    (
        "loop writing another variable",
        "8.4",
        "set i 0; while {$i < 2} {incr i}",
        true,
    ),
    (
        "catch writing another variable",
        "8.4",
        "catch {set z 1}",
        true,
    ),
    (
        "switch writing another variable",
        "8.4",
        "switch -- $c {1 {set z 2} default {}}",
        true,
    ),
];

/// #2327: O125 does not move a store past a write of its variable nested in
/// an earlier statement of the target arm: a loop body or condition, a
/// `catch` or `try` script, a bare `expr` substitution or an inner `switch`
/// arm. tclsh 8.4 to 9.1 print the nested write's value, where the sunk store
/// replaced it. A nested write of another variable still lets it sink.
#[test]
fn sinking_never_moves_a_store_past_a_nested_write() {
    for (series, tclsh) in tclshs_from("8.4") {
        for (name, first, writes, sinks) in NESTED_WRITE_CASES {
            if series < first {
                continue;
            }
            let source = format!(
                "proc p {{c}} {{set x 2$c; if {{$c}} {{{writes}; puts \"x=$x\"}} \
                 else {{puts none}}}}\np 0\np 1\n"
            );
            let rewritten = opt_under(&source, series);
            let original = run_tclsh(&tclsh, &source);
            assert!(original.is_some(), "tclsh{series} {name}");
            assert_eq!(
                run_tclsh(&tclsh, &statements_of(&rewritten)),
                original,
                "tclsh{series} {name}:\n{rewritten}"
            );
            assert_eq!(
                rewritten.contains("# O125"),
                sinks,
                "tclsh{series} {name}:\n{rewritten}"
            );
        }
    }
}

/// #2952: a read-modify-write whose variable or array name is computed reads
/// whatever cell the name selects, so every earlier store stays. A computed
/// whole-value write reads nothing, and an unused store before it still goes.
#[test]
fn computed_name_read_modify_write_keeps_earlier_stores() {
    let programs = [
        (
            "8.4",
            "proc p {n} { set a(x) 1; puts [incr $n] }\np a(x)\n",
            "2\n",
            Some("set a(x) 1"),
        ),
        (
            "8.4",
            "proc p {k} { set a(x) 1; set name a; puts [incr ${name}($k)] }\np x\n",
            "2\n",
            Some("set a(x) 1"),
        ),
        (
            "8.4",
            "proc p {n} { set v 1; incr $n; puts done }\np v\n",
            "done\n",
            Some("set v 1"),
        ),
        (
            "8.4",
            "proc p {n} { set v a; puts [lappend $n b] }\np v\n",
            "a b\n",
            Some("set v a"),
        ),
        (
            "8.4",
            "proc p {n} { set v a; puts [append $n b] }\np v\n",
            "ab\n",
            Some("set v a"),
        ),
        (
            "8.5",
            "proc p {n} { set d {k 1}; puts [dict incr $n k] }\np d\n",
            "k 2\n",
            Some("set d {k 1}"),
        ),
        (
            "8.5",
            "proc p {n} { set d {k 1}; puts [dict set $n j 2] }\np d\n",
            "k 1 j 2\n",
            Some("set d {k 1}"),
        ),
        (
            "8.4",
            "proc p {n} { set u 1; set $n 2; puts done }\np v\n",
            "done\n",
            None,
        ),
    ];
    for (first, source, printed, kept) in programs {
        for (series, tclsh) in tclshs_from(first) {
            let original = run_tclsh_file(Path::new(&tclsh), source).expect("run original");
            assert!(
                original.success() && original.stderr.is_empty(),
                "tclsh{series}: {source}\n{original:?}"
            );
            assert_eq!(
                original.stdout,
                printed.as_bytes(),
                "tclsh{series}: {source}"
            );

            let optimised = statements_of(&opt_under(source, series));
            let rewritten = run_tclsh_file(Path::new(&tclsh), &optimised).expect("run rewrite");
            assert_eq!(rewritten, original, "tclsh{series}:\n{optimised}");
            match kept {
                Some(store) => assert!(optimised.contains(store), "{series}:\n{optimised}"),
                None => assert!(!optimised.contains("set u 1"), "{series}:\n{optimised}"),
            }

            let warnings = diagnostics_at(source, &format!("tcl{series}"), &[]);
            assert_eq!(
                warnings.iter().any(|(_, _, code)| code == "W211"),
                kept.is_none(),
                "{series}: {source}\n{warnings:?}",
            );
        }
    }
}

/// #2214: a `::`-qualified global a nested `incr` writes is a
/// global write in its procedure's summary, so `set hits 0` and `puts
/// $hits` around `bump`'s `[incr ::hits]` are both kept — the program
/// prints `1` under `tclsh8.4` to `tclsh9.1`, as the original does.
#[test]
fn opt_keeps_a_global_a_nested_increment_writes() {
    let source = "set hits 0\nproc bump {} {set y [incr ::hits]; return $y}\nbump\nputs $hits\n";
    let out = run_tcl(&["opt", "--source", source, "--profile", "full"]);
    assert!(out.contains("set hits 0"), "{out}");
    assert!(out.contains("puts $hits"), "{out}");
}

/// A command substitution in an assignment's target word runs before the
/// store, so its writes reach every later read (#2339). The braced target is
/// the control: its `[incr i]` is literal text and never runs.
#[test]
fn opt_keeps_what_an_assignment_target_word_writes() {
    let programs = [
        "proc p {} {\n set i 0\n set a([incr i]) 5\n if {$i == 0} {return zero} else {return nonzero}\n}\nputs [p]\n",
        "proc p {} {set i 0; set a([incr i]) 5; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a([incr i]) [expr {1+1}]; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set \"a([incr i])\" 5; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a([string length [incr i]]) 5; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a([incr i]) 5; set a(x) 1; return $i}\nputs [p]\n",
        "proc p {} {set i 0; set a(1) 0; incr a([incr i]); return $i/$a(1)}\nputs [p]\n",
        "set i 0\nset a([incr i]) 5\nputs $i\n",
        "proc p {} {set i 0; set {a([incr i])} 5; return $i}\nputs [p]\n",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for source in programs {
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
}

/// Each program prints `printed` under every tclsh from `first`, and so does
/// its `tcl opt` rewrite; the rewrite under 8.6 is returned.
fn substitution_program(source: &str, first: &str, printed: &str) -> String {
    for (series, tclsh) in tclshs_from(first) {
        assert_eq!(
            run_tclsh(&tclsh, source),
            Some((true, printed.to_owned())),
            "tclsh{series}:\n{source}"
        );
        rewrite_behaves_alike(source, series, &tclsh);
    }
    statements_of(&opt_under(source, "8.6"))
}

/// The W230 columns `tcl diag` reports for `source` under Tcl 8.6.
fn w230_columns(source: &str) -> Vec<u64> {
    diagnostics_at(source, "tcl8.6", &[])
        .into_iter()
        .filter(|(_, _, code)| code == "W230")
        .map(|(_, column, _)| column)
        .collect()
}

/// A substitution nested in another's words is read where it sits: the inner
/// one's value is the outer one's argument, in a statement's words and in a
/// branch condition alike.
#[test]
fn a_nested_substitution_is_read_where_it_sits() {
    let source = "proc p {} {set l {a b c}; \
                  set n [string length [lindex $l [expr {1+1}]]]; \
                  return $n/[lindex $l [llength [lrange $l 1 end]]]}\nputs [p]\n";
    substitution_program(source, "8.4", "1/c\n");
    assert_eq!(
        w230_columns("proc p {} {set l {a b}; puts [lindex $l [expr {5}]]}"),
        [41]
    );
    assert_eq!(
        w230_columns(
            "proc p {} {set l {a b}; if {[lindex $l [string length abcdef]] eq \"\"} {puts x}}"
        ),
        [40]
    );
}

/// The head of a substitution is the command its binding reaches: a module
/// procedure shadowing a builtin answers for it, and so does one replacing
/// the command an ensemble's subcommand dispatches to (Tcl 8.5 on). An alias
/// with prepended words is no builtin either.
#[test]
fn a_substitution_whose_head_is_rebound_or_an_ensemble() {
    let shadowed = "proc llength {args} {return 99}\n\
                    proc p {} {set n [llength {a b}]; return $n}\nputs [p]\n";
    let rewritten = substitution_program(shadowed, "8.4", "99\n");
    assert!(!rewritten.contains("set n 2"), "{rewritten}");
    let ensemble = "proc ::tcl::string::length {s} {return 42}\n\
                    proc p {} {set n [string length abc]; return $n}\nputs [p]\n";
    let rewritten = substitution_program(ensemble, "8.5", "42\n");
    assert!(!rewritten.contains("set n 3"), "{rewritten}");
    assert!(
        w230_columns(
            "proc ::tcl::string::length {s} {return 0}\n\
             proc p {} {set l {a b}; puts [lindex $l [string length abcdef]]}"
        )
        .is_empty()
    );
    assert!(
        w230_columns(
            "interp alias {} sl {} string length\n\
             proc p {} {set l {a b}; puts [lindex $l [sl abcdef]]}"
        )
        .is_empty()
    );
}

/// A `return`, `break` or error inside `[...]` leaves the enclosing script
/// rather than giving the substitution a value: nothing after it in the
/// statement runs, and no store the statement makes happens.
#[test]
fn a_substitution_that_leaves_its_script_gives_no_value() {
    let source = "proc p {} {set x 1; set x [return 5]; return $x}\nputs [p]\n\
                  proc q {} {set n 0; foreach i {1 2 3} {set n $i; set y [break]}; return $n}\n\
                  puts [q]\n\
                  proc r {} {set n 1; catch {set n [error boom]}; return $n}\nputs [r]\n";
    substitution_program(source, "8.4", "5\n1\n1\n");
    assert!(w230_columns("proc p {} {set l {a b}; puts [lindex $l [return 5]]}").is_empty());
}

/// A substitution in a template word runs when the template is substituted,
/// after the variable reads before it, and its writes are the frame's.
#[test]
fn a_substitution_in_a_template_word_runs_in_order() {
    let source = "proc p {} {set a 1; set r [subst {$a [string length [incr a]]}]; \
                  return $r/$a}\nputs [p]\n";
    substitution_program(source, "8.4", "1 1/2\n");
    let found = diagnostics_at(
        "proc p {} {set opt -nocommands; set t {[x] $y}; set r [subst $opt $t]}",
        "tcl8.6",
        &[],
    );
    assert!(found.iter().any(|(_, _, code)| code == "W102"), "{found:?}");
}

/// A call through a computed head may run any code: a substitution it runs
/// may write the caller's frame, and one in its words is still read where it
/// sits.
#[test]
fn a_substitution_read_under_an_unseen_call() {
    let source = "proc bump {} {uplevel 1 {set x 2}}\n\
                  proc p {cmd} {set x 1; set y [$cmd]; return $x}\nputs [p bump]\n\
                  proc q {f} {set n 1; $f [set n 5]; return $n}\nputs [q list]\n";
    let rewritten = substitution_program(source, "8.4", "2\n5\n");
    assert!(rewritten.contains("return $x"), "{rewritten}");
    assert_eq!(
        w230_columns("proc p {f} {set l {a b}; $f [lindex $l [llength {1 2 3 4 5}]]}"),
        [40]
    );
}

/// `tcl opt` keeps a store that a write trace a sourced file added may
/// observe: the file runs in the procedure's frame (#2142). With a
/// `trace.tcl` that traces `f`, tclsh 8.6.18 and 9.0.5 print `0`, `1` and
/// `boom`; deleting both stores left only `boom`. Without a source, an
/// overwritten store is still removed.
#[test]
fn opt_keeps_a_store_a_sourced_trace_observes() {
    let traced = "proc p {} {\n    source trace.tcl\n    set f 0\n    \
                  try {error boom} finally {set f 1}\n}\ncatch {p} m\nputs $m\n";
    let unsourced = "proc p {} {\n    set f 0\n    set f 1\n    puts $f\n}\np\n";
    for series in ["8.6", "9.0"] {
        let program = statements_of(&opt_under(traced, series));
        assert!(
            program.contains("set f 0") && program.contains("set f 1"),
            "{series}: {program}"
        );
        let program = statements_of(&opt_under(unsourced, series));
        assert!(
            !program.contains("set f 0") && program.contains("set f 1"),
            "{series}: {program}"
        );
    }
}

/// An unread source runs after the stores on the initial call, but can
/// replace `set` and reenter the procedure before that call finishes.
#[test]
fn opt_keeps_a_store_observed_by_a_reentrant_sourced_command() {
    let library = "if {![info exists ::reentered]} {\n\
        set ::reentered 1\n\
        rename ::set ::original_set\n\
        proc ::set {name value} {puts $value; uplevel 1 [list ::original_set $name $value]}\n\
        p\n}\n";
    assert_rewrites_keep(
        "8.4",
        &[("lib.tcl", library)],
        &[(
            "proc p {} {set f 0; set f 1; source lib.tcl}\np\n",
            "0\n1\n",
            "set f 0",
        )],
    );
}

/// `tcl opt` keeps a store that a write trace a command the file cannot see
/// added may observe: such a command reaches the procedure's frame through
/// `uplevel 1` (#2881). With `foo` defined in another file as `uplevel 1
/// {trace add variable f write tr}`, tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
/// 9.1.0 print `trace 0` and `trace 1` for each procedure, where the
/// rewritten ones printed nothing: O109 and O126 removed both stores. A
/// computed head and a command a substitution runs are such commands too. A
/// store the command runs after is still removed when it is overwritten.
#[test]
fn opt_keeps_a_store_an_unseen_commands_trace_observes() {
    const ELSEWHERE: &str = "proc tr {n1 n2 op} {upvar 1 $n1 v; puts \"trace $v\"}\n\
                             proc foo {} {uplevel 1 {trace add variable f write tr}}\n";
    let traced = [
        ("proc p {} {foo; set f 0; set f 1}\n", "p"),
        ("proc p {} {foo; set f 0; set f 1; return $f}\n", "p"),
        ("proc p {c} {$c; set f 0; set f 1}\n", "p foo"),
        (
            "proc p {} {set x [foo]; set f 0; set f 1; return $x}\n",
            "p",
        ),
    ];
    let before = "proc p {} {set f 0; set f 1; foo}\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, call) in traced {
            let optimised = statements_of(&opt_under(source, series));
            assert_eq!(
                run_tclsh(&tclsh, &format!("{ELSEWHERE}{optimised}\n{call}\n"))
                    .map(|(ok, out)| (ok, out.lines().take(2).collect::<Vec<_>>().join("\n"))),
                Some((true, "trace 0\ntrace 1".to_owned())),
                "tclsh{series}:\n{optimised}"
            );
        }
        let program = statements_of(&opt_under(before, series));
        assert!(
            !program.contains("set f 0") && program.contains("set f 1"),
            "{series}: {program}"
        );
    }
}

/// O122 turns a procedure into a loop only when every self-call is a tail
/// call, wherever a non-tail one sits in its bracket script, and the loop
/// keeps the body's bytes: a line break inside a braced or quoted word is
/// part of its value (#2118).
#[test]
fn opt_loops_only_a_tail_recursive_body_and_keeps_its_literals() {
    let non_tail = [
        "proc walk {n acc} {\n  if {$n <= 0} { return $acc }\n  set acc [expr {$acc + [\nwalk [expr {$n - 2}] 0]}]\n  return [walk [expr {$n - 1}] $acc]\n}\nputs [walk 6 0]\nputs [walk 4 1]\n",
        "proc walk {n acc} {\n  if {$n <= 0} { return $acc }\n  set acc [expr {$acc + [set y 0; walk [expr {$n - 2}] 0]}]\n  return [walk [expr {$n - 1}] $acc]\n}\nputs [walk 6 0]\n",
        "proc f {n} {append marker .; if {$n <= 0} {return $marker}; set ignored \"{[f 0]}\"; return [f [expr {$n - 1}]]}\nputs [f 2]\n",
        "proc f {n} {append marker .; if {$n <= 0} {return $marker}; set ignored [if {$n > 0} {list [f 0]}]; return [f [expr {$n - 1}]]}\nputs [f 2]\n",
    ];
    let looped = [
        "proc build {n acc} {\n  if {$n <= 0} { return $acc }\n  return [build [expr {$n - 1}] \"$acc{first\nsecond}\"]\n}\nputs [build 2 x]\n",
        "proc count {n acc} {\n  if {$n <= 0} { return $acc }\n  set note {line one\nline two}\n  return [count [expr {$n - 1}] [string length $note]]\n}\nputs [count 3 0]\n",
    ];
    for (series, tclsh) in tclshs_from("8.5") {
        for source in non_tail {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                !optimised.contains("while {1}"),
                "tcl{series}:\n{optimised}"
            );
        }
        for source in looped {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(optimised.contains("while {1}"), "tcl{series}:\n{optimised}");
        }
    }
}

/// `tcl opt` over programs whose `catch` stands in a substitution forwards
/// what the script completed with and keeps what it wrote: the code and the
/// message, the value a body's `incr` left, and the condition #2231 reads
/// after one, each printing under tclsh 8.4 to 9.1 what the original prints.
#[test]
fn opt_forwards_what_a_nested_catch_completed_with() {
    let programs = [
        (
            "proc p {} {\n    set c [catch {error boom} m]\n    puts \"$c|$m\"\n}\np\n",
            "1|boom\n",
            "puts \"1|boom\"",
        ),
        (
            "set x 1\nset c [catch {incr x} m]\nputs \"$c|$m\"\nputs $x\n",
            "0|2\n2\n",
            "puts \"0|2\"\nputs 2",
        ),
        (
            "set x 1\nset c [catch {incr x}]\nif {$x == 2} {puts two} else {puts other}\n",
            "two\n",
            "puts two",
        ),
    ];
    for (source, printed, forwarded) in programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            let statements = statements_of(&optimised);
            assert!(statements.contains(forwarded), "tcl{series}:\n{optimised}");
            for program in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// A procedure with an unproven completion can raise inside `catch`
/// even when another invocation completes normally (C211).
#[test]
fn opt_keeps_a_catch_whose_callee_may_raise() {
    const PROC: &str = "proc p {a} {if {$a} {return 1}; return 2}\n";
    let programs = [
        ("p maybe", "bad\n2\n", true),
        ("set value [p maybe]", "bad\n2\n", true),
        ("p 0", "2\n", false),
        ("p 1", "2\n", false),
        // The error writes `errorCode`, which a script can read (#3355).
        ("error direct", "bad\n2\n", true),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (body, printed, keeps_catch) in programs {
            let source = format!("{PROC}if {{[catch {{{body}}}]}} {{puts bad}}\nputs [p 0]\n");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{source}"
            );
            let optimised = rewrite_behaves_alike(&source, series, &tclsh);
            assert_eq!(
                optimised.contains("[catch "),
                keeps_catch,
                "tcl{series}:\n{source}\n{optimised}"
            );
        }
    }
}

/// The value a flattened `catch` script ends with is the result variable's, so
/// the store it ends with is not one nothing reads: `tcl opt` keeps `set v $c`
/// where the result is a parameter's, and a global, and prints under tclsh 8.4
/// to 9.1 what the original prints.
#[test]
fn opt_keeps_the_store_a_flattened_catch_returns() {
    let programs = [
        (
            "proc p {c} {\n    catch {set v $c} m\n    puts \"<$m>\"\n}\np 7\n",
            "<7>\n",
            "set v ",
        ),
        (
            "set g 0\nproc p {c} {\n    global g\n    catch {set v $c} g\n}\np 7\nputs $g\n",
            "7\n",
            "set v ",
        ),
    ];
    for (source, printed, kept) in programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            assert!(
                statements_of(&optimised).contains(kept),
                "tcl{series}:\n{optimised}"
            );
            for program in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// The interface page's seven ordered-state programs through `tcl opt`,
/// each printing under tclsh 8.4 to 9.1 what the original prints: the value
/// of the expression and what `x` holds after it, 5 and 2, 0 and 1, 21 and
/// 10, 5 and 3, 2 and 2, 3 and 2, and — for an error between a write and the
/// end of the expression inside a `catch` — the message and 2. Both reads
/// after the expression are the proved values, and the error path's is not.
#[test]
fn opt_prints_what_tclsh_prints_for_the_seven_ordered_state_programs() {
    let expressions = [
        ("{$x + [incr x] + $x}", "5", "2"),
        ("{0 && [incr x]}", "0", "1"),
        ("{$x + [set x 10] + $x}", "21", "10"),
        ("{[incr x] + [incr x]}", "5", "3"),
        ("{$x ? [incr x] : [incr x 10]}", "2", "2"),
        ("\"$x + [incr x]\"", "3", "2"),
    ];
    let mut programs: Vec<(String, String, bool)> = expressions
        .iter()
        .map(|(expression, value, after)| {
            (
                format!("set x 1\nset r [expr {expression}]\nputs $r\nputs $x\n"),
                format!("{value}\n{after}\n"),
                true,
            )
        })
        .collect();
    programs.push((
        "set x 1\ncatch {expr {[incr x] + [error mid]}} msg\nputs $msg\nputs $x\n".to_owned(),
        "mid\n2\n".to_owned(),
        false,
    ));
    for (source, printed, forwarded) in &programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            let statements = statements_of(&optimised);
            let (value, after) = printed.split_once('\n').expect("two lines");
            if *forwarded {
                assert!(
                    statements.contains(&format!("puts {value}\nputs {after}")),
                    "tcl{series}:\n{optimised}"
                );
            } else {
                assert!(
                    statements.contains("set x 1") && statements.contains("puts $x"),
                    "tcl{series}: no earlier x is forwarded\n{optimised}"
                );
            }
            for program in [source.as_str(), optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.clone())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// The programs of the design page's prefix rule through the shipped binary,
/// each in a procedure: a command that raises part-way leaves the stores
/// before its failure and nothing after — save `scan`, which goes on past
/// the array — and `tcl opt` keeps what each program prints under every
/// release from the first that has its command.
#[test]
fn opt_prints_what_tclsh_prints_for_the_prefix_programs() {
    let programs: [(&str, &str, &str, &str, &str); 10] = [
        (
            "set a old\n    array set b {k keep}",
            "lassign {new second} a b",
            "puts \"$a $b(k)\"",
            "new keep\n",
            "8.5",
        ),
        (
            "array set b {k keep}\n    set a old\n    set c old",
            "lassign {x y z} a b c",
            "puts \"$a $c\"",
            "x old\n",
            "8.5",
        ),
        (
            "array set b {k keep}\n    set a old",
            "foreach {a b} {new second} {set inside 1}",
            "puts \"$a [info exists inside]\"",
            "new 0\n",
            "8.4",
        ),
        (
            "array set b {k keep}\n    set a old",
            "scan {1 2} {%d %d} a b",
            "puts $a",
            "1\n",
            "8.4",
        ),
        (
            "array set a {k keep}\n    set b old",
            "scan {1 2} {%d %d} a b",
            "puts \"$a(k) $b\"",
            "keep 2\n",
            "8.4",
        ),
        (
            "array set b {k keep}\n    set a old",
            "regexp {(x)(y)} xy a b",
            "puts $a",
            "xy\n",
            "8.4",
        ),
        (
            "set p 1\n    set q 2",
            "unset p nosuch q",
            "puts \"[info exists p] $q\"",
            "0 2\n",
            "8.4",
        ),
        (
            "set x 1",
            "append x 2 [error boom]",
            "puts $x",
            "1\n",
            "8.4",
        ),
        (
            "set w 0",
            "set r [expr {1 + [error mid]}]",
            "puts [info exists r]",
            "0\n",
            "8.4",
        ),
        (
            "set x 1",
            "expr {[incr x] + [error mid]}",
            "puts $x",
            "2\n",
            "8.4",
        ),
    ];
    for (before, body, after, printed, first) in programs {
        let source =
            format!("proc p {{}} {{\n    {before}\n    catch {{{body}}} m\n    {after}\n}}\np\n");
        for (series, tclsh) in tclshs_from(first) {
            let optimised = opt_under(&source, series);
            for program in [source.as_str(), optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
    }
}

/// #2141's programs through the shipped binary: a write nested in a braced
/// `expr` word is a write of the frame, so `tcl opt` forwards nothing past it
/// to the `puts $x` that follows a `puts` argument — `5` then `2` where it
/// printed `5` then `1` — and keeps the stores the expression reads, so the
/// optimised program neither raises `can't read "n"` nor answers 3 for
/// `[incr n] + [incr n]`; `tcl diag` calls neither store unused.
#[test]
fn opt_keeps_what_the_issue_2141_programs_read() {
    let programs = [
        (
            "set x 1\nputs [expr {$x + [incr x] + $x}]\nputs $x\n",
            "5\n2\n",
            "puts $x",
        ),
        (
            "set x 1\nputs [expr {$x + [set x 10] + $x}]\nputs $x\n",
            "21\n10\n",
            "puts $x",
        ),
        (
            "proc p {} {\n    set n 1\n    set r [expr {$n + [incr n]}]\n    return $r\n}\nputs [p]\n",
            "3\n",
            "set n 1",
        ),
        (
            "proc q {} {\n    set n 1\n    set r [expr {[incr n] + [incr n]}]\n    return $r\n}\nputs [q]\n",
            "5\n",
            "set n 1",
        ),
    ];
    for (source, printed, kept) in programs {
        for (series, tclsh) in tclshs_from("8.4") {
            let optimised = opt_under(source, series);
            assert!(
                statements_of(&optimised).contains(kept),
                "tcl{series}:\n{optimised}"
            );
            for program in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(&tclsh, program),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{program}"
                );
            }
        }
        let found = diagnostics_at(source, "tcl8.6", &[]);
        assert!(
            !found.iter().any(|(_, _, code)| code == "W211"),
            "no store is unused: {found:?}\n{source}"
        );
    }
}

/// A `for` proven to run once has its condition tested again after the
/// step (the lowering rotates it); the false decision there is no decision
/// about the word the entry test shares, so `opt` keeps `{$i < 1}`. A
/// decision that agrees with entry still folds, and a loop false at entry
/// is still removed.
#[test]
fn opt_keeps_the_condition_of_a_for_that_runs_once() {
    let once = [
        "for {set i 0} {$i < 1} {incr i} { set r q }\nputs $r\n",
        "proc p {} {for {set i 0} {$i < 1} {incr i} {set r q}; return $r}\nset command p\nputs [$command]\n",
        "for {set i 0} {$i < 3} {incr i} {set i 5}\nputs $i\n",
    ];
    let always = "set n 0\nfor {set i 0} {$i < 1} {} {incr n; if {$n > 2} break}\nputs $n\n";
    let never = "for {set i 0} {$i < 0} {incr i} {puts never}; puts done\n";
    let tclshs = tclshs_from("8.4");
    for series in RELEASES {
        let mut rewrites = Vec::new();
        for source in once {
            let optimised = statements_of(&opt_under(source, series));
            assert!(
                !optimised.contains("{0}") && optimised.contains("$i <"),
                "tcl{series}:\n{optimised}"
            );
            rewrites.push((source, optimised));
        }
        let optimised = statements_of(&opt_under(always, series));
        assert!(
            optimised.contains("{set i 0} {1} {}"),
            "tcl{series}:\n{optimised}"
        );
        rewrites.push((always, optimised));
        let optimised = statements_of(&opt_under(never, series));
        assert!(
            !optimised.contains("puts never") && optimised.contains("puts done"),
            "tcl{series}:\n{optimised}"
        );
        rewrites.push((never, optimised));
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for (source, optimised) in &rewrites {
                assert_eq!(
                    run_tclsh(tclsh, source),
                    run_tclsh(tclsh, optimised),
                    "tclsh{series}:\n{source}\n---\n{optimised}"
                );
            }
        }
    }
}

#[test]
fn opt_preserves_command_substitution_boundaries_in_interpolation() {
    use tcl_test_support::witness_tclsh;

    let cases = [
        ("puts \"x[string length {a]b}]y\"\n", Some("x3y\n")),
        (
            r#"puts "q[string length "a]b"]r"
puts "u[string length {a[b}]v"
puts "e[string length a\]b]f"
puts "m[string length {a]b}]/[string length "a]b"]n"
puts [string match -nocase {a]€} {€a}]
puts [string length {a]€}]
puts [string length abc]
puts {z[string length abc]w}
"#,
            Some("q3r\nu3v\ne3f\nm3/3n\n0\n3\n3\nz[string length abc]w\n"),
        ),
        (
            "set {x[string length abc]} [info patchlevel]\nputs \"v=${x[string length abc]}\"\n",
            None,
        ),
        (
            "set {x[string length abc]} marker\nputs \"[expr {${x[string length abc]} eq {marker}}]:[string length abc]\"\n",
            Some("1:3\n"),
        ),
        (
            "puts \"x[string length abc]a[\n\\\n# ] comment\nset y \"b\"\n]c\"\n",
            Some("x3abc\n"),
        ),
        (
            "puts pre[string length {a]b}]post\nputs [string length abc][string length xyz]\nputs x[string length abc]\n",
            Some("pre3post\n33\nx3\n"),
        ),
        (
            "set x 1\nputs \"[string range {a]} $x 1]\"\nputs \"p[string range {a]} $x 1]q$x\"\n",
            Some("]\np]q1\n"),
        ),
        ("puts a\"x[string length abc]y\n", Some("a\"x3y\n")),
        ("puts a[string length abc]\\", Some("a3\\\n")),
        ("puts \"$[string length abc]\"\n", Some("$3\n")),
        ("puts \"$:[string toupper :bar]\"\n", Some("$::BAR\n")),
        ("puts \"\\x[string range abc 2 1]3\"\n", Some("x3\n")),
        (
            "proc p {x} {puts \"$x[string length abc]\"; puts \"$x[string range abc 2 1]3\"}; p A\n",
            Some("A3\nA3\n"),
        ),
    ];
    for series in RELEASES {
        let version = tcl_dialect::TclVersion::from_version_string(series).unwrap();
        let tclsh = witness_tclsh(version);
        for (index, (source, expected)) in cases.into_iter().enumerate() {
            let output = absent_config_home().with_extension("tcl");
            run_tcl(&[
                "opt",
                "--source",
                source,
                "--profile",
                "full",
                "--dialect",
                &format!("tcl{series}"),
                "--output",
                output.to_str().expect("UTF-8 output path"),
            ]);
            let rewritten = std::fs::read_to_string(&output).expect("read optimised script");
            std::fs::remove_file(output).expect("remove optimised script");
            if index == 0 {
                assert_eq!(rewritten.trim_end(), r#"puts "x3y""#, "tcl{series}");
            }
            let Some(tclsh) = &tclsh else { continue };
            let before = run_tclsh_file(&tclsh.path, source).expect("run original");
            let expected =
                expected.map_or_else(|| format!("v={}\n", tclsh.patchlevel), str::to_owned);
            assert!(before.success() && before.stderr.is_empty(), "{before:?}");
            assert_eq!(before.stdout, expected.as_bytes(), "tcl{series}: {source}");
            let after = run_tclsh_file(&tclsh.path, &rewritten).expect("run optimised");
            assert_eq!(after, before, "tcl{series}:\n{source}\n{rewritten}");
        }
    }
}

/// `tcl opt --profile full` over `source` under the Jim dialect.
fn opt_under_jim(source: &str) -> String {
    run_tcl(&[
        "opt",
        "--source",
        source,
        "--profile",
        "full",
        "--dialect",
        "jim",
    ])
}

/// Run `source` and its `opt` rewrite under the reference tclsh of each of
/// `releases`: both print `printed`.
fn both_print(source: &str, releases: &[&str], printed: &str) {
    let tclshs = tclshs_from("8.4");
    for (series, tclsh) in tclshs
        .iter()
        .filter(|(series, _)| releases.contains(series))
    {
        let optimised = statements_of(&opt_under(source, series));
        for program in [source, optimised.as_str()] {
            assert_eq!(
                run_tclsh(tclsh, program),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{program}"
            );
        }
    }
}

/// tclsh 8.5.19 to 9.1.0 print 2^64 as `1.844674407370955e+19`, which reads
/// back as 2^64 - 2048, so the folder writes no literal for it: `entier` of
/// the stored value is still 18446744073709551616, and the printed double is
/// still tclsh's own spelling.
#[test]
fn opt_writes_no_literal_for_a_double_whose_spelling_does_not_read_back() {
    let source = "set x [expr {2.0**64}]\nputs [expr {entier($x)}]\nputs [expr {2.0**64}]\n";
    for series in ["8.5", "8.6", "9.0", "9.1"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            !optimised.contains("e+19"),
            "tcl{series}: a lossy literal was written\n{optimised}"
        );
    }
    both_print(
        source,
        &["8.5", "8.6", "9.0", "9.1"],
        "18446744073709551616\n1.844674407370955e+19\n",
    );
}

/// Tcl 8.4 and Jim print a computed double with `%.12g`: the folder spells
/// one that reads back the way they do (`1e-05`) and writes none for one
/// that does not (`1.0/3` is `0.333333333333`, whose `string length` is 14
/// on 8.4, not the 18 of 8.5's spelling) — #2395.
#[test]
fn opt_spells_doubles_as_tcl_8_4_and_jim_do() {
    let source = "puts [expr {1e-5 * 1}]\nset y [expr {1.0/3}]\nputs $y\nputs [string length $y]\n";
    let tcl84 = statements_of(&opt_under(source, "8.4"));
    let jim = statements_of(&opt_under_jim(source));
    for (dialect, optimised) in [("tcl8.4", &tcl84), ("jim", &jim)] {
        assert!(
            !optimised.contains("0.3333333333333333") && !optimised.contains("puts 18"),
            "{dialect}: folded under 8.5's spelling\n{optimised}"
        );
        assert!(!optimised.contains("1e-5\n"), "{dialect}:\n{optimised}");
    }
    assert!(tcl84.contains("puts 1e-05"), "{tcl84}");
    both_print(source, &["8.4"], "1e-05\n0.333333333333\n14\n");
    let later = statements_of(&opt_under(source, "8.6"));
    assert!(later.contains("puts 1e-5"), "{later}");
}

/// A script that sets `tcl_precision` changes how 8.4 to 8.6 print a double
/// (9.0 removed the variable): the folder spells no computed double there,
/// and folds as before under 9.0 and 9.1.
#[test]
fn opt_spells_no_double_where_the_script_sets_tcl_precision() {
    let source = "set tcl_precision 6\nset a [expr {1.5 * 2}]\nputs $a\nputs [expr {1.0/3}]\n";
    for series in ["8.4", "8.5", "8.6"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            !optimised.contains("puts 3.0") && !optimised.contains("0.3333"),
            "tcl{series}: a double folded under a script-set precision\n{optimised}"
        );
    }
    for series in ["9.0", "9.1"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains("puts 3.0"), "tcl{series}:\n{optimised}");
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = statements_of(&opt_under(source, series));
        assert_eq!(
            run_tclsh(&tclsh, source),
            run_tclsh(&tclsh, &optimised),
            "tclsh{series}:\n{optimised}"
        );
    }
    // A name the program computes may be `tcl_precision` too.
    let computed = "set v tcl_\nappend v precision\nset $v 6\nputs [expr {1.5 * 2}]\n";
    let optimised = statements_of(&opt_under(computed, "8.6"));
    assert!(!optimised.contains("puts 3.0"), "{optimised}");
}

/// tclsh 8.4.20 and 8.5.19 print a computed `INT64_MIN` as `-8`
/// (`TclFormatInt`), so the folder leaves the computation for the program's
/// own runtime there; 8.6 onward print the digits, which the folder writes.
#[test]
fn opt_writes_no_literal_for_int64_min_where_the_release_prints_minus_eight() {
    let source = "puts [expr {-9223372036854775807 - 1}]\n\
                  puts [string length [expr {~9223372036854775807}]]\n\
                  proc h {} {return [expr {int(-9223372036854775808.0)}]}\nputs [h]\n";
    for series in ["8.4", "8.5"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            !optimised.contains("9223372036854775808\n") && !optimised.contains("puts 20"),
            "tcl{series}: folded the digits\n{optimised}"
        );
    }
    for series in ["8.6", "9.0", "9.1"] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            optimised.contains("puts -9223372036854775808"),
            "tcl{series}:\n{optimised}"
        );
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let printed = if series < "8.6" {
            "-8\n2\n-8\n"
        } else {
            "-9223372036854775808\n20\n-9223372036854775808\n"
        };
        let optimised = statements_of(&opt_under(source, series));
        for program in [source, optimised.as_str()] {
            assert_eq!(
                run_tclsh(&tclsh, program),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{program}"
            );
        }
    }
}

/// The one-word `set y` reads `y`, so the store feeding it is live (#2264):
/// `proc p {} { set y 5; set y }` returns 5 under tclsh 8.4 to 9.1, and `tcl
/// opt` keeps `set y 5` rather than leaving a getter that raises. `tcl diag`
/// draws no W211 on that store, and W210 on a getter nothing set.
#[test]
fn opt_keeps_the_store_a_one_word_set_reads() {
    let programs = [
        ("proc p {} { set y 5; set y }\nputs [p]\n", "5\n"),
        (
            "proc p {} { set y 5; set y; return ok }\nputs [p]\n",
            "ok\n",
        ),
        ("proc p {} { set {$x} 5; set {$x} }\nputs [p]\n", "5\n"),
        ("proc p {} { set y 5; ::set y }\nputs [p]\n", "5\n"),
        ("proc p {} { set y 5; if {1} { set y } }\nputs [p]\n", "5\n"),
        ("proc p {} { set y 5; incr y }\nputs [p]\n", "6\n"),
        ("proc p {n} { set y 5; set $n }\nputs [p y]\n", "5\n"),
        // A computed key of a bareword array reads the array, so every
        // element store stays live (S14).
        ("proc p {k} { set a(x) 1; set a($k) }\nputs [p x]\n", "1\n"),
        (
            "proc p {k} { set a(x) 1; set a([string trim $k]) }\nputs [p x]\n",
            "1\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, printed) in programs {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{source}"
            );
            rewrite_behaves_alike(source, series, &tclsh);
        }
        let dialect = format!("tcl{series}");
        let found = diagnostics_at(programs[0].0, &dialect, &[]);
        assert!(
            !found.iter().any(|(_, _, code)| code == "W211"),
            "{dialect}: {found:?}"
        );
        let computed = diagnostics_at(programs[7].0, &dialect, &[]);
        assert!(
            !computed.iter().any(|(_, _, code)| code == "W211"),
            "{dialect}: {computed:?}"
        );
        let unused = diagnostics_at("proc q {} { set unused 5; return ok }\n", &dialect, &[]);
        assert!(
            unused.iter().any(|(_, _, code)| code == "W211"),
            "{dialect}: {unused:?}"
        );
        let missing = diagnostics_at("proc p {} { set missing }\n", &dialect, &[]);
        assert!(
            missing.iter().any(|(_, _, code)| code == "W210"),
            "{dialect}: {missing:?}"
        );
    }
}

/// 8.5's `format %d` takes its digits from that same spelling, so the folder
/// writes `-8` for a literal `INT64_MIN` there and the digits elsewhere
/// (#2485).
#[test]
fn opt_formats_int64_min_as_the_release_formats_it() {
    let source = "puts [format %d -9223372036854775808]\n\
                  puts [format \"%05d %x\" -9223372036854775808 -9223372036854775808]\n";
    let digits = "puts -9223372036854775808\nputs {-9223372036854775808 8000000000000000}";
    for (series, folded) in [
        ("8.4", digits),
        ("8.5", "puts -8\nputs {-0008 8000000000000000}"),
        ("8.6", digits),
        ("9.0", "puts 0\nputs {00000 0}"),
    ] {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains(folded), "tcl{series}:\n{optimised}");
    }
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = statements_of(&opt_under(source, series));
        assert_eq!(
            run_tclsh(&tclsh, &optimised),
            run_tclsh(&tclsh, source),
            "tclsh{series}:\n{optimised}"
        );
    }
}

/// A procedure a condition calls with a variable's name reads and writes
/// that variable through `upvar` (#2415): `if {[bump n] == 2}` sees the `1`
/// stored before it under tclsh 8.4 to 9.1, so `tcl opt` keeps `set n 1` and
/// `tcl diag` reports no W220 on it. The same holds for a callee in a `catch`
/// script, in a condition or a command's words.
#[test]
fn opt_keeps_the_store_an_upvar_callee_reads_in_a_condition() {
    const BUMP: &str = "proc bump {name {by 1}} {upvar 1 $name v; incr v $by}\n";
    let programs = [
        (
            "set n 1\nif {[bump n] == 2} {puts yes} else {puts no}\nputs $n\n",
            "yes\n2\n",
        ),
        (
            "proc p {} {\n    set m 1\n    if {[bump m] == 2} {puts yes} else {puts no}\n    puts $m\n}\np\n",
            "yes\n2\n",
        ),
        (
            "set a 1\nset b 5\nif {[bump a] == 2 && [bump b] == 6} {puts yes}\nputs \"$a $b\"\n",
            "yes\n2 6\n",
        ),
        (
            "proc twice {name} {upvar 1 $name w; bump w; bump w}\nset n 1\nif {[twice n] == 3} {puts yes}\nputs $n\n",
            "yes\n3\n",
        ),
        (
            "set n 1\nif {[catch {bump n} msg]} {puts err} else {puts ok}\nputs $n\n",
            "ok\n2\n",
        ),
        (
            "set n 1\nset r [catch {bump n} msg]\nputs \"$r $n\"\n",
            "0 2\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        let dialect = format!("tcl{series}");
        for (program, printed) in programs {
            let source = format!("{BUMP}{program}");
            assert_eq!(
                run_tclsh(&tclsh, &source),
                Some((true, printed.to_owned())),
                "tclsh{series}:\n{source}"
            );
            rewrite_behaves_alike(&source, series, &tclsh);
            let found = diagnostics_at(&source, &dialect, &[]);
            assert!(
                !found.iter().any(|(_, _, code)| code == "W220"),
                "{dialect}: {source}\n{found:?}"
            );
        }
    }
    // `incr` refuses the string, so `catch` returns 1 and the store is what
    // the program prints last.
    let refused = format!("{BUMP}set n foo\nif {{[catch {{bump n}} msg]}} {{puts err}}\nputs $n\n");
    for (series, tclsh) in tclshs_from("8.4") {
        assert_eq!(
            run_tclsh(&tclsh, &refused),
            Some((true, "err\nfoo\n".to_owned()))
        );
        rewrite_behaves_alike(&refused, series, &tclsh);
    }
}

/// A `foreach` or `lmap` list word substitutes once, before the loop binds
/// its variables, and what it writes or unsets is the frame's (#2262):
/// `foreach v [incr n] {}` leaves `n` at 2 under tclsh 8.4 to 9.1, so `tcl
/// opt` keeps `puts $n` rather than folding the stale 1. A braced list word
/// substitutes nothing.
#[test]
fn opt_preserves_variable_effects_of_foreach_list_words() {
    let increment = "proc p {} { set n 1; foreach v [incr n] {}; puts $n }\np\n";
    let unbind = "proc q {} { set x 1; foreach v [unset x] {}; puts [info exists x] }\nq\n";
    let pairs = "proc p {} { set n 1; foreach a [incr n] b [incr n] {}; puts $n }\np\n";
    let literal = "proc p {} { set n 1; foreach v {[incr n]} {}; puts $n }\np\n";
    let top_level = "set n 1\nforeach v [incr n] {}\nputs $n\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, expected) in [
            (increment, "2"),
            (unbind, "0"),
            (pairs, "3"),
            (literal, "1"),
            (top_level, "2"),
        ] {
            assert_eq!(
                run_tclsh(&tclsh, source),
                Some((true, format!("{expected}\n"))),
                "tclsh{series}:\n{source}"
            );
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
    let lmap = "proc p {} { set n 1; lmap v [incr n] {}; puts $n }\np\n";
    for (series, tclsh) in tclshs_from("8.6") {
        assert_eq!(run_tclsh(&tclsh, lmap), Some((true, "2\n".to_owned())));
        rewrite_behaves_alike(lmap, series, &tclsh);
    }
    let rewritten = statements_of(&opt_under(increment, "8.6"));
    assert!(!rewritten.contains("puts 1"), "{rewritten}");
}

fn assert_tclsh_output(tclsh: &str, program: &str, expected: &str, context: &str) {
    let output = run_tclsh_file(Path::new(tclsh), program).expect("run pinned Tcl");
    assert_eq!(output.exit_code, Some(0), "{context}: {program}");
    assert!(output.stderr.is_empty(), "{context}: {:?}", output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "{context}: {program}"
    );
}

/// A computed command word may name `rename`, so a statement whose head is
/// `$cmd`, `{*}$cmd` or `${ns}::rename` (`::rename` where `ns` is empty)
/// leaves `expr` untrusted as an embedded `[$cmd]` does, and O115 keeps the
/// nested `expr` (#2218).
#[test]
fn opt_keeps_the_nested_expr_a_computed_head_may_rebind() {
    const DOUBLE: &str = "proc double_expr {x} {\n    return [expr {[expr {$x * 2}]}]\n}\n";
    const SHADOW: &str = "proc shadow {e} {return \"<$e>\"}\n";
    let programs = [
        (
            "8.4",
            "proc g {a b c} { $a $b $c }\ng rename ::expr ::realexpr\ng rename ::shadow ::expr\n",
        ),
        (
            "8.5",
            "proc g {cmd} { {*}$cmd }\ng {rename ::expr ::realexpr}\ng {rename ::shadow ::expr}\n",
        ),
        (
            "8.5",
            "set c {rename ::expr ::realexpr}\n{*}$c\nset c {rename ::shadow ::expr}\n{*}$c\n",
        ),
        (
            "8.4",
            "proc g {ns} { ${ns}::rename ::expr ::realexpr; ${ns}::rename ::shadow ::expr }\ng {}\n",
        ),
        (
            "8.4",
            "set ns {}\n${ns}::rename ::expr ::realexpr\n${ns}::rename ::shadow ::expr\n",
        ),
    ];
    for (first, rebinds) in programs {
        let source = format!("{DOUBLE}{SHADOW}{rebinds}puts [double_expr 3]\n");
        for (series, tclsh) in tclshs_from(first) {
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
    let uncalled = format!("{DOUBLE}proc g {{cmd}} {{ $cmd }}\n");
    let report = opt_under(&uncalled, "8.6");
    assert!(!report.contains("O115"), "{report}");
}

/// `tcl opt` sees one file, and any script that sources the file can call its
/// procedures afterwards, so no parameter takes the file's own calls' value
/// (#2134, #2522). Each case is a file and a later caller it cannot see: the
/// rewrite followed by that caller runs as the original followed by it does.
#[test]
fn opt_seeds_no_parameter_a_later_caller_can_pass() {
    let cases = [
        (
            "proc bump {name} {\n upvar 1 $name v\n incr v\n}\nset n 1\nbump n\n",
            "set m 8\nbump m\nputs \"$n $m\"\n",
        ),
        (
            "proc p {a} {if {$a} {return 1}; return 2}\nputs [p 0]\n",
            "puts [p 1]\n",
        ),
        (
            "proc up {name k} {upvar 1 $name v; incr v; if {$k > 1} {up v [expr {$k - 1}]}}\n",
            "set a 0\nup a 3\nputs $a\n",
        ),
        (
            "proc up {n} {if {$n} {return nonzero}; relay 0}\nproc relay {n} {up $n}\n",
            "puts [relay 1]\n",
        ),
        (
            "proc a {x} {if {$x} {return yes}; return no}\nproc b {} {a 0}\n",
            "puts [a 1]\n",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (file, later) in cases {
            let optimised = statements_of(&opt_under(file, series));
            assert_eq!(
                run_tclsh(&tclsh, &format!("{file}{later}")),
                run_tclsh(&tclsh, &format!("{optimised}\n{later}")),
                "tclsh{series}:\n{file}---\n{optimised}"
            );
        }
    }
    let bump = statements_of(&opt_under(cases[0].0, "9.0"));
    assert!(bump.contains("upvar 1 $name v"), "{bump}");
}

#[test]
fn opt_preserves_procedure_binding_at_each_call() {
    let cases = [
        (
            "builtin before and after replacement",
            "proc p {} { set x [string range foobar 0 2]; return $x }\nputs [p]\nproc string {args} { return SHADOW }\nputs [p]\n",
            "foo\nSHADOW\n",
            None,
        ),
        (
            "rooted builtin before and after replacement",
            "proc p {} {set x [::string range foobar 0 2]; return $x}\nputs [p]\nproc string {args} {return SHADOW}\nputs [p]\n",
            "foo\nSHADOW\n",
            None,
        ),
        (
            "global builtin before namespace replacement",
            "namespace eval ops {proc p {} {set x [string range foobar 0 2]; return $x}}\nputs [ops::p]\nproc ops::string {args} {return SHADOW}\nputs [ops::p]\n",
            "foo\nSHADOW\n",
            None,
        ),
        (
            "failed redefinition",
            "proc p {} {set x [string range foobar 0 2]; return $x}\nputs [catch {proc string {{name x y}} {return SHADOW}}]\nputs [p]\n",
            "1\nfoo\n",
            None,
        ),
        (
            "replacement already installed",
            "proc string {args} {return SHADOW}\nproc p {} {set x [string range foobar 0 2]; return $x}\nputs [p]\nputs [p]\n",
            "SHADOW\nSHADOW\n",
            None,
        ),
        (
            "fully qualified noncollision",
            "namespace eval ops {proc string {args} {return LOCAL}}\nputs [::ops::string range foobar 0 2]\n",
            "LOCAL\n",
            Some("puts LOCAL"),
        ),
        (
            "ordinary pure procedure",
            "proc answer {} {return 42}\nputs [answer]\n",
            "42\n",
            Some("puts 42"),
        ),
        (
            "nested call before definition",
            "proc p {} {set x [answer]; return $x}\nputs [catch {p}]\nproc answer {} {return 42}\nputs [p]\n",
            "1\n42\n",
            None,
        ),
        (
            "global procedure before later namespace definition",
            "proc answer {} {return GLOBAL}\nnamespace eval ops {proc p {} {set x [answer]; return $x}}\nputs [ops::p]\nproc ops::answer {} {return LOCAL}\nputs [ops::p]\n",
            "GLOBAL\nLOCAL\n",
            None,
        ),
        (
            "namespace shadow can be absent",
            "proc answer {} {return GLOBAL}\nnamespace eval ops {proc p {} {set x [answer]; return $x}}\nputs [ops::p]\nif {[pid] < 0} {proc ops::answer {} {return LOCAL}}\nputs [ops::p]\n",
            "GLOBAL\nGLOBAL\n",
            None,
        ),
        (
            "namespace shadow can be installed",
            "proc answer {} {return GLOBAL}\nnamespace eval ops {proc p {} {set x [answer]; return $x}}\nputs [ops::p]\nif {[pid] > 0} {proc ops::answer {} {return LOCAL}}\nputs [ops::p]\n",
            "GLOBAL\nLOCAL\n",
            None,
        ),
    ];
    let witnesses = tclshs_from("8.4");
    for (label, source, expected, required_fold) in cases {
        for series in RELEASES {
            let optimised = opt_under(source, series);
            if let Some(required) = required_fold {
                assert!(
                    statements_of(&optimised).contains(required),
                    "{label} tcl{series}: expected {required}\n{optimised}"
                );
            }
            if let Some((_, tclsh)) = witnesses.iter().find(|(release, _)| *release == series) {
                for program in [source, optimised.as_str()] {
                    assert_tclsh_output(tclsh, program, expected, &format!("{label} tcl{series}"));
                }
            }
        }
    }
}

#[test]
fn opt_preserves_local_registry_command_over_global_procedure() {
    let source = concat!(
        "namespace eval ::mathop {proc + args {return SHADOW}}\n",
        "namespace eval ::tcl {proc proof {} {set v [mathop::+ 40 2]; return $v}}\n",
        "puts [::tcl::proof]\n",
    );
    for (release, tclsh) in tclshs_from("8.4") {
        let expected = if release == "8.4" { "SHADOW\n" } else { "42\n" };
        let optimised = opt_under(source, release);
        for program in [source, optimised.as_str()] {
            assert_tclsh_output(&tclsh, program, expected, &format!("tcl{release}"));
        }
    }
}

#[test]
fn opt_preserves_string_replace_bounds_and_release_sensitive_indices() {
    let source = concat!(
        "proc wide_replacement {} {return [string replace abc 0xffffffffffffffff+1 1 X]}\n",
        "puts [list [catch {wide_replacement} result] $result]\n",
        "puts [list [string replace {} -1 0 X] [string replace {} 0 0 X] ",
        "[string replace abc 2 0 X] [string replace abc 1 end ZZ]]\n",
        "set rep [string replace abc 1 1 𝄞]\n",
        "binary scan [encoding convertto utf-8 $rep] H* rephex\n",
        "puts [list [string length $rep] $rephex]\n",
    );
    let optimised84 = statements_of(&opt_under(source, "8.4"));
    assert!(optimised84.contains("puts {X {} abc aZZ}"), "{optimised84}");
    for (series, tclsh) in tclshs_from("8.4") {
        let optimised = rewrite_behaves_alike(source, series, &tclsh);
        assert!(
            optimised.contains("string replace abc 0xffffffffffffffff+1"),
            "{optimised}"
        );
    }
}

/// #2430: `string cat` raises before 8.6, so neither its value nor
/// anything computed from it propagates under 8.5; 8.6 folds the chain.
#[test]
fn opt_does_not_propagate_the_result_of_an_unavailable_subcommand() {
    let source = "proc p {} {
    set x [string cat a b c]
    set y [string length $x]
    return $y
}
puts [p]
";
    let unavailable = statements_of(&opt_under(source, "8.5"));
    assert!(
        unavailable.contains("set x [string cat a b c]"),
        "{unavailable}"
    );
    assert!(
        unavailable.contains("set y [string length $x]"),
        "{unavailable}"
    );
    assert!(unavailable.contains("return $y"), "{unavailable}");

    let available = statements_of(&opt_under(source, "8.6"));
    assert!(available.contains("set x abc"), "{available}");
    assert!(available.contains("set y 3"), "{available}");
    assert!(available.contains("return 3"), "{available}");
}

/// An operator or math function the target release lacks folds nothing:
/// tclsh 8.4.20 rejects `2**3` (`unexpected operator *`), `in`/`ni`
/// (`invalid bareword`) and `max`/`entier`/`isqrt`/`bool` (`unknown math
/// function`); 8.4 to 8.6 reject `lt`/`le`/`gt`/`ge`; 8.5 and 8.6 lack the
/// 9.0 `is*` classifiers; 9.0 lacks 9.1's TIP 745 functions. `eq`/`ne` and
/// `wide` exist from 8.4. Each program prints under every tclsh what its
/// rewrite prints, and a release that has the construct still folds it.
#[test]
fn opt_folds_no_operator_or_function_the_release_lacks() {
    // (expression, value, first release that has it)
    let cases = [
        ("2**3", "8", "8.5"),
        ("1 in {1 2}", "1", "8.5"),
        ("1 ni {1 2}", "0", "8.5"),
        ("\"a\" lt \"b\"", "1", "9.0"),
        ("\"a\" ge \"b\"", "0", "9.0"),
        ("\"a\" eq \"a\"", "1", "8.4"),
        ("\"a\" ne \"b\"", "1", "8.4"),
        ("max(1,2)", "2", "8.5"),
        ("entier(2.5)", "2", "8.5"),
        ("isqrt(17)", "4", "8.5"),
        ("bool(1)", "1", "8.5"),
        ("wide(3)", "3", "8.4"),
        ("isinf(1.0)", "0", "9.0"),
        ("log2(8)", "3.0", "9.1"),
        ("cbrt(8)", "2.0", "9.1"),
    ];
    for (expression, value, since) in cases {
        let source = format!("puts [expr {{{expression}}}]\n");
        for series in RELEASES {
            let optimised = statements_of(&opt_under(&source, series));
            let folded = optimised.contains(&format!("puts {value}"));
            assert_eq!(
                folded,
                series >= since,
                "tcl{series}: `{expression}` folded={folded}\n{optimised}"
            );
        }
        for (series, tclsh) in tclshs_from("8.4") {
            rewrite_behaves_alike(&source, series, &tclsh);
        }
    }
}

/// Jim's `pow` is its `**` operator: jimsh 0.84 prints `8` for `pow(2,3)`
/// and `0` for `pow(2,-1)`, where every tclsh prints `8.0` and `0.5`, so
/// the folder writes neither under Jim and still folds a double operand.
#[test]
fn opt_folds_no_integer_pow_under_jim() {
    let optimised = statements_of(&opt_under_jim(
        "puts [expr {pow(2,3)}]\nputs [expr {pow(2,-1)}]\nputs [expr {pow(2.0,3)}]\n",
    ));
    assert!(
        !optimised.contains("puts 8.0\nputs") && !optimised.contains("puts 0.5"),
        "{optimised}"
    );
    assert!(optimised.trim_end().ends_with("puts 8.0"), "{optimised}");
    let tcl = statements_of(&opt_under("puts [expr {pow(2,3)}]\n", "8.6"));
    assert!(tcl.contains("puts 8.0"), "{tcl}");
}

/// tclsh 8.4.20 raises on a double literal outside the double range
/// (`4.9e-324`: `floating-point value too large to represent`) and on
/// reading a subnormal back from text (`set x 1e-310; expr {$x * 1}`), but
/// computes and prints a subnormal (`1e-300 * 1e-10` is `1e-310`). Each
/// program's rewrite under 8.4 behaves as the program does, and a computed
/// subnormal is not written as a literal 8.4 cannot read back.
#[test]
fn opt_under_8_4_keeps_what_its_double_range_decides() {
    let programs = [
        "puts [expr {4.9e-324}]\n",
        "puts [expr {1e-310 * 1}]\n",
        "set x 1e-310\nputs [expr {$x * 1}]\n",
        "set y [expr {1e-300 * 1e-10}]\nputs [expr {$y * 1}]\n",
        "puts [expr {1e-400}]\n",
    ];
    for source in programs {
        let optimised = statements_of(&opt_under(source, "8.4"));
        assert!(!optimised.contains("set y 1e-310"), "{optimised}");
        for (series, tclsh) in tclshs_from("8.4").iter().filter(|(s, _)| *s == "8.4") {
            rewrite_behaves_alike(source, series, tclsh);
        }
    }
}

/// `format %g` is C's `%g` at its own default precision, which
/// `tcl_precision` never reaches: after `set tcl_precision 3`, tclsh 8.4.20
/// to 9.1.0 all print `format %g 1.23456` as `1.23456`, while a computed
/// double's own string rep (`format %s [expr {...}]`) is `1.23` through 8.6.
/// So the folder still folds the first and leaves the second under 8.4 to
/// 8.6.
#[test]
fn opt_folds_format_g_whatever_tcl_precision_holds() {
    let source = "set tcl_precision 3\nputs [format %g 1.23456]\n\
                  puts [format %s [expr {1.23456 * 1}]]\n";
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        assert!(
            optimised.contains("puts 1.23456\n"),
            "tcl{series}:\n{optimised}"
        );
        if series < "9.0" {
            assert!(
                optimised.contains("[expr {1.23456 * 1}]"),
                "tcl{series}:\n{optimised}"
            );
        }
    }
    for (series, tclsh) in tclshs_from("8.4") {
        rewrite_behaves_alike(source, series, &tclsh);
    }
}

/// A module that shadows `incr` keeps the transfer summaries of the
/// procedures that do not name it, so `tcl opt` folds `puts [c]` to the
/// `puts 1` it gives with no shadow, and keeps the call to `user`, whose
/// `incr y` runs the module's `proc` (#2408). The original and the
/// optimised program print `1`, `shadowed` and `0` under every release.
#[test]
fn opt_folds_a_caller_where_the_module_shadows_a_builtin_it_does_not_name() {
    let source = "proc incr {args} {puts shadowed; return 0}\n\
        proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}\n\
        proc c {} {set x 0; bump x; return $x}\n\
        proc user {} {set y 0; incr y; return $y}\n\
        puts [c]\nputs [user]\n";
    let tclshs = tclshs_from("8.4");
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains("puts 1\n"), "tcl{series}: {optimised}");
        assert!(
            optimised.contains("puts [user]"),
            "tcl{series}: {optimised}"
        );
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(tclsh, text),
                    Some((true, "1\nshadowed\n0\n".to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
}

/// A typed update can call a shadowing procedure with observable effects
/// even when its destination appears dead to the optimiser (C199).
#[test]
fn opt_keeps_updates_with_rebound_command_heads() {
    let programs = [
        (
            "proc incr {args} {puts side; return 0}\n\
             proc go {} {set y 0; incr y}\ngo\nincr z\nputs done\n",
            true,
            "side\nside\ndone\n",
        ),
        (
            "proc incr {args} {puts side; return 0}\n\
             proc go {} {set y 0; incr y; return}\ngo\n",
            true,
            "side\n",
        ),
        (
            "namespace eval ns {\n    proc incr {args} {puts side; return 0}\n\
                 proc go {} {set y 0; incr y; return}\n}\nns::go\nputs done\n",
            true,
            "side\ndone\n",
        ),
        (
            "proc incr {args} {rename bump {}; proc bump {name} {upvar 1 $name v; set v 7}; return 0}\n\
             proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}\n\
             proc c {} {set x 0; bump x; return $x}\n\
             proc go {} {set y 0; incr y}\ngo\nputs [c]\n",
            true,
            "7\n",
        ),
        (
            "proc incr {args} {interp alias {} bump {} set x 5; return 0}\n\
             proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}\n\
             proc c {} {set x 0; bump x; return $x}\nincr y\nputs [c]\n",
            false,
            "",
        ),
    ];
    let builtin = "proc go {} {set y 0; incr y; return}\ngo\nputs done\n";
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, succeeds, output) in programs {
            assert_eq!(
                run_tclsh(&tclsh, program),
                Some((succeeds, output.to_owned())),
                "tclsh{series}:\n{program}"
            );
            rewrite_behaves_alike(program, series, &tclsh);
        }
        let optimised = rewrite_behaves_alike(builtin, series, &tclsh);
        assert!(!optimised.contains("incr y"), "tclsh{series}:\n{optimised}");
    }
}

/// An unloaded library command can call a replacement handler that writes
/// the calling procedure's frame (C188).
#[test]
fn opt_keeps_caller_writes_from_a_rebound_autoload_handler() {
    let source = "rename unknown _unknown\n\
        proc unknown {args} {uplevel 1 {set x 99}; return}\n\
        proc p {} {set x 1; array set a {k v}; parray a; return $x}\n\
        puts [p]\n";
    let default_handler = "proc p {} {set x 1; array set a {k v}; parray a; return $x}\n\
        puts [p]\n";
    let already_loaded = format!("auto_load parray\n{source}");
    both_print(source, &RELEASES, "99\n");
    both_print(&already_loaded, &RELEASES, "a(k) = v\n1\n");
    both_print(default_handler, &RELEASES, "a(k) = v\n1\n");
}

/// A procedure that calls one the file defines later has a transfer summary
/// where the load cannot run it first, so `tcl opt` folds `puts [c]` to the
/// `puts 2` it gives with the callee defined first (#2407); the original and
/// the optimised program print `2` under every release. Where `update` runs
/// a stored callback that calls `c` before `bump` exists, the first `twice x`
/// fails inside `catch`, and tclsh prints `0` and then `2`: nothing folds.
/// The same holds where a renamed wrapper runs `c` before `bump` exists. A
/// call through such a wrapper that fails where tclsh fails it (`invalid
/// command name "label"`) keeps the dead store that makes the call.
#[test]
fn opt_folds_through_a_call_to_a_procedure_defined_later() {
    let source = "proc twice {name} {upvar 1 $name w; bump w; bump w}\n\
        proc bump {name} {upvar 1 $name v; incr v}\n\
        proc c {} {set x 0; twice x; return $x}\nputs [c]\n";
    let tclshs = tclshs_from("8.4");
    for series in RELEASES {
        let optimised = statements_of(&opt_under(source, series));
        assert!(optimised.contains("puts 2"), "tcl{series}: {optimised}");
        for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
            for text in [source, optimised.as_str()] {
                assert_eq!(
                    run_tclsh(tclsh, text),
                    Some((true, "2\n".to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
    let early = "proc twice {name} {upvar 1 $name w; bump w; bump w}\n\
        proc c {} {set x 0; catch {twice x}; return $x}\n\
        after 0 {puts [c]}\nupdate\n\
        proc bump {name} {upvar 1 $name v; incr v}\nputs [c]\n";
    let renamed = "proc twice {name} {upvar 1 $name w; bump w; bump w}\n\
        proc c {} {set x 0; twice x; return $x}\n\
        proc runner {} {puts [c]}\nrename runner early\ncatch {early}\n\
        proc bump {name} {upvar 1 $name v; incr v}\nearly\n";
    let undefined = "proc main {} {set a [label abc]; return 1}\n\
        proc runner {} {main}\nrename runner early\n\
        puts [catch {early} r]\nputs $r\n\
        proc label {x} {return [string length $x]}\nputs [early]\n";
    for (program, kept, printed) in [
        (early, "return $x", "0\n2\n"),
        (renamed, "puts [c]", "2\n"),
        (
            undefined,
            "set a [label abc]",
            "1\ninvalid command name \"label\"\n1\n",
        ),
    ] {
        for series in RELEASES {
            let optimised = statements_of(&opt_under(program, series));
            assert!(optimised.contains(kept), "tcl{series}: {optimised}");
            for (_, tclsh) in tclshs.iter().filter(|(found, _)| *found == series) {
                for text in [program, optimised.as_str()] {
                    assert_eq!(
                        run_tclsh(tclsh, text),
                        Some((true, printed.to_owned())),
                        "tclsh{series}:\n{text}"
                    );
                }
            }
        }
    }
}

/// `tcl opt` folds a call to a procedure only where the callee is proved to
/// reach its `return` (#2390): an unset read in a statement, a condition, a
/// nested substitution or an expression; an `incr` of a word that is not an
/// integer; a call to a procedure that raises under its literal words; a
/// builtin whose route proves nothing (`string index`); a loop whose pass
/// raises; a `set` with too many words; and an `upvar` into a missing
/// namespace, onto an element of a scalar, onto a local that exists or at a
/// level past the caller each keep the call, and tclsh 8.4 to 9.1
/// raise the same error before and after. A call the callee is proved to
/// complete still folds, through an enumerated loop and an `upvar` too.
#[test]
fn opt_folds_no_call_whose_callee_may_raise_before_its_return() {
    let kept = [
        "proc p {} {set y $undefined; return foo}\nputs [p]\n",
        "proc p {} {if {$undefined} {return foo}; return foo}\nputs [p]\n",
        "proc p {} {set y [string length $undefined]; return foo}\nputs [p]\n",
        "proc q {} {set x [expr {$undef2 * 0}]; return 7}\nputs [q]\n",
        "proc p {a} {incr a; return foo}\nputs [p nope]\n",
        "proc mb {x} {incr x}\nproc c {} {mb foo; return 0}\nputs [c]\n",
        "proc p {a} {string index abc $a; return foo}\nputs [p bogus]\n",
        "proc f {n} {for {set i 0} {$i < $n} {incr i} {incr t x}; return 0}\nputs [f 3]\n",
        "proc b {m} {upvar 1 $m v; incr v}\nproc p {} {set n 1; b ::no::n; return 5}\nputs [p]\n",
        "proc b {m} {set v 0; upvar 1 $m v; incr v}\nproc p {} {set n 1; b n; return 5}\nputs [p]\n",
        "proc b {m} {upvar 2 $m v; incr v}\nproc p {} {set n 1; b n; return 5}\nputs [p]\n",
        "proc b {m} {upvar 1 $m v; return 5}\nproc p {} {set n 1; b n(1); return 7}\nputs [p]\n",
        "set g 1\nproc b {} {upvar #0 g(k) v; return 5}\nproc p {} {b; return 7}\nputs [p]\n",
        "proc p {} {set x 1 2; return foo}\nputs [p]\n",
    ];
    let folded = [
        ("proc p {a} {incr a; return foo}\nputs [p 5]\n", "puts foo"),
        ("proc p {} {set y 1; return $y}\nputs [p]\n", "puts 1"),
        (
            "proc mb {x} {incr x}\nproc c {} {mb 4; return 0}\nputs [c]\n",
            "puts 0",
        ),
        (
            "proc f {n} {set t 0; for {set i 0} {$i < $n} {incr i} {incr t 2}; return $t}\nputs [f 3]\n",
            "puts 6",
        ),
        (
            "proc b {m} {upvar 1 $m v; incr v}\nproc p {} {set n 1; b n; return $n}\nputs [p]\n",
            "puts 2",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for source in kept {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                !optimised
                    .lines()
                    .any(|line| line.starts_with("puts ") && !line.contains('[')),
                "tcl{series}: the call is folded\n{source}\n---\n{optimised}"
            );
        }
        for (source, call) in folded {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                optimised.lines().any(|line| line == call),
                "tcl{series}: expected {call}\n{source}\n---\n{optimised}"
            );
        }
    }
}

/// A `return`, `break` or error completion inside a command substitution
/// leaves the script the substitution runs in; it gives the enclosing
/// command no value (#2394). `tcl opt` keeps each such substitution, at the
/// top level and in a procedure, nested in a builtin or list-built, and no
/// call folds to the `return` after it, however the `return` is spelled or
/// preceded. tclsh 8.4 to 9.1 print and exit alike before and after: a
/// procedure returns 7, the error reaches `catch`, and `break` ends the loop.
#[test]
fn opt_folds_no_substitution_that_leaves_its_script() {
    let programs = [
        (
            "proc p {} {set x [string length [return 7]]; return 2}\nputs [p]\n",
            "[return 7]",
        ),
        (
            "proc p {} {set x [return 7]; return 2}\nputs [p]\n",
            "[return 7]",
        ),
        (
            "proc p {} {puts [string length [return 7]]; return 2}\nputs [p]\n",
            "[return 7]",
        ),
        (
            "proc p {} {set x [list [return -code ok 7]]; return 2}\nputs [p]\n",
            "[return -code ok 7]",
        ),
        (
            "proc p {} {set x [string length [return -code error boom]]; return 2}\n\
             puts [catch {p} m]; puts $m\n",
            "[return -code error boom]",
        ),
        (
            "foreach i {1 2} {set x [string length [break]]; puts $i}\nputs done\n",
            "[break]",
        ),
        (
            "proc p {} {set x [expr {[set y 0; return 7] + 1}]; return 2}\nputs [p]\n",
            "puts [p]",
        ),
        (
            "proc p {} {set x [expr {[::return 7] + 1}]; return 2}\nputs [p]\n",
            "puts [p]",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, kept) in programs {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                optimised.contains(kept),
                "tcl{series}: {kept} is folded\n{source}\n---\n{optimised}"
            );
        }
    }
}

/// A file a program sources that defines `peek`, a command the module cannot
/// see that reads its caller's `s`.
const PEEK_LIB: &str = "proc peek {} {uplevel 1 {puts P$s}}\n";

/// A file a program sources that traces writes to `f` in the frame that
/// sources it, printing each value stored.
const WRITE_TRACE: &str =
    "trace add variable f write {apply {{n1 n2 op} {upvar 1 $n1 v; puts T$v}}}\n";

/// Run `script` under `tclsh` from a fresh directory holding `files`, so a
/// relative `source` finds them.
fn run_tclsh_beside(tclsh: &str, script: &str, files: &[(&str, &str)]) -> Option<(bool, String)> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "value-transfers-cli-beside-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).ok()?;
    for (name, text) in files {
        std::fs::write(dir.join(name), text).ok()?;
    }
    std::fs::write(dir.join("main.tcl"), script).ok()?;
    let output = std::process::Command::new(tclsh)
        .arg("main.tcl")
        .current_dir(&dir)
        .env("LC_ALL", "C.UTF-8")
        .output();
    let _ = std::fs::remove_dir_all(&dir);
    let output = output.ok()?;
    Some((
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

/// Each `(program, printed, kept)`: `tcl opt` keeps the text `kept` under
/// every release from `first`, and the program and its rewrite print
/// `printed` under each reference interpreter, beside `files`.
fn assert_rewrites_keep(first: &str, files: &[(&str, &str)], programs: &[(&str, &str, &str)]) {
    for &(program, _, kept) in programs {
        for series in RELEASES.iter().filter(|&&series| series >= first) {
            let optimised = statements_of(&opt_under(program, series));
            assert!(
                optimised.contains(kept),
                "tcl{series} lost {kept:?}:\n{program}\n---\n{optimised}"
            );
        }
    }
    for (series, tclsh) in tclshs_from(first) {
        for &(program, printed, _) in programs {
            let optimised = statements_of(&opt_under(program, series));
            for text in [program, optimised.as_str()] {
                assert_eq!(
                    run_tclsh_beside(&tclsh, text, files),
                    Some((true, printed.to_owned())),
                    "tclsh{series}:\n{text}"
                );
            }
        }
    }
}

/// #2305: at the top level `x` and `::x` name one variable, so a read of
/// `$::x` observes `set x 1`. Sinking the store into the branch that reads
/// `$x` left the other spelling reading no variable.
#[test]
fn opt_keeps_a_store_a_root_frame_peer_reads() {
    assert_rewrites_keep(
        "8.4",
        &[],
        &[
            (
                "set x 1\nif {[llength $argv] == 9} {puts $x}\nputs $::x\n",
                "1\n",
                "set x 1\nif",
            ),
            (
                "set x 1\nif {[llength $argv] == 9} {puts $x} else {puts $::x}\n",
                "1\n",
                "set x 1\nif",
            ),
        ],
    );
}

/// A store another frame or another name of the same cell observes is not
/// moved into a branch (#2415): an `upvar` callee in the condition reads it,
/// a `global` makes it the program's, and `upvar 0` gives it a second name.
#[test]
fn opt_keeps_a_store_an_alias_observes() {
    assert_rewrites_keep(
        "8.4",
        &[],
        &[
            (
                "proc show {n} {upvar 1 $n v; return $v}\n\
                 proc p {} {set x 1; if {[show x] eq \"9\"} {puts $x}; puts done}\np\n",
                "done\n",
                "set x 1; if",
            ),
            (
                "proc p {} {global x; set x 1; if {[llength $::argv] == 9} {puts $x}}\n\
                 p\nputs $x\n",
                "1\n",
                "set x 1; if",
            ),
            (
                "proc p {} {upvar 0 s t; set s 1\n\
                 if {[llength $::argv] == 9} {puts $s} else {puts $t}}\np\n",
                "1\n",
                "set s 1\nif",
            ),
        ],
    );
}

/// A store only code the module cannot see reads survives: `peek`, defined
/// in a sourced file, reads the caller's `s` through `uplevel`, and a write
/// trace a sourced file adds prints every value stored to `f`, so neither
/// sinking the store nor folding an `append` chain into one store is sound.
#[test]
fn opt_keeps_a_store_only_unseen_code_reads() {
    assert_rewrites_keep(
        "8.4",
        &[("lib.tcl", PEEK_LIB)],
        &[(
            "source lib.tcl\nproc p {} {set s 1; if {[peek] eq \"9\"} {puts $s}}\np\n",
            "P1\n",
            "set s 1; if",
        )],
    );
    assert_rewrites_keep(
        "8.5",
        &[("trace.tcl", WRITE_TRACE)],
        &[
            (
                "proc p {} {source trace.tcl; set f 1\n\
                 if {[llength $::argv] == 9} {puts $f}}\np\n",
                "T1\n",
                "set f 1\nif",
            ),
            (
                "proc p {} {source trace.tcl; set f a; append f b; puts $f}\np\n",
                "Ta\nTab\nab\n",
                "set f a; append f b",
            ),
            (
                "source trace.tcl\nset f a\nappend f b\nputs $f\n",
                "Ta\nTab\nab\n",
                "set f a\nappend f b",
            ),
        ],
    );
}

/// #2953: an unread source can replace the `set` that a later procedure
/// invokes. The optimiser keeps the earlier store for either library.
#[test]
fn opt_keeps_stores_after_an_unread_source() {
    let program = "source lib.tcl\nproc p {} {set s 1; set s 2; peek}\np\n";
    let ordinary = "proc peek {} {upvar 1 s v; puts $v}\n";
    let rebound = format!(
        "rename ::set ::original_set\n\
         proc ::set {{name args}} {{\n\
             if {{[llength $args] == 1}} {{puts [lindex $args 0]}}\n\
             uplevel 1 [linsert $args 0 ::original_set $name]\n\
         }}\n{ordinary}"
    );
    for (series, tclsh) in tclshs_from("8.4") {
        for (library, expected) in [(rebound.as_str(), "1\n2\n2\n"), (ordinary, "2\n")] {
            let files = [("lib.tcl", library)];
            let original = run_tclsh_beside(&tclsh, program, &files);
            assert_eq!(original, Some((true, expected.to_owned())), "tclsh{series}");
            for profile in ["full", "aggressive"] {
                let optimised =
                    statements_of(&rewrite::opt_under_profile(program, series, profile));
                assert_eq!(
                    run_tclsh_beside(&tclsh, &optimised, &files),
                    original,
                    "tclsh{series} {profile}:\n{optimised}"
                );
                assert!(optimised.contains("set s 1"), "{optimised}");
            }
        }
    }
}

/// A store nothing but SSA reads is still sunk, folded and removed at the
/// top level and in a procedure.
#[test]
fn opt_still_rewrites_a_store_nothing_else_observes() {
    let programs = [
        (
            "proc p {} {set x 1; if {[llength $::argv] == 9} {puts $x}; puts done}\np\n",
            "if {[llength $::argv] == 9} {set x 1; puts $x}",
        ),
        (
            "set x 1\nif {[llength $argv] == 9} {puts $x}\nputs done\n",
            "if {[llength $argv] == 9} {set x 1; puts $x}",
        ),
        ("proc p {} {set s a; append s b; puts $s}\np\n", "set s ab"),
        ("proc p {} {set f 0; set f 1; puts $f}\np\n", "{; set f 1"),
    ];
    for (program, rewritten) in programs {
        for series in RELEASES {
            let optimised = statements_of(&opt_under(program, series));
            assert!(
                optimised.contains(rewritten),
                "tcl{series}:\n{program}\n---\n{optimised}"
            );
        }
    }
    for (series, tclsh) in tclshs_from("8.4") {
        for (program, _) in programs {
            let optimised = statements_of(&opt_under(program, series));
            assert_eq!(
                run_tclsh(&tclsh, program),
                run_tclsh(&tclsh, &optimised),
                "tclsh{series}:\n{program}\n---\n{optimised}"
            );
        }
    }
}

/// O125 keeps a store whose value may raise where it is (#3386).
#[test]
fn a_store_that_may_raise_does_not_sink() {
    for program in [
        "proc f {a c} {set b [expr {1/$a}]; if {$c} {puts $b}; return ok}\nputs [catch {f 0 0} m]$m",
        "proc f {a c} {set b $nope; if {$c} {puts $b}; return ok}\nputs [catch {f 0 0} m]$m",
        "proc f {a c} {set b [expr {$a+1}]; if {$c} {puts $b}; return ok}\nputs [catch {f x 0} m]$m",
        "proc f {a c} {set b [expr {$a+1}]; switch $c {1 {puts $b} default {}}; return ok}\n\
         puts [catch {f x 0} m]$m",
    ] {
        rewrites_that_behave_alike(program, &["--profile", "full"]);
    }
    let source = "proc f {a c} {set b $a; if {$c} {puts $b}; return ok}\nputs [f 2 1][f 2 0]";
    for (series, optimised) in rewrites_that_behave_alike(source, &["--profile", "full"]) {
        assert!(
            optimised.contains("{if {$c} {set b $a; puts $b}"),
            "tclsh{series}:\n{optimised}"
        );
    }
}

/// An arm's value counts only where the `if` or `switch` ends the script.
#[test]
fn a_pack_in_an_arm_depends_on_what_follows() {
    let arm = "set a x; set b y; set c z";
    for (body, packs) in [
        (format!("if {{$k}} {{{arm}}}; list $k"), true),
        (format!("switch $k {{1 {{{arm}}}}}; list $k"), true),
        (format!("if {{$k}} {{{arm}}}"), false),
        (format!("switch $k {{1 {{{arm}}}}}"), false),
        (format!("catch {{{arm}}} m; list $m"), false),
        (format!("if {{$k}} {{if {{$k}} {{{arm}}}}}"), false),
    ] {
        // The global alias keeps the stores.
        let source = format!("proc p {{k}} {{global a b c; {body}}}\nputs [p 1]$a$b$c");
        for (series, optimised) in rewrites_that_behave_alike(&source, &["--profile", "full"]) {
            assert!(
                series == "9.0" || optimised.contains("{x y z}") == packs,
                "tclsh{series}:\n{optimised}"
            );
        }
    }
}

/// A pack whose last `set` O109 removes goes as a whole (#3370).
#[test]
fn a_pack_is_applied_whole_or_not_at_all() {
    for program in [
        "set w 0\nset m 41\nset s 41\nputs [expr {$m + $argc}]\nputs $s",
        "set a 1\nset b 2\nset c 3\nputs [expr {$a + $argc}]\nputs $b\nputs $c",
        "set a x\nset b y\nset c z\nputs $c\nputs [string length $a$argc]\nputs [info exists b]",
        "proc p {n} {set w 0; set m 41; set s 41; puts [expr {$m + $n}]; puts $s}\np 0",
        "proc p {} {\nset t 0\nset u 5\nset c 10; foreach t $c {puts x}\nputs \"$t $u\"\n}\np",
    ] {
        rewrites_that_behave_alike(program, &["--profile", "full"]);
    }
}

/// #3240: packing `set`s keeps the value the script returns and, on Tcl 8.4,
/// the kind of number an `incr` reached at run time sees.
#[test]
fn packed_sets_keep_their_value_and_their_numbers() {
    for program in [
        "proc p {} {set d 1; set cmd incr; set n 9223372036854775807; $cmd n $d; return $n}\nputs [p]",
        "proc p {} {set z a; set cmd incr; set n 1; $cmd n 2147483647; return $n}\nputs [p]",
        "proc p {} {set z a; set y b; set n 1; eval {incr n 2147483647}; return $n,$z,$y}\nputs [p]",
        "proc p {} {global a b c; set a x; set b y; set c z}\nputs [p]",
        "proc p {} {global a b c; catch {set a x; set b y; set c z} m; return $m$a$b$c}\nputs [p]",
        "proc p {q} {global a b c; if {$q} {set a x; set b y; set c z}}\nputs [p 1]",
    ] {
        rewrites_that_behave_alike(program, &["--profile", "full"]);
    }
    let source = "proc p {} {foreach i {1 2} {set a x; set b y; set c z; puts $i$a$b$c$a$b$c}}\np";
    let options = [
        "--profile",
        "full",
        "--disable",
        "O100",
        "--disable",
        "O102",
    ];
    for (series, optimised) in rewrites_that_behave_alike(source, &options) {
        assert_eq!(
            optimised.contains("set a x"),
            series == "9.0",
            "tclsh{series}:\n{optimised}"
        );
    }
}

/// #3273: a `set` that may be another command is not read as a store of its
/// second word, moved or packed.
#[test]
fn no_rewrite_trusts_a_set_that_is_another_command() {
    let bindings = [
        "rename set S\nrename append set",
        "rename set S\nproc set {a b} {return kept}",
        "rename set S\nproc set {a b} {puts called; uplevel 1 [list S $a $b]}",
        "rename set S\ninterp alias {} set {} append",
    ];
    let bodies = [
        "set n 5; puts $n",
        "set n 5; if {$c} {puts $n}; puts end",
        "set n 5; set n 6; puts $n",
        "set n 5; if {$n == 5} {puts a} else {puts b}; puts $n",
        "set n 5; set m 6; set o x; return $n,$m,$o",
        "set n [string length abc]; puts $n",
        "set n [expr {$n + 1}]; puts $n",
    ];
    for binding in bindings {
        for body in bodies {
            let program = format!(
                "{binding}\nproc p {{c}} {{S n 41; S m 2; S o 3\n{body}}}\nputs [p 1]\nputs [p 0]"
            );
            rewrites_that_behave_alike(&program, &["--profile", "full"]);
        }
    }
}

/// #3256: a constant `set` goes only when the rewrites that replace its reads
/// are applied, whatever turns them off.
#[test]
fn a_constant_store_stays_when_its_reads_do() {
    let program = "proc p {x} {\n    set n 41\n    puts $n\n    if {$x} {puts \"n=$n\"}\n}\np 1";
    let suppressed = program.replace("puts $n\n", "puts $n ;# noqa: O100,O102\n");
    let option_sets: [&[&str]; 5] = [
        &["--profile", "full"],
        &["--profile", "full", "--disable", "O100"],
        &["--profile", "full", "--disable", "O102"],
        &[
            "--profile",
            "full",
            "--disable",
            "O100",
            "--disable",
            "O102",
        ],
        &["--profile", "off", "--enable", "O109"],
    ];
    for options in option_sets {
        for source in [program, suppressed.as_str()] {
            for (series, optimised) in rewrites_that_behave_alike(source, options) {
                assert_eq!(
                    optimised.contains("set n 41"),
                    optimised.contains("$n"),
                    "tclsh{series} {options:?}:\n{optimised}"
                );
            }
        }
    }
}

/// #3289: a script a variable, a list or a passthrough procedure carries is
/// not text of the document where it runs. No pass may edit through it, and a
/// store it reads stays.
#[test]
fn no_rewrite_reaches_the_text_of_a_carried_script() {
    let programs = [
        "proc h {b} {uplevel 1 $b}\nproc p {} {set x 3; h {puts $x}}\np",
        "proc p {} {set x 3; set c {puts $x}; eval $c}\np",
        "proc p {} {set x 3; set c {puts $x}; uplevel 0 $c}\np",
        "proc p {} {eval [list set x 3]; puts $x; eval [list puts $x]}\np",
        "proc p {} {eval [list set v 9]; return 1}\nputs [p]",
        "proc p {} {uplevel 0 [list set v 9]; return 1}\nputs [p]",
        "proc p {} {set s {set v 9; set v 8}; eval $s; return ok}\nputs [p]",
        "proc p {} {set c {if {1} {puts a} else {puts b}; set u 1; set u 2; puts $u}; eval $c}\np",
        "proc h {} {uplevel 1 {puts $x}}\nproc p {} {set x 3; h}\nproc q {} {set x 4; h}\np; q",
        "proc h {} {uplevel 1 {puts $x}}\nproc p {} {set x 3; puts $x; h}\np",
        "proc h {} {uplevel 1 {if {$x > 3} {puts hi} else {puts lo}}}\n\
         proc p {} {set x 3; h}\nproc q {} {set x 4; h}\np; q",
        "proc h {b} {uplevel 1 $b}\nproc p {c} {set x 3; if {$c} {h {puts $x}}; h {set x 4}; puts $x}\np 1; p 0",
        "set b {set x 3; puts $x; return [expr {$x + 1}]}\nproc p {} $b\nputs [p]",
        "set c {proc q {} {set x 3; puts $x}}\neval $c\nq",
        "proc make {name v} {\nproc $name {x} [subst -nocommands {set z 3; puts \\$z; return $v}]\n}\n\
         make foo 7\nputs [foo 1]",
        "proc f {n a} {if {$n == 0} {return $a}; set c {set z [f 0 1]}; eval $c; \
         return [f [expr {$n - 1}] [expr {$a + $z}]]}\nputs [f 3 0]",
    ];
    for program in programs {
        rewrites_that_behave_alike(program, &["--profile", "full"]);
    }
    // The store before the carried script is still forwarded past it.
    let source = "proc p {} {set x 3; set c {puts $x}; eval $c; puts $x}\np";
    for (series, optimised) in rewrites_that_behave_alike(source, &["--profile", "full"]) {
        assert!(
            optimised.contains("eval $c; puts 3}") && optimised.contains("set x 3"),
            "tclsh{series}:\n{optimised}"
        );
    }
}

#[test]
fn dead_store_elimination_keeps_procedure_and_body_identities_distinct() {
    let source = r"proc ::apply#0 {x} {
    set unused [::consumer $x]
    return ok
}
proc ::consumer {x} {return $x}
if {[llength [info commands apply]]} {apply {{} {list static}}}
puts [::apply#0 [lindex $argv 0]]
";
    let renamed = source.replace("::apply#0", "::wrapper");
    for release in ["8.6", "9.0"] {
        let control = opt_under(&renamed, release);
        assert!(!statements_of(&control).contains("set unused"), "{control}");
        let collision = opt_under(source, release);
        assert!(
            !statements_of(&collision).contains("set unused"),
            "the live procedure's definition reach must survive the synthetic body label: {collision}"
        );
    }
}

/// #3382: two elements of one array are two variables. A comparison of one
/// variable with itself still folds.
#[test]
fn two_elements_of_an_array_are_not_one_operand() {
    let programs = [
        (
            "proc f {} {array set d {a 1 b 2}; return [expr {$d(a) < $d(b)}]}\nputs [f]\n",
            "",
        ),
        (
            "proc f {} {array set d {a 1 b 2}; return [expr {$d(a) == $d(b)}]}\nputs [f]\n",
            "",
        ),
        (
            "proc f {x} {array set d {a 1 b 2}; set y [expr {$d(a) & $d(b)}]; set z [expr {$d(a) | $d(b)}]; puts $y$z; while {$d(a) < $d(b)} {incr d(a)}; puts $d(a)}\nf 1\n",
            "",
        ),
        (
            "proc f {n} {set d(b) 9; set d(a) [expr {$n % 7}]; if {$d(a) < $d(b)} {return less}; return more}\nputs [f 3]\n",
            "if {$d(a) < $d(b)}",
        ),
        (
            "proc g {n} {upvar 1 $n d; if {$d(x) < $d(y)} {return less}; return more}\nset q(x) 1; set q(y) 2; puts [g q]\n",
            "if {$d(x) < $d(y)}",
        ),
        (
            "proc f {i} {set d(1) 5; set d(2) 6; puts [expr {$d([incr i]) - $d([incr i])}]; puts [expr {$d($i) - $d($i)}]}\nf 0\n",
            "{$d([incr i]) - $d([incr i])}",
        ),
        (
            "proc f {n} {set d(b) 9; set d(a) [expr {$n % 7}]; return [expr {!($d(a) < $d(b))}][expr {$d(a) <= $d(b)}][expr {$d(a) - $d(b)}][expr {$d(a) / $d(b)}][expr {$d(a) % $d(b)}][expr {$d(a) ^ $d(b)}][expr {$d(a) & $d(b)}][expr {$d(a) | $d(b)}][expr {$d(a) == $d(b) ? 1 : 2}]}\nputs [f 3]\n",
            "",
        ),
        (
            "proc f {n} {set a 1; set d(b) 2; set d(c) 3; set r [expr {$d(b) * $d(b)}]; return $r[expr {$d(b) != $d(c)}][expr {$d(c) >= $d(c)}]}\nputs [f 3]\n",
            "",
        ),
        (
            "proc f {x} {return [expr {$x < $x}]}\nputs [f 3]\n",
            "return 0",
        ),
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for (source, written) in programs {
            let optimised = rewrite_behaves_alike(source, series, &tclsh);
            assert!(
                optimised.contains(written),
                "tcl{series}: expected {written}\n{source}\n---\n{optimised}"
            );
        }
    }
}

/// #3447: `array for` reads the array it names, in a compiled body, in an arm
/// kept whole and under a guard.
#[test]
fn a_store_only_array_for_reads_stays() {
    let programs = [
        "proc p {} {set a(x) 50; set r {}; array for {k q} a {lappend r $k $q}; puts $r}\np",
        "proc p {} {array set a {x 1}; array for {k q} {a} {puts $k$q}}\np",
        "proc p {c} {set a(x) 5; switch -glob $c {a* {array for {k v} a {puts $k$v}} default {puts none}}}\np abc; p b",
        "proc p {c} {set a(x) 5; if {$c} {array for {k v} a {puts $k$v}} else {puts none}}\np 1; p 0",
        "proc p {} {set a(x) 5; set n a; array for {k v} $n {puts $k$v}}\np",
        "proc p {} {set a 5; puts [catch {array for {k v} a {puts $k}} m]; puts $m}\np",
    ];
    for (series, tclsh) in tclshs_from("9.0") {
        for source in programs {
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
}

/// #3472: a `try` handler that shares its body by `-` may leave its names, and
/// those of the handler that holds the body, as they were.
#[test]
fn a_store_a_shared_handler_may_keep_stays() {
    let programs = [
        "set n 41\ntry {error a} on error {n q} - on ok {} {puts ft}\nputs $n",
        "proc p {} {set n 41; try {error a} on error {m q} - on ok {n} {puts $n}}\np",
        "proc p {} {set n 41; set m 7; try {error a} on error {m o} - on ok {n} {puts $m}; puts $n; unset n}\np",
        "proc p {} {set n 41; try {set z 1} trap {A B} {n} - on error {k} - on ok {v} {puts done}; puts $n}\np",
    ];
    // Both handlers bind `n`, so nothing reads the store.
    let bound = "proc p {} {set n 41; try {error a} on error {n} - on return {n} {puts $n}}\np";
    for (series, tclsh) in tclshs_from("8.6") {
        for source in programs {
            rewrite_behaves_alike(source, series, &tclsh);
        }
        let optimised = rewrite_behaves_alike(bound, series, &tclsh);
        assert!(!optimised.contains("41"), "tcl{series}: {optimised}");
    }
}

/// #3403: `array set` fails on a scalar, so it reads the store that made one.
#[test]
fn a_scalar_store_ahead_of_array_set_stays() {
    let programs = [
        "proc p {} {set k 1; puts [catch {array set k {}} m]; puts $m}\np",
        "proc p {} {set k 1; array set k {a 1}; puts done}\nputs [catch p m]; puts $m",
        "proc p {} {set k(b) 1; array set k {a 1}; puts [lsort [array names k]]}\np",
    ];
    for (series, tclsh) in tclshs_from("8.4") {
        for source in programs {
            rewrite_behaves_alike(source, series, &tclsh);
        }
    }
}
