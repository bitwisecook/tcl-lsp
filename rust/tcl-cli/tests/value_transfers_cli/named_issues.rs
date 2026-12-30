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
//! W210 programs from the issue tracker, each case against `tclsh`. A test's
//! name ends in its issue's number, and `§` marks each read that is reported.

use super::read_shapes::check_against_tclsh;

pub(super) fn check(first: &str, programs: &[&str]) {
    let cases: Vec<_> = programs.iter().map(|text| unmarked(text)).collect();
    check_against_tclsh(first, &cases);
}

pub(super) fn unmarked(text: &str) -> (String, Vec<(u64, u64)>) {
    let (mut program, mut reads) = (String::new(), Vec::new());
    for (index, part) in text.split('§').enumerate() {
        if index > 0 {
            let line = program.matches('\n').count() + 1;
            let column = program.len() - program.rfind('\n').map_or(0, |at| at + 1) + 1;
            reads.push((u64::try_from(line).unwrap(), u64::try_from(column).unwrap()));
        }
        program.push_str(part);
    }
    (program, reads)
}

#[test]
fn w210_an_element_guard_in_a_test_body_3290() {
    check(
        "8.4",
        &[
            "package require tcltest\n::tcltest::test t d -body {array set a {k 1}; unset a; if {[info exists a(k)]} {puts $a(k)}}",
            "package require tcltest\n::tcltest::test t d -body {if {$argc} {set a(k) 1}; if {[info exists a(k)]} {puts $a(k)}}",
            "package require tcltest\n::tcltest::test t d -body {if {$argc} {set a(k) 1}; if {[info exists a(k)] && $a(k)} {puts $a(k)}}",
            "package require tcltest\n::tcltest::test t d -body {array set a {k 1}; unset a; puts §$a(k)}",
        ],
    );
}

#[test]
fn w210_a_helper_after_loops_that_return_3279() {
    check(
        "8.6",
        &[
            "proc h n {upvar 1 $n v; set v 1}\ncatch {while {1} {foreach i {1} {return}}; h a}\nputs §$a",
            "proc h n {upvar 1 $n v; set v 1}\ncatch {try {while {1} {return}} on error {} {}; h a}\nputs §$a",
            "proc h n {upvar 1 $n v; set v 1}\ncatch {while {1} {return}; h a}\nputs §$a",
            "proc h n {upvar 1 $n v; set v 1}\ncatch {foreach j {1} {break}; h a}\nputs $a",
        ],
    );
}

#[test]
fn w210_a_try_handler_for_success_sets_it_3275() {
    check(
        "8.6",
        &[
            "try {puts x} on ok {} {set a 1}\nputs $a",
            "proc p {} {try {puts x} on ok {} {set a 1}; puts $a}\np",
            "proc h n {upvar 1 $n v; set v 1}\ntry {puts x} on ok {} {h a}\nputs $a",
            "try {puts x} on error {} {set a 1}\nputs §$a",
        ],
    );
}

#[test]
fn w210_a_helper_sets_only_the_names_it_was_given_3270() {
    check(
        "8.4",
        &[
            "proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}\nproc q {} {h {a b}; puts §$c}\nq",
            "proc h {l} {foreach n $l {upvar 1 $n v; set v $l}}\nproc q {} {h {a b}; puts §$c}\nq",
            "proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}\nproc q {} {h {a b}; puts $a}\nq",
        ],
    );
}

#[test]
fn w210_a_looped_test_body_reads_its_earlier_pass_3266() {
    check(
        "8.4",
        &[
            "package require tcltest\nforeach i {1 2} {\n    ::tcltest::test t$i d -body {\n        if {$i == 2} {puts $x}\n        set x 1\n    }\n}",
            "package require tcltest\nforeach i {1 2} {\n    ::tcltest::test t$i d -body {puts §$x; set x 1}\n}",
        ],
    );
}

#[test]
fn w210_a_test_body_writes_through_a_local_link_3265() {
    check(
        "8.4",
        &[
            "package require tcltest\n::tcltest::test t d -body {upvar 0 x z; set z 1; puts $x}",
            "package require tcltest\n::tcltest::test t d -body {upvar #0 x z; set z 1; puts $x}",
            "upvar 0 x z; set z 1; puts $x",
            "package require tcltest\n::tcltest::test t d -body {upvar 0 x z; set z 1}\n::tcltest::test t d -body {puts $x}",
            "package require tcltest\nupvar 0 x z; set z 1\n::tcltest::test t d -body {puts $x}",
            "package require tcltest\n::tcltest::test t d -body {upvar 0 x z; puts §$x}",
        ],
    );
}

#[test]
fn w210_an_escaped_name_is_the_name_it_spells_3254() {
    check("8.4", &["set \\x79 1\nputs $y", "set \\x78 1\nputs §$y"]);
}

#[test]
fn w210_a_qualified_global_is_the_variable_a_test_body_reads_3249() {
    check(
        "8.4",
        &[
            "package require tcltest\nset ::x 1\n::tcltest::test t d -body {puts $x}",
            "package require tcltest\n::tcltest::test t d -body {set ::x 1}\n::tcltest::test t d -body {puts $x}",
            "package require tcltest\n::tcltest::test t d -setup {if {1} {set ::x 1}} -body {puts x}\n::tcltest::test t d -body {puts $x}",
            "package require tcltest\n::tcltest::test t d -body {set ::x 1; puts $x}",
            "package require tcltest\nset ::x(a) 1\n::tcltest::test t d -body {puts $x(a)}",
            "package require tcltest\n::tcltest::test t d -body {set ::x 1}\nputs $x",
            "package require tcltest\nset ::y 1\n::tcltest::test t d -body {puts §$x}",
            "package require tcltest\n::tcltest::test t d -body {set ::x 1; unset ::x}\n::tcltest::test t d -body {puts §$x}",
        ],
    );
}

#[test]
fn w210_a_helper_path_that_raises_leaves_nothing_unset_3228() {
    check(
        "8.4",
        &[
            "proc bind {c v x} {\n    upvar $v out\n    if {$c} {set out $x} else {error bad}\n}\nproc use {} {\n    bind 1 got 5\n    return $got\n}\nputs [use]",
            "proc parse {range first last} {\n    upvar $first start $last end\n    set l [split $range :]\n    switch -- [llength $l] {\n        1 {set start $range; set end $range}\n        2 {foreach {start end} $l break}\n        default {error bad}\n    }\n}\nproc fetch {range} {\n    parse $range start end\n    return \"$start:$end\"\n}\nputs [fetch 1:2]",
            "proc bind {c v x} {upvar $v out; if {$c} {set out $x}}\nproc use {} {bind 0 got 5; return §$got}\nputs [use]",
        ],
    );
}

#[test]
fn w210_an_alias_or_trace_elsewhere_changes_no_capture_3153() {
    check(
        "8.5",
        &[
            "proc p {s} {\n    while {[regexp {(a)} $s m g]} {\n        puts $g\n        break\n    }\n}\nset i [interp create]\ninterp alias $i add {} ::p\np aaa",
            "proc p {s} {\n    while {[regexp {(a)} $s m g]} {\n        puts $g\n        break\n    }\n}\nset calls 0; trace add variable calls write {apply {args {}}}\np aaa",
        ],
    );
}

#[test]
fn w210_a_read_beside_a_computed_element_write_3152() {
    check(
        "8.5",
        &[
            "proc p {} {\n    for {set it 0} {$it < 2} {incr it} {\n        puts [incr a(§$k)]\n        set k 1\n    }\n}\np",
            "proc p {} {\n    set key a\n    puts [list [incr cnt($key)] §$x]\n}\np",
            "proc p {} {\n    set key a\n    puts [list [append cnt($key) 1] §$x]\n}\np",
            "proc p {} {\n    set key a\n    puts [list [incr cnt($key)] $key]\n}\np",
        ],
    );
}

#[test]
fn w210_a_setter_called_from_a_nested_script_3148() {
    check(
        "8.5",
        &[
            "proc Make {} {uplevel 1 {set x 1}}\ncatch {Make}\nputs $x",
            "proc Make {} {uplevel 1 {set x 1}}\nif {1} {Make}\nputs $x",
            "proc Make {} {uplevel 1 {set x 1}}\nforeach i {1 2} {Make}\nputs $x",
            "proc Make {} {uplevel 1 {set x 1}}\nswitch a {a {Make}}\nputs $x",
            "package require tcltest\nproc Make {} {eval \"set ::x 1\"}\nif {1} {Make}\nputs $x",
            "proc Make {} {apply {{} {set ::x 1}}}\nMake\nputs $x",
            "proc Make {} {uplevel 1 {set x 1}}\ncatch {Make}\nputs §$y",
        ],
    );
}

#[test]
fn w210_a_later_test_in_the_same_procedure_3146() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\nproc run {} {\n    test t1 {d} -body {set x 1}\n    test t2 {d} -body {puts $x}\n}\nrun",
            "package require tcltest\nnamespace import ::tcltest::*\nproc run {} {\n    test t1 {d} -body {set y 1}\n    test t2 {d} -body {puts §$x}\n}\nrun",
        ],
    );
}

#[test]
fn w210_the_words_of_a_second_test_3145() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\nset i 1\ntest t1 {d} -body {}\ntest u$i {d} -body {}",
            "package require tcltest\nnamespace import ::tcltest::*\nforeach i {1 2} {\n    test a-$i {d} -body {}\n    test b-$i \"d $i\" -body {}\n}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {}\ntest u§$i {d} -body {}",
        ],
    );
}

#[test]
fn w210_a_test_that_a_computed_constraint_skips_3144() {
    check(
        "8.4",
        &[
            "package require tcltest\n::tcltest::testConstraint hasx [info exists x]\n::tcltest::test t d -constraints hasx -body {puts $x}",
            "package require tcltest\n::tcltest::testConstraint hasx 1\n::tcltest::test t d -constraints hasx -body {puts §$x}",
        ],
    );
}

#[test]
fn w210_a_setter_that_writes_its_own_frame_3142() {
    check(
        "8.4",
        &[
            "proc Make {} {set c set; $c x 1}\nMake\nputs §$x",
            "proc Run {args} {eval $args}\nRun set x 1\nputs §$x",
            "proc Run {args} {uplevel 1 $args}\nRun set x 1\nputs $x",
        ],
    );
}

#[test]
fn w210_a_read_before_a_later_word_writes_3126() {
    check(
        "8.6",
        &[
            "proc p {} {expr {§$x + [set x 1]}}\np",
            "proc p {} {expr {[set x 1] + $x}}\np",
            "puts [list §$x [gets stdin x]]",
            "puts [list §$x [regexp a a x]]",
            "puts [list §$x [lassign {1} x]]",
            "puts [list §$x [catch {} x]]",
            "puts [list §$x(a) [array set x {a 1}]]",
            "while {§$x && [set x 1]} {}",
            "if {§$x && [set x 1]} {}",
            "foreach v [list §$x [set x 1]] {}",
        ],
    );
}

#[test]
fn w210_a_channel_handler_computed_from_info_coroutine_3123() {
    check(
        "8.6",
        &[
            "proc p {} {\n    set s [open [info script]]\n    chan event $s readable [info coroutine]\n    while {[chan configure $s -blocking] eq {no}} {update}\n    puts [chan configure $s -blocking]\n}\np",
        ],
    );
}

#[test]
fn w210_a_binder_beside_a_nested_writer_3122() {
    check(
        "8.5",
        &[
            "proc p {l} {foreach a $l {puts [list $a [incr n]]}}\np {x y}",
            "proc p {b} {binary scan $b H2 hex; puts [list $hex [incr n]]}\np abc",
            "proc p {b} {scan $b %d v; puts [list $v [incr n]]}\np 12",
            "proc p {b} {if {[regexp -indices b $b at]} {set at [lindex $at 0]; puts $at}}\np abc",
            "set all {a b}\nforeach i $all {puts \"x.[incr j] $i\"}",
            "proc p {l} {foreach a $l {puts [list §$b [incr n]]}}\np {x y}",
        ],
    );
}

#[test]
fn w210_an_earlier_test_in_another_block_3118() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\nif {1} {test first {} -body {set x 1} -result 1}\ntest later {} -body {puts $x}",
            "package require tcltest\nnamespace import ::tcltest::*\nif {0} {test first {} -body {set x 1} -result 1}\ntest later {} -body {puts §$x}",
            "package require tcltest\nnamespace import ::tcltest::*\nif {1} {test first {} -body {set x 1} -result 1}\nunset x\ntest later {} -body {puts §$x}",
        ],
    );
}

#[test]
fn w210_captures_in_a_test_script_3104() {
    check(
        "8.5",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {regexp {a} a m; puts $m}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -setup {regexp {a} a m} -body {puts $m}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {scan 12 %d m} -cleanup {puts $m}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {binary scan abc H2 m; puts $m}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {dict for {k v} {a 1} {}; puts $k$v}",
            "package require tcltest\n::tcltest::test t1 {d} -body {regexp {a} a m; puts $m}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {regexp {a} a m; puts §$n}",
        ],
    );
}

#[test]
fn w210_what_an_earlier_test_set_3103() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {set x 1} -result 1\ntest t2 {d} -body {puts $x}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -setup {set x 1} -body {}\ntest t2 {d} -body {puts $x}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {set x 1; error e} -returnCodes error -result e\ntest t2 {d} -body {puts $x}",
            "package require tcltest\n::tcltest::test t1 {d} -body {set x(a) 1} -result 1\n::tcltest::test t2 {d} -body {puts $x(a)}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {set x 1} -result 1\ntest t2 {d} -body {puts §$y}",
        ],
    );
}

#[test]
fn w210_words_tcltest_receives_already_substituted_3102() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\nset n 5\ntest t$n {d} -body {}",
            "package require tcltest\nnamespace import ::tcltest::*\nforeach i {1 2} {\n    test t$i {d} -body {}\n}",
            "package require tcltest\nnamespace import ::tcltest::*\nset n 5\ntest t \"d $n\" -body {set a 5} -result $n",
            "package require tcltest\nnamespace import ::tcltest::*\nproc p {} {set n 5; test t$n {d} -body \"set a $n\" -result 5}\np",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t§$n {d} -body {}",
        ],
    );
}

#[test]
fn w210_a_computed_command_in_a_procedure_3099() {
    check(
        "8.4",
        &[
            "proc run {} {set cmd set; $cmd x 1; puts $x}\nrun",
            "proc run {} {set cmd list; $cmd x 1; puts §$x}\nrun",
        ],
    );
}

#[test]
fn w210_a_procedure_whose_command_is_computed_3098() {
    check(
        "8.5",
        &[
            "package require tcltest\nset ::c uplevel\nproc Make {args} {$::c #0 {set x 1}}\nMake new\nputs $x",
            "package require tcltest\nrename proc ::saved\ninterp alias {} [string trim { proc }] {} ::saved\nproc Make {args} {uplevel 1 {set x 1}}\nproc run {} {Make new; puts $x}\nrun",
        ],
    );
}

#[test]
fn w210_a_nested_existence_query_reads_nothing_3083() {
    check(
        "8.4",
        &[
            "proc p {} {puts [list [info exists x]]}\np",
            "proc p {} {set r [list [info exists x]]; puts [list $r [info exists x]]}\np",
            "proc p {} {puts [list [set §x]]}\np",
        ],
    );
}

#[test]
fn w210_top_level_code_after_a_test_body_3469() {
    check(
        "8.4",
        &[
            "package require tcltest\ntcltest::test a {} -body { set x 1 } -result 1\nputs $x",
            "package require tcltest\ntcltest::test a {} -body { set ::x 1 } -result 1\nputs $x",
            "package require tcltest\ntcltest::testConstraint never 0\ntcltest::test a {} -constraints never -body { set x 1 } -result 1\nputs §$x",
        ],
    );
}

#[test]
fn w210_an_imported_constraint_inside_a_block_3468() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\nif {1} { testConstraint hasX [info exists x] }\ntest a {} -constraints hasX -body { set x } -result 1",
            "package require tcltest\nnamespace import ::tcltest::*\nforeach c {hasX} { testConstraint $c [info exists x] }\ntest a {} -constraints hasX -body { set x } -result 1",
            "package require tcltest\nnamespace import ::tcltest::*\nif {1} { testConstraint hasX 1 }\ntest a {} -constraints hasX -body { puts §$x } -result 1",
        ],
    );
}

#[test]
fn w210_a_caught_existence_query_reads_nothing_3467() {
    check(
        "8.4",
        &[
            "catch {info exists x} h\nputs $h",
            "catch {info exists x}",
            "catch {info exists x} h\nputs $h\nputs §$x",
        ],
    );
}

#[test]
fn w210_a_template_whose_commands_stay_text_3466() {
    check(
        "8.4",
        &[
            "proc p {} {\n    subst -nocommands {[set i 7]}\n    puts §$i\n}\np",
            "proc p {} {\n    subst -nocommands {{[set i 7]}}\n    puts §$i\n}\np",
            "proc p {} {\n    subst {[set i 7]}\n    puts $i\n}\np",
        ],
    );
}

#[test]
fn w210_a_nested_script_that_may_not_run_3404() {
    check(
        "8.4",
        &[
            "proc p {x} {puts §$b; puts [if 1 $x]}\np {set b 1}",
            "proc p {x} {puts §$b; puts [switch a [list a {set b 1}]]}\np 1",
            "proc p {c} {puts [if {$c} {set z 1}]; puts §$z}\np 0",
            "proc p {} {puts [if 0 {regexp a a z}]§$z}\np",
            "proc p {} {puts [if 1 {set z 1}]; puts $z}\np",
        ],
    );
}

#[test]
fn w210_an_exit_inside_a_caught_script_3280() {
    check(
        "8.6",
        &[
            "proc h n {upvar 1 $n v; set v 1}\ncatch {for {return} {1} {} {h a; break}}\nputs §$a",
            "proc h n {upvar 1 $n v; set v 1}\ncatch {try {h a; error x} on error {} {return} finally {unset a}}\nputs §$a",
            "proc h n {upvar 1 $n v; set v 1}\ncatch {try {error x} on error {} {return} finally {h a}}\nputs $a",
        ],
    );
}

#[test]
fn w210_a_setter_renamed_in_a_procedure_3125() {
    check(
        "8.4",
        &[
            "proc p {} {\n    rename set myset\n    puts [list [myset x 1] $x]\n}\np",
            "proc p {} {\n    interp alias {} mys {} set\n    puts [list [mys x 1] $x]\n}\np",
            "proc p {} {\n    interp alias {} mys {} set\n    puts [list §$x [mys x 1]]\n}\np",
        ],
    );
}

#[test]
fn w210_a_linked_name_written_in_the_same_command_3124() {
    check(
        "8.5",
        &[
            "upvar 0 target alias; puts [list [set alias 7] $target]",
            "proc q {} {set n 0; upvar 0 target alias; puts [list [set alias 7] $target]}\nq",
            "proc q {} {upvar 0 target alias; return [list [incr alias 7] $target]}\nputs [q]",
            "proc q {} {upvar 0 target alias; if {[set alias 7] == $target} {puts \"[append alias 1]$target\"}}\nq",
            "proc q {} {upvar 0 target middle; upvar 0 middle alias; puts [list [set alias 7] $target]}\nq",
            "proc q {} {upvar 0 target(k) alias; puts [list [set alias 7] $target(k)]}\nq",
            "proc q {} {upvar 0 target alias; puts [list §$target [set alias 7]]}\nq",
        ],
    );
}

#[test]
fn w210_a_test_command_that_is_not_tcltest_3106() {
    check(
        "8.4",
        &[
            "proc test {args} {puts hi}\ntest t1 {d} -body {puts $x}",
            "package require tcltest\nnamespace import ::tcltest::*\nproc test {args} {puts hi}\ntest t1 {d} -body {puts $x}",
            "package require tcltest\nnamespace eval n {proc test {args} {puts hi}; test t1 {d} -body {puts $x}}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t1 {d} -body {puts §$x}\nproc test {args} {puts hi}",
        ],
    );
}

#[test]
fn w210_both_spellings_of_test_read_in_order_2959() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\ntest t {} -body {puts §$x; set x 1}",
            "package require tcltest\n::tcltest::test t {} -body {puts §$x; set x 1}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t {} -body {catch {set x 1}; puts [list [set y $x] $y]}",
            "package require tcltest\n::tcltest::test t {} -body {catch {set x 1}; puts [list [set y $x] $y]}",
        ],
    );
}

#[test]
fn w210_a_qualified_test_is_checked_2915() {
    check(
        "8.4",
        &[
            "package require tcltest\n::tcltest::test qualified-1 {} -body {list §$absent} -result {}",
        ],
    );
}

#[test]
fn w210_a_procedure_defined_after_an_import_2914() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\nproc Make {args} {return obj}\nset q [Make new]\nputs §$absent",
            "package require tcltest\nnamespace import ::tcltest::*\nproc Make {args} {return obj}\nMake new\nputs §$absent",
            "package require tcltest\nnamespace import ::tcltest::test\nproc Make {args} {return obj}\nMake new\nputs §$absent",
            "namespace eval ::foo {proc bar {} {}}\nnamespace import ::foo::*\nproc Make {args} {return obj}\nMake new\nputs §$absent",
        ],
    );
}

#[test]
fn w210_every_imported_test_is_checked_2913() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\ntest one {} -body {set a 1} -result 1\ntest two {} -body {list §$absent} -result {}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest one {} -body {list §$x} -result 1\ntest two {} -body {list §$absent} -result {}",
        ],
    );
}

#[test]
fn w210_the_warning_is_on_the_read_2912() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\ntest t {} -body {\n    set a 1\n    list $a §$absent\n} -result {}",
            "package require tcltest\nnamespace import ::tcltest::*\ntest t {} -setup {list §$absent} -body {list a}",
        ],
    );
}

#[test]
fn w210_info_vars_narrows_2372() {
    check(
        "8.4",
        &[
            "proc p {c} {\n    if {$c} { set x 1 }\n    if {[info vars x] ne \"\"} { puts $x }\n}\np 1\np 0",
        ],
    );
}

#[test]
fn w210_a_key_removed_before_dict_with_2246() {
    check(
        "8.5",
        &[
            "set d {a 1}\ndict unset d a\ndict with d {puts §$a}",
            "set d {a 1 b 2}\ndict unset d a\ndict with d {puts $b}",
        ],
    );
}

#[test]
fn w210_a_procedure_that_evaluates_its_arguments_3142() {
    check(
        "8.4",
        &[
            "proc Run {args} {eval $args}\nproc p {} {Run set x 1; puts §$x}\np",
            "proc Run {a} {eval $a}\nproc p {} {Run {set x 1}; puts §$x}\np",
            "proc Run {args} {eval $args}\nproc p {} {Run upvar 1 y x; Run set x 1; set x 2; puts $x}\np",
            "proc Run {args} {eval $args}\nproc p {} {set x 1; Run set x 2; puts $x}\np",
            "proc Run {args} {eval $args}\nproc q {x} {Run set x 1; puts $x}\nq 1",
            "proc Run {args} {eval $args}\nproc p {} {Run uplevel 1 {set x 1}; puts $x}\np",
            "proc Run {args} {eval $args}\nRun set x 1\nif {[info exists x]} {puts $x}",
        ],
    );
}

#[test]
fn w210_a_procedure_that_runs_its_arguments_3142() {
    check(
        "8.5",
        &[
            "proc Run {args} {{*}$args}\nRun set x 1\nputs §$x",
            "proc Run {args} {{*}$args}\nproc p {} {Run upvar 1 x x; set x 1; puts $x}\np",
        ],
    );
}

#[test]
fn w210_a_procedure_in_place_of_an_import_3106() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\nproc test {args} {puts hi}\ntest t1 {d} -body {puts $x}\nputs §$y",
            "package require tcltest\nnamespace import ::tcltest::*\nproc test {args} {puts hi}\nproc p {} {test t1 {d} -body {puts $x}}\np",
        ],
    );
}

#[test]
fn w210_the_first_pass_of_a_literal_loop_3266() {
    check(
        "8.4",
        &[
            "foreach i {1 2} {if {$i == 2} {puts $x}; set x 1}",
            "proc p {} {foreach i {1 2} {if {$i == 2} {puts $x}; set x 1}}\np",
            "foreach {i j} {1 2 3 4} {if {$i == 3 && $j == 4} {puts $x}; set x 1}",
            "foreach i {1 2} {if {$i == 2} {puts §$x}}",
            "foreach i {1 2} {if {$i == 1} {puts §$x}; set x 1}",
        ],
    );
}

#[test]
fn w210_a_test_whose_constraint_is_never_true_3469() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\ntestConstraint c 0\ntest a {} -constraints c -body {set x 1}\nputs §$x",
            "package require tcltest\nnamespace import ::tcltest::*\ntestConstraint c 1\ntest a {} -constraints c -body {set x 1}\nputs $x",
            "package require tcltest\nnamespace import ::tcltest::*\ntestConstraint c 0\ntestConstraint c 1\ntest a {} -constraints c -body {set x 1}\nputs $x",
            "package require tcltest\nnamespace import ::tcltest::*\ntestConstraint c 0\nproc p {} {test a {} -constraints c -body {set x 1}; puts §$x}\np",
        ],
    );
}

#[test]
fn w210_a_quoted_body_reads_before_the_test_runs_3145() {
    check(
        "8.4",
        &[
            "package require tcltest\nnamespace import ::tcltest::*\ntest a {} -body \"puts §$x\"",
            "package require tcltest\nnamespace import ::tcltest::*\ntest a {} -body [list puts §$x]",
            "package require tcltest\nnamespace import ::tcltest::*\nset x 1\ntest a {} -body \"puts $x\"",
        ],
    );
}
