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
//! W211 to W240 programs from the issue tracker. A test's name ends in its
//! issue's number, and `§` marks each place that is reported.

use super::named_issues::unmarked;
use super::{RELEASES, diagnostics_at, run_tclsh, tclshs_from};

fn check(code: &str, dialects: &[&str], programs: &[&str]) {
    let mut wrong = Vec::new();
    for program in programs {
        let (source, expected) = unmarked(program);
        for dialect in dialects {
            let found: Vec<_> = diagnostics_at(&source, dialect, &[code])
                .into_iter()
                .filter(|(_, _, found)| found == code)
                .map(|(line, column, _)| (line, column))
                .collect();
            if found != expected {
                wrong.push(format!(
                    "{dialect}: found {found:?}, expected {expected:?}: {source}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const TCL: [&str; 5] = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"];
const IRULES: [&str; 1] = ["f5-irules"];

/// Programs that `tclsh` fails exactly where W231 is reported.
fn check_lset(releases: &[&str], programs: &[&str]) {
    let dialects: Vec<_> = releases
        .iter()
        .map(|release| format!("tcl{release}"))
        .collect();
    check(
        "W231",
        &dialects.iter().map(String::as_str).collect::<Vec<_>>(),
        programs,
    );
    for (series, tclsh) in tclshs_from("8.4") {
        for program in programs.iter().filter(|_| releases.contains(&series)) {
            let (source, expected) = unmarked(program);
            let (completed, output) = run_tclsh(&tclsh, &source).expect("tclsh runs");
            assert_eq!(
                completed,
                expected.is_empty(),
                "{series}: {source}\n{output}"
            );
        }
    }
}

#[test]
fn w231_a_nested_lset_path_2675() {
    check_lset(
        &RELEASES,
        &[
            "set xs {{a} b c}\nlset xs 0 §2 X",
            "set xs {{a} b c}\nlset xs 0 §end-2 X",
            "set xs {{a} b c}\nlset xs §{0 2} X",
            "set xs {{a} b c}\nlset xs 0 §-1 X",
            "set xs {{a} b c}\nlset xs §4 0 X",
            "set xs {{a} b c}\nlset xs 0 0 X",
            "set xs {{a} b c}\nlset xs {0 0} X",
            "set xs {{a} b c}\nlset xs {} X",
        ],
    );
    check_lset(
        &["8.4", "8.5"],
        &[
            "set xs {{a} b c}\nlset xs 0 §1 X",
            "set xs {{a} b c}\nlset xs §3 0 X",
        ],
    );
    check_lset(
        &["8.6", "9.0", "9.1"],
        &[
            "set xs {{a} b c}\nlset xs 0 1 X",
            "set xs {{a} b c}\nlset xs 3 0 X",
            "set xs {{a} b c}\nlset xs 3 §1 X",
        ],
    );
}

#[test]
fn w231_a_write_between_the_list_and_the_lset_2640() {
    check_lset(
        &RELEASES,
        &[
            "set xs {}\nif {1} {set xs {a b c}}\nlset xs 2 X",
            "set xs {}\nputs [set xs {a b c}]\nlset xs 2 X",
            "set xs {}\nforeach i {a b c} {lappend xs $i}\nlset xs 2 X",
            "proc fill {n} {upvar 1 $n v; set v {a b c}}\nset xs {}\nfill xs\nlset xs 2 X",
            "set xs {}\nproc p {} {set xs {a b c}}\np\nlset xs §2 X",
            "set xs {a}\nlset xs §5 X",
        ],
    );
}

#[test]
fn w230_a_list_read_after_an_earlier_word_writes_3171() {
    check(
        "W230",
        &TCL,
        &[
            "set l {a b c}\nset i 5\n§list [set i 5] [lindex $l $i]",
            "set l {a b c}\nset i 0\n§list [set i 5] [lindex $l $i]",
            "set l {a b c}\nset i 5\n§list [lappend l d e] [lindex $l $i]",
            "set l {a b c}\nset i 5\n§list [incr i 4] [lindex $l $i]",
            "set l {a b c}\nset i 5\n§list [append i 0] [lindex $l $i]",
            "set l {a b c}\nset i 5\n§list [scan 5 %d i] [lindex $l $i]",
            "set l {a b c}\nset i 5\n§list [set l {}] [lindex $l $i]",
            "set l {a b c}\nset i 5\n§subst {[lindex $l $i]}",
            "set l {a b c}\nset i 5\nlist [set i 0] [lindex $l $i]",
            "set l {a b c}\nset i 5\nsubst {[set i 0] [lindex $l $i]}",
            "set l {a b c}\nset i 5\nsubst -nocommands {[lindex $l $i]}",
        ],
    );
}

#[test]
fn w230_an_earlier_word_writes_through_a_computed_name_3171() {
    check(
        "W230",
        &TCL,
        &[
            "§list [set name i] [set i 0] [set $name 5] [lindex {a b c} $i]",
            "list [set name i] [set i 5] [set $name 0] [lindex {a b c} $i]",
            "list [set i 5] [set $argv0 0] [lindex {a b c} $i]",
            "list [set i 5] [set ::i 0] [lindex {a b c} $i]",
            "upvar 0 i j\nlist [set i 5] [set j 0] [lindex {a b c} $i]",
            "proc p {} {\n    upvar 0 i j\n    list [set i 5] [set j 0] [lindex {a b c} $i]\n}\np",
        ],
    );
}

#[test]
fn w230_a_replaced_command_among_the_words_3171() {
    check(
        "W230",
        &TCL,
        &[
            "§list [set i 5] [::lindex {a b c} $i]",
            "proc lindex {args} {return custom}\nlist [set i 5] [lindex {a b c} $i]",
            "proc lindex {args} {return custom}\nset l {a b c}\nset i 5\nsubst {[lindex $l $i]}",
            "rename set old\nproc set {args} {old ::i 0}\nlist [set i 5] [lindex {a b c} $i]",
            "list [rename lindex old] [proc lindex {args} {}] [set i 5] [lindex {a b c} $i]",
            "set l {a b c}\nset i 5\nsubst {[interp alias {} lindex {} list][lindex $l $i]}",
        ],
    );
}

#[test]
fn w230_a_braced_argument_of_return_3172() {
    check(
        "W230",
        &TCL,
        &[
            "proc q {} {\n    set l {a b c}\n    set i 5\n    return {[lindex $l $i]}\n}\nputs [q]",
            "set l {a b c}\nset i 5\nreturn {[lindex $l $i]}",
            "set l {a b c}\nset i 5\nreturn -code ok {[lindex $l $i]}",
        ],
    );
    check(
        "W230",
        &TCL[2..],
        &["proc q {} {\n    set l {a b c}\n    set i 5\n    tailcall puts {[lindex $l $i]}\n}"],
    );
}

#[test]
fn w230_an_index_an_earlier_word_writes_indirectly_3173() {
    let count = "set l {a b c}\nfor {set i 0} {$i < 5} {incr i} {}\n";
    let words = [
        "eval {set i 0}",
        "if {1} {set i 0}",
        "uplevel 0 {set i 0}",
        "subst {[set i 0]}",
    ];
    let programs = words.map(|word| format!("{count}puts [list [{word}] [lindex $l $i]]"));
    check("W230", &TCL, &programs.each_ref().map(String::as_str));
    check(
        "W230",
        &TCL,
        &[
            "set l {a b c}\nset i 5\nupvar 0 i j\nlist [set j 0] [lindex $l $i]",
            "set l {a b c}\nset i 5\nlist [foreach i {0} {}] [lindex $l $i]",
        ],
    );
}

#[test]
fn w240_a_loop_whose_body_moves_the_counter_past_its_bound_2384() {
    check(
        "W240",
        &TCL,
        &[
            "for {set i 0} {$i < 3} {incr i} {set i 5}\nputs $i",
            "for {set i 0} {$i < 3} {incr i} {incr i 50}",
            "for {set i 0} {$i < 3} {incr i} {set j [incr i 5]}",
            "for {set i 0} {$i < 3} {incr i} {foreach i {100} {}}",
            "proc q {} { uplevel 1 {set i 100} }\nfor {set i 0} {$i < 3} {incr i} {q}",
            "for {set i 5} §{$i < 3} {incr i} {puts a}",
        ],
    );
}

#[test]
fn w220_a_namespace_variable_that_a_caller_reads_3221() {
    check(
        "W220",
        &TCL,
        &["namespace eval a {}\nproc p {} {set a::b 3; return}\np\nputs $a::b"],
    );
}

#[test]
fn w211_the_qualified_name_of_dict_with_2247() {
    let program = "set d {a 1}\n::tcl::dict::with d {puts $a}";
    for code in ["W002", "W211"] {
        check(code, &TCL[2..], &[program]);
    }
}

#[test]
fn w210_a_query_of_an_absent_array_2657() {
    let programs = ["size", "get", "names", "exists"]
        .map(|query| format!("proc p {{}} {{puts [array {query} a]}}\np"));
    check("W210", &TCL, &programs.each_ref().map(String::as_str));
}

#[test]
fn w210_a_guarded_read_in_an_irules_event_3413() {
    check(
        "W210",
        &IRULES,
        &[
            "when HTTP_REQUEST {\n    if {[info exists v]} {pool $v}\n}",
            "when HTTP_REQUEST {\n    if {![info exists v]} {return}\n    pool $v\n}",
            "when HTTP_REQUEST {\n    if {![info exists v]} {set v 1}\n    pool $v\n}",
            "when HTTP_REQUEST {\n    if {[info exists v] && $v > 1} {pool $v}\n}",
            "when HTTP_REQUEST {\n    if {[array exists a]} {pool $a(x)}\n}",
            "when HTTP_REQUEST {\n    pool §$v\n}",
        ],
    );
}

#[test]
fn handlers_of_one_event_run_by_priority_3413() {
    let handlers = "when CLIENT_ACCEPTED priority 100 {\n    pool §$v\n}\n\
                    when CLIENT_ACCEPTED priority 200 {\n    set v 1\n}\n\
                    when CLIENT_ACCEPTED priority 300 {\n    pool $v\n}";
    check("W210", &IRULES, &[handlers]);
    check("W211", &IRULES, &[&handlers.replace('§', "")]);
}

#[test]
fn w211_a_value_kept_for_the_next_request_3390() {
    check(
        "W211",
        &IRULES,
        &[
            "when HTTP_REQUEST {\n    if {[info exists v]} {pool $v}\n}\n\
             when HTTP_RESPONSE {\n    set v 1\n}",
            "when CLIENT_ACCEPTED {\n    if {[info exists v]} {pool $v}\n}\n\
             when HTTP_REQUEST {\n    set §v 1\n}",
        ],
    );
}

#[test]
fn w220_a_loop_body_that_overwrites_its_value() {
    let stores = "{set §tmp 1; set tmp 2; puts $tmp}";
    let loops = [
        "while {$d} ",
        "for {} {$d} {} ",
        "foreach v $d ",
        "dict for {k v} $d ",
    ]
    .map(|head| format!("proc p {{d}} {{{head}{stores}}}"));
    let programs = loops.each_ref().map(String::as_str);
    check("W220", &TCL, &programs[..3]);
    check("W220", &TCL[1..], &programs[3..]);
    let map = format!("proc p {{d}} {{dict map {{k v}} $d {stores}}}");
    check("W220", &TCL[2..], &[&map]);
    check(
        "W220",
        &TCL[1..],
        &[
            "proc p {d} {dict for {k v} $d {set tmp 1; puts $tmp}}",
            "proc p {d} {dict for {k v} $d {set tmp 1; if {$k} {set tmp 2}; puts $tmp}}",
        ],
    );
}

#[test]
fn w220_a_name_that_only_a_printed_word_spells() {
    check(
        "W220",
        &TCL,
        &[
            "proc p {} {set §a 1; set s {$a}; puts $s}",
            "proc p {} {set a 1; set s {$a}; eval $s}",
            "proc p {} {set a 1; set s {$a}; subst $s}",
            "proc h s {uplevel 1 $s}\nproc p {} {set a 1; set s {puts $a}; h $s}",
        ],
    );
}

#[test]
fn w211_a_store_in_a_procedure_with_a_loop() {
    check(
        "W211",
        &TCL,
        &[
            "proc p {d} {set §a 1; foreach v $d {puts $v}}",
            "proc p {d} {foreach v $d {set §a 1}}",
            "proc p {d} {set a 1; foreach v $d {puts $a}}",
        ],
    );
    check(
        "W211",
        &TCL[1..],
        &["proc p {d} {dict for {k v} $d {set §a 1}}"],
    );
}

#[test]
fn w103_a_literal_path_assigned_after_source() {
    check(
        "W103",
        &TCL,
        &[
            "set p a.tcl\nsource $p\nset f \"data.txt\"\nopen $f",
            "source a.tcl\nset f \"|ls\"\nopen §$f",
            "source a.tcl\nset f $argv\nopen §$f",
        ],
    );
}

/// `rust` gives the same answers. What a called procedure reads in this frame
/// is what its summary says.
#[test]
fn w211_a_store_ahead_of_a_procedure_call() {
    check(
        "W211",
        &TCL,
        &[
            "set §g 1\nproc e {} {puts a}\ne",
            "proc e {} {puts a}\nproc p {} {set §g 1; e}",
            "proc e {} {puts a}\nproc p {} {set §g 1; return [e]}",
            "proc e {n} {upvar 1 $n v; puts $v}\nproc p {} {set g 1; set §h 1; e g}",
            "proc e {} {upvar 1 g v; puts $v}\nproc p {} {set g 1; e}",
            "proc h {} {upvar 2 g v; puts $v}\nproc e {} {h}\nproc p {} {set g 1; e}",
            "proc e {s} {uplevel 1 $s}\nproc p {} {set g 1; e {puts $g}}",
            "proc e {s} {uplevel 1 $s}\nproc p {x} {set g 1; e $x}",
            "proc e {} {global g; puts $g}\nset g 1\ne",
        ],
    );
}

#[test]
fn w220_a_store_ahead_of_a_procedure_call() {
    check(
        "W220",
        &TCL,
        &[
            "proc e {} {puts a}\nproc p {} {set §g 1; set g 2; e; puts $g}",
            "proc e {n} {upvar 1 $n v; puts $v}\nproc p {} {set g 1; e g; set g 2; puts $g}",
        ],
    );
}

#[test]
fn w211_a_store_beside_a_computed_element_name() {
    check(
        "W211",
        &TCL,
        &[
            "proc p {i} {set §g 1; if {[info exists h($i)]} {puts a}}",
            "proc p {i} {set §g 1; while {[info exists h($i)]} {puts a}}",
            "proc p {i} {set h(a) 1; if {[info exists h($i)]} {puts a}}",
            "proc p {n i} {set g(a) 1; if {[info exists ${n}($i)]} {puts a}}",
        ],
    );
}

#[test]
fn w210_the_variables_of_a_loop_that_breaks_at_once() {
    check(
        "W210",
        &TCL,
        &[
            "proc p {z} {foreach {c d} $z break; if {$c != 0} {puts $d}}",
            "proc p {z} {foreach {c d} $z break; return [list $c $d]}",
            "proc p {z} {foreach {c d} $z break; return [expr {exp($c)}]}",
            "proc p {l} {switch -glob $l {a* {foreach {a b} $l break; puts [list $a $b]}}}",
            "proc p {l} {switch -glob $l {a* {if {$l > 1} {set b 1}; puts §$b}}}",
        ],
    );
}

#[test]
fn w210_a_namespace_variable_that_a_called_procedure_returns() {
    check(
        "W210",
        &TCL,
        &[
            "variable m 1\nproc a {t} {variable m; return $m}\nproc b {t} {return [a \"x $t\"]}",
            "proc a {t} {return §$m}\nproc b {t} {return [a \"x $t\"]}",
        ],
    );
}

#[test]
fn w210_an_unknown_command_after_a_switch_that_sets_or_returns() {
    let set = |last: &str, read: &str| {
        format!(
            "proc p {{t}} {{\n    switch -- $t {{a {{set s 1}} default {{{last}}}}}\n    ::cc::run\n    {read}\n}}"
        )
    };
    let programs = [
        set("return", "if {$s} {puts a}"),
        set("return -code error bad", "puts $s"),
        set("puts a", "puts §$s"),
    ];
    check("W210", &TCL, &programs.each_ref().map(String::as_str));
}

#[test]
fn w210_a_loop_variable_that_another_branch_or_loop_also_sets() {
    let either =
        |arms: &str| format!("proc p {{args}} {{switch -- [llength $args] {{{arms}}}; $q put a}}");
    let programs = [
        either("2 {foreach {q r} $args break} 3 {set q 1} default {return}"),
        either("2 {foreach {q r} $args break} 3 {set q 1} default {}").replace("; $q", "; §$q"),
        "proc p {l} {global g; foreach {a b} $g break; foreach m $l {lappend b $m}; puts $b}"
            .into(),
        "namespace eval ::t {namespace eval e {variable v}}\n\
         proc ::t::e::G {n} {list $n $n}\n\
         proc ::t::e::p {n} {foreach {a b} [G $n] break; return [list $b [list $a 1]]}"
            .into(),
    ];
    check("W210", &TCL, &programs.each_ref().map(String::as_str));
}
