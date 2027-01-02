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

//! The last check of a rename (`rename_check`) for procedures, namespaces and
//! variables: what tclsh prints must stay the same, or the rename is refused
//! with the place named.
//!
//! In every program `|` marks the cursor.

use tcl_compiler::analyser::Analyser;
use tcl_lsp_core::rename::rename_with_diagnosis;
use tcl_lsp_core::rename_check::{RenamedDocument, refusal};
use tcl_registry::CommandRegistry;

/// The program with its symbol at `|` renamed to `new_name`, or why not.
fn renamed(program: &str, new_name: &str) -> Result<String, String> {
    renamed_in("tcl9.0", program, new_name)
}

fn renamed_in(release: &str, program: &str, new_name: &str) -> Result<String, String> {
    let offset = program.find('|').expect("a cursor");
    let source = program.replacen('|', "", 1);
    let before = &source[..offset];
    let line = u32::try_from(before.matches('\n').count()).unwrap();
    let character = u32::try_from(before.len() - before.rfind('\n').map_or(0, |i| i + 1)).unwrap();
    let mut analyser = Analyser::new();
    let analysis = analyser.analyse(&source, release).clone();
    let registry = CommandRegistry::build_default();
    let dialect = tcl_registry::model::ingress::resolve_environment(release).analyser_profile();
    let mut edits = rename_with_diagnosis(
        &source,
        dialect,
        line,
        character,
        new_name,
        &analysis,
        Some(&registry),
    )
    .map_err(|refusal| refusal.reason)?;
    assert!(!edits.is_empty(), "no edit for {program}");
    let document = RenamedDocument {
        uri: "file:///main.tcl",
        source: &source,
        dialect,
        analysis: &analysis,
        edits: edits.iter().map(|edit| edit.range).collect(),
    };
    if let Some(refusal) = refusal(&[document], new_name) {
        return Err(refusal.reason);
    }
    edits
        .sort_by_key(|edit| std::cmp::Reverse((edit.range.start_line, edit.range.start_character)));
    let mut lines: Vec<String> = source.split('\n').map(str::to_owned).collect();
    for edit in edits {
        let from = edit.range.start_character as usize;
        let to = edit.range.end_character as usize;
        lines[edit.range.start_line as usize].replace_range(from..to, &edit.new_text);
    }
    Ok(lines.join("\n"))
}

#[track_caller]
fn refused(program: &str, new_name: &str, place: &str) {
    let reason = renamed(program, new_name).expect_err(program);
    assert!(reason.contains(place), "{program}\n{reason}");
}

#[track_caller]
fn becomes(program: &str, new_name: &str, expected: &str) {
    assert_eq!(renamed(program, new_name).as_deref(), Ok(expected));
}

fn all_refused(cases: &[(&str, &str, &str)]) {
    for (program, new_name, place) in cases {
        refused(program, new_name, place);
    }
}

#[test]
fn a_name_in_code_that_is_text_refuses() {
    all_refused(&[
        ("proc |work a {puts $a}\neval \"work 1\"\n", "w", "line 2"),
        (
            "proc f {} {\n set |val 3\n eval \"set val 4\"\n puts $val\n}\nf\n",
            "w",
            "line 3",
        ),
        (
            "proc |work a {puts $a}\nproc c {{f work}} {$f 1}\nc\n",
            "w",
            "line 2",
        ),
        (
            "proc f {} {\n set |val 3\n set n val\n puts [set $n]\n}\nf\n",
            "w",
            "line 3",
        ),
    ]);
}

#[test]
fn a_command_that_an_ensemble_finds_refuses() {
    let n = "namespace eval n {\n proc |work a {puts $a}\n namespace export work\n \
             namespace ensemble create\n}\n";
    refused(&format!("{n}set c {{n work}}\n{{*}}$c 1\n"), "w", "line 6");
}

#[test]
fn a_variable_that_a_procedure_reaches_by_name_refuses() {
    all_refused(&[(
        "proc inc n {upvar 1 $n x; incr x}\nproc f {} {\n set |val 1\n inc val\n puts $val\n}\nf\n",
        "w",
        "line 4",
    )]);
}

#[test]
fn a_key_that_dict_with_makes_a_variable_refuses() {
    refused(
        "proc f {} {\n set d {k 1}\n dict with d {puts $|k}\n}\nf\n",
        "w",
        "line 3",
    );
}

#[test]
fn a_dictionary_of_dict_with_is_renamed_every_time() {
    for _ in 0..20 {
        becomes(
            "proc f |d {\n dict with d {puts $k$m}\n}\nf {k 1 m 2}\n",
            "w",
            "proc f w {\n dict with w {puts $k$m}\n}\nf {k 1 m 2}\n",
        );
    }
}

#[test]
fn a_pattern_that_finds_only_the_old_name_refuses() {
    refused(
        "namespace eval box {variable |cnt 1}\nputs [info vars ::box::c*]\n",
        "w",
        "line 2",
    );
}

#[test]
fn a_new_name_that_is_taken_refuses() {
    all_refused(&[
        (
            "proc |work {} {}\nproc old {} {}\nrename old new\nwork\n",
            "new",
            "`new`",
        ),
        ("proc f {a |b} {puts $a$b}\nf 1 2\n", "a", "`a`"),
    ]);
}

#[test]
fn only_text_that_runs_is_changed() {
    for (program, expected) in [
        (
            "proc |work a {puts $a}\nset c {work 1}\neval $c\n",
            "proc w a {puts $a}\nset c {w 1}\neval $c\n",
        ),
        (
            "proc |work a {puts $a}\nputs {no work today}\nwork 1\n",
            "proc w a {puts $a}\nputs {no work today}\nw 1\n",
        ),
        (
            "proc |work a {puts $a}\nset d {work 1}\nputs [dict get $d work]\nwork 1\n",
            "proc w a {puts $a}\nset d {work 1}\nputs [dict get $d work]\nw 1\n",
        ),
        (
            "proc |work a {puts $a}\nforeach m {work x} {switch $m {work {work $m}}}\n",
            "proc w a {puts $a}\nforeach m {work x} {switch $m {work {w $m}}}\n",
        ),
        (
            "proc f {} {\n set |val 1\n puts $val\n}\nproc g {} {\n set val 2\n puts $val\n}\n",
            "proc f {} {\n set w 1\n puts $w\n}\nproc g {} {\n set val 2\n puts $val\n}\n",
        ),
    ] {
        becomes(program, "w", expected);
    }
}

#[test]
fn an_array_is_renamed_where_only_the_element_is_computed() {
    becomes(
        "proc f k {\n set |a(x) 1\n if {![info exists a($k)]} {set a($k) 2}\n \
         puts [set a($k)]\n unset a($k)\n}\nf y\n",
        "w",
        "proc f k {\n set w(x) 1\n if {![info exists w($k)]} {set w($k) 2}\n \
         puts [set w($k)]\n unset w($k)\n}\nf y\n",
    );
}

#[test]
fn a_name_that_is_compared_with_the_programs_names_refuses() {
    let named = "compares this text with names";
    all_refused(&[
        (
            "proc wo|rk {} {if {[lindex [info level 0] 0] eq \"work\"} {puts same}}\nwork\n",
            "job",
            named,
        ),
        (
            "proc wo|rk {} {}\nforeach p [info procs] {switch -- $p {work {puts found}}}\n",
            "job",
            named,
        ),
        (
            "namespace eval b|ox {}\nproc box::w {} {string match ::box* [namespace current]}\n",
            "crate",
            named,
        ),
        (
            "set v|al 1\nputs [expr {\"val\" in [info vars]}]\n",
            "sum",
            named,
        ),
    ]);
}

#[test]
fn a_default_value_that_the_procedure_runs_refuses() {
    refused(
        "proc wo|rk {a} {puts $a}\nproc run {{f work}} {{*}$f 1}\nrun\n",
        "job",
        "takes names or calls from values",
    );
}

#[test]
fn a_computed_element_that_a_link_names_refuses() {
    all_refused(&[
        (
            "proc f k {\n array set a|rr {x 1}\n upvar 0 arr($k) y\n incr y\n puts $arr(x)\n}\n",
            "sums",
            "can name the same variable",
        ),
        (
            "proc f k {\n array set a|rr {x 1}\n puts [trace info variable arr($k)]\n}\n",
            "sums",
            "can name the same variable",
        ),
    ]);
}

#[test]
fn a_word_that_cannot_reach_a_name_is_no_reason_to_refuse() {
    let runs = "proc run {c} {eval $c}\nrun {puts ok}\n";
    for (program, new_name, expected) in [
        // An access mode.
        (
            "proc f {n} {\n set |r 1\n close [open $n r]\n return $r\n}\n",
            "res",
            "proc f {n} {\n set res 1\n close [open $n r]\n return $res\n}\n",
        ),
        // A list that is only printed.
        (
            "proc wo|rk {p} {puts [list work $p]}\nwork 1\n",
            "job",
            "proc job {p} {puts [list work $p]}\njob 1\n",
        ),
        // The key of an option.
        (
            "proc f {opts} {\n set c|ode [dict get $opts -code]\n return $code\n}\n",
            "status",
            "proc f {opts} {\n set status [dict get $opts -code]\n return $status\n}\n",
        ),
        // A subcommand in a call that a list holds.
        (
            "proc imp|ort {n} {namespace eval $n [list ::namespace import ::a::*]}\nimport b\n",
            "take",
            "proc take {n} {namespace eval $n [list ::namespace import ::a::*]}\ntake b\n",
        ),
        // A key in a result that no name comes from.
        (
            "proc f {} {\n set to|tal 2\n return [list total $total]\n}\nputs [f]\n",
            "sum",
            "proc f {} {\n set sum 2\n return [list total $sum]\n}\nputs [f]\n",
        ),
    ] {
        becomes(
            &format!("{runs}{program}"),
            new_name,
            &format!("{runs}{expected}"),
        );
    }
}

#[test]
fn a_variable_that_two_procedures_share_carries_the_name() {
    let work = "proc wo|rk {} {puts ok}\n";
    for way in [
        "proc a {} {global h; set h work}\nproc b {} {global h; $h}\na\nb\n",
        "proc a {} {global h; set h work}\na\n$h\n",
        "set h work\nproc b {} {global h; $h}\nb\n",
        "proc a {} {set ::h work}\nproc b {} {global h; $h}\na\nb\n",
        "namespace eval n {variable h work\n proc b {} {variable h; $h}}\nn::b\n",
        "proc a {} {upvar 1 h x; set x work}\nproc b {} {a; $h}\nb\n",
        "proc a {} {uplevel 1 {set h work}}\nproc b {} {a; $h}\nb\n",
        "proc a {} {uplevel 1 [list set h work]}\nproc b {} {a; $h}\nb\n",
        "proc a {} {uplevel 1 set h work}\nproc b {} {a; $h}\nb\n",
        "proc a {} {uplevel 1 \"set h work\"}\nproc b {} {a; $h}\nb\n",
        "proc a {} {uplevel 1 \"\\$h\"}\nproc b {} {set h work; a}\nb\n",
        "proc a {n} {uplevel 1 [list set $n work]}\nproc b {} {a h; $h}\nb\n",
    ] {
        refused(&format!("{work}{way}"), "job", "");
    }
    // The other procedure has a variable of its own.
    becomes(
        &format!(
            "{work}proc a {{}} {{set h work; puts $h}}\nproc b {{h}} {{$h}}\na\nb {{puts x}}\n"
        ),
        "job",
        "proc job {} {puts ok}\nproc a {} {set h work; puts $h}\nproc b {h} {$h}\na\nb {puts x}\n",
    );
    becomes(
        &format!("{work}proc a {{}} {{set h work; puts $h}}\nproc b {{}} {{global h; $h}}\na\n"),
        "job",
        "proc job {} {puts ok}\nproc a {} {set h work; puts $h}\nproc b {} {global h; $h}\na\n",
    );
}

#[test]
fn a_procedure_given_to_an_imported_command_of_a_package_refuses() {
    let imports = "package require tcltest\nnamespace import ::tcltest::*\n";
    for program in [
        "proc eq|ual {a b} {string equal $a $b}\nproc mode {n c} {customMatch $n $c}\nmode near equal\n",
        "proc eq|ual {} {return 1}\nproc t {n b r} {test $n d -body $b -result $r}\nt a-1 {set x [equal]} 1\n",
    ] {
        refused(&format!("{imports}{program}"), "same", "");
    }
}

#[test]
fn a_name_behind_the_first_word_of_a_list_refuses_where_the_list_is_used() {
    let work = "proc other {} {}\nproc |work {} {puts w}\n";
    for used in [
        "foreach h {other work} {$h}\n",
        "foreach h [split other,work ,] {$h}\n",
        "set p {work fresh}; rename {*}$p\n",
        "set c {x work}; rename [lindex $c 1] fresh\n",
        "try {set x {other work}} on ok {l} {[lindex $l 1]}\n",
    ] {
        refused(&format!("{work}{used}"), "w", "line 3");
    }
    becomes(
        "proc |work {} {}\nputs {other work}\nset l {other work}\nputs $l\n",
        "w",
        "proc w {} {}\nputs {other work}\nset l {other work}\nputs $l\n",
    );
    refused(
        "namespace eval |box {proc get {} {puts g}}\nforeach n {q box} {${n}::get}\n",
        "w",
        "line 2",
    );
}

#[test]
fn a_dictionary_key_that_dict_with_makes_a_global_variable_refuses() {
    refused(
        "set d {n 1 val 2}\ndict with d {puts $|val}\n",
        "w",
        "line 2",
    );
}

#[test]
fn an_error_message_that_the_program_expects_refuses() {
    let work = "proc |work {{n 1}} {}\n";
    for compared in [
        "catch {work 1 2} m; puts [expr {$m eq {wrong # args: should be \"work ?n?\"}}]\n",
        "catch {work 1 2} m; puts [string match {*be \"work *} $m]\n",
        "try {work 1 2} on error {m} {puts [string match {*be \"work *} $m]}\n",
    ] {
        refused(&format!("{work}{compared}"), "w", "line 2");
    }
}

#[test]
fn a_name_in_the_options_or_the_expected_result_of_a_test_refuses() {
    let start =
        "package require tcltest\nnamespace import ::tcltest::*\nproc |mk {{n 1}} {return $n}\n";
    for test in [
        "set o {-setup {set x 1} -cleanup mk}; test a-1 d -body {set v 1} {*}$o\n",
        "proc t {n args} {test $n d {*}$args}; t a-1 -body {mk 1} -result 1\n",
        "set b {mk 1}; set o {-result 1}; test a-1 d {*}$o -body $b\n",
        "test a-1 d -body {mk 1 2} -returnCodes error -result {*mk*} -match glob\n",
        "test a-1 d -body {info commands mk} -result mk\n",
    ] {
        refused(&format!("{start}{test}"), "w", "line 4");
    }
    becomes(
        &format!("{start}test a-1 {{mk works}} -body {{mk 1}} -result 1\n"),
        "w",
        &format!(
            "{}test a-1 {{mk works}} -body {{w 1}} -result 1\n",
            start.replace("|mk", "w")
        ),
    );
}

#[test]
fn a_test_in_a_file_without_the_import_runs_its_body() {
    for (program, place) in [
        ("proc |mk {} {}\nset b mk\ntest a-1 d -body $b\n", "line 2"),
        (
            "proc |cmp {a b} {}\nproc mode {n c} {customMatch $n $c}\nmode near cmp\n",
            "line 3",
        ),
    ] {
        refused(program, "w", place);
    }
}

#[test]
fn a_variable_beside_a_comparison_with_a_class_is_renamed() {
    becomes(
        "oo::class create C {method m {x} {\n set |kind a\n if {[self class] eq $kind} {puts $x}\n}}\n[C new] m b\n",
        "w",
        "oo::class create C {method m {x} {\n set w a\n if {[self class] eq $w} {puts $x}\n}}\n[C new] m b\n",
    );
    becomes(
        "oo::class create C {method m {} {\n set |mode {}\n set d {mode a}\n puts [string equal [self class] $d]$mode\n}}\n[C new] m\n",
        "w",
        "oo::class create C {method m {} {\n set w {}\n set d {mode a}\n puts [string equal [self class] $d]$w\n}}\n[C new] m\n",
    );
}

const MOVED: &str = "proc p {} {return old}\nputs [p]\nrename p gone\nproc p {} {return new}\n\
                     puts [p][gone]\nproc main {} {p}\n";

#[test]
fn one_of_two_procedures_that_had_the_name_is_renamed() {
    becomes(
        &MOVED.replacen("proc p", "proc |p", 1),
        "q",
        "proc q {} {return old}\nputs [q]\nrename q gone\nproc p {} {return new}\n\
         puts [p][gone]\nproc main {} {p}\n",
    );
    becomes(
        &MOVED.replace("proc p {} {return new", "proc |p {} {return new"),
        "q",
        "proc p {} {return old}\nputs [p]\nrename p gone\nproc q {} {return new}\n\
         puts [q][gone]\nproc main {} {q}\n",
    );
    becomes(
        "proc |p {} {return old}\nputs [p]\nproc o {} {return other}\n\
         interp alias {} p {} o\nputs [p]\n",
        "q",
        "proc q {} {return old}\nputs [q]\nproc o {} {return other}\n\
         interp alias {} p {} o\nputs [p]\n",
    );
}

#[test]
fn a_body_that_calls_both_procedures_of_a_name_refuses() {
    for call in ["puts [main]", "after 0 {puts [p]}"] {
        let program = format!(
            "proc p {{}} {{return old}}\nproc main {{}} {{p}}\n{call}\nrename p gone\n\
             proc p {{}} {{return new}}\nputs [main]\nupdate\n"
        );
        for at in ["proc p {} {return old", "proc p {} {return new"] {
            let marked = program.replace(at, &at.replacen("p {}", "|p {}", 1));
            renamed(&marked, "q").expect_err(&marked);
        }
    }
}

#[test]
fn a_word_that_the_ensemble_does_not_look_up_is_no_reason_to_refuse() {
    let work = "namespace eval n {proc |work {p x} {return $p$x}; namespace export *";
    for rest in [
        "; namespace ensemble create -parameters p}\nputs [n work work work]\n",
        "; namespace ensemble create}\nproc other {args} {}\n\
         namespace ensemble configure n -map {work ::other}\nputs [n work a]\n",
    ] {
        renamed(&format!("{work}{rest}"), "w").expect(rest);
    }
    refused(
        &format!(
            "{work}; namespace ensemble create}}\nproc other {{args}} {{}}\n\
             if {{[llength $argv]}} {{namespace ensemble configure n -map {{work ::other}}}}\n\
             puts [n work a]\n"
        ),
        "w",
        "line 4",
    );
}

#[test]
fn a_text_that_subst_leaves_alone_is_followed_to_its_use() {
    becomes(
        "set |x 5\nputs [subst {$x \\$x}]\nputs [subst -novariables {$x}]\n",
        "w",
        "set w 5\nputs [subst {$w \\$x}]\nputs [subst -novariables {$x}]\n",
    );
    refused(
        "set |x 5\nset t [subst -novariables {puts $x}]\neval $t\n",
        "w",
        "line 2",
    );
}

#[test]
fn a_method_of_an_object_with_the_name_of_an_ensemble_refuses() {
    refused(
        "oo::class create C {method |work {} {return o}}\n\
         namespace eval n {proc rest {} {return e}; namespace export rest; \
         namespace ensemble create}\n\
         proc mk {} {C create n; puts [n work]}\ncatch mk\n",
        "w",
        "ensemble",
    );
}

#[test]
fn an_ensemble_that_is_configured_later_keeps_its_calls() {
    let work = "namespace eval n {proc |work {} {return w}; proc rest {} {return r}";
    let after = work.replace("|work", "w");
    becomes(
        &format!(
            "{work}; namespace ensemble create}}\n\
             namespace ensemble configure n -subcommands {{work}}\nputs [n work]\n"
        ),
        "w",
        &format!(
            "{after}; namespace ensemble create}}\n\
             namespace ensemble configure n -subcommands {{w}}\nputs [n w]\n"
        ),
    );
    becomes(
        &format!("{work}; namespace ensemble create -map [dict create work ::n::work]}}\nn work\n"),
        "w",
        &format!("{after}; namespace ensemble create -map [dict create work ::n::w]}}\nn work\n"),
    );
    all_refused(&[
        (
            &format!(
                "{work}; namespace ensemble create -subcommands {{work rest}}}}\n\
                 namespace ensemble configure n -map {{work ::n::rest}}\nputs [n work]\n"
            ),
            "w",
            "by a name and by a map",
        ),
        (
            &format!(
                "{work}; namespace export rest; namespace ensemble create}}\n\
                 proc other args {{return ::n::work}}\n\
                 namespace ensemble configure n -unknown other\nputs [n go]\n"
            ),
            "w",
            "line 2",
        ),
    ]);
}

#[test]
fn a_loop_that_names_procedures_in_two_namespaces_renames_one() {
    // The order in which a table gives the names must not decide.
    for _ in 0..8 {
        becomes(
            "namespace eval a {}\nnamespace eval b {}\n\
             foreach n {a::work b::work} {proc $n {} {}}\na::|work\nb::work\n",
            "w",
            "namespace eval a {}\nnamespace eval b {}\n\
             foreach n {a::w b::work} {proc $n {} {}}\na::w\nb::work\n",
        );
    }
}

#[test]
fn a_second_name_for_a_variable_of_the_same_frame() {
    becomes(
        "proc p {} {set v 1; upvar 0 v |w; puts $w}\np\n",
        "x",
        "proc p {} {set v 1; upvar 0 v x; puts $x}\np\n",
    );
    all_refused(&[
        (
            "proc p {} {set |v 1\nupvar 0 v w\nputs $w}\np\n",
            "x",
            "line 2",
        ),
        ("set |v 1\nupvar #0 v w\nputs $w\n", "x", "line 2"),
        ("set |v 1\nupvar 0 ::v w\nputs $w\n", "x", "line 2"),
        (
            "proc p l {set |v 1\nupvar $l v w\nputs $w}\np 0\n",
            "x",
            "line 2",
        ),
    ]);
}

const APP: &str = "namespace eval app {proc |work a {return $a}; variable cnt 5}\nproc p a {}\n";

#[test]
fn a_call_in_a_namespace_that_is_only_known_at_run_time_refuses() {
    for call in [
        "if 1 {set n app; namespace eval $n {work 1}}",
        "namespace inscope app {work} 3",
        "namespace inscope app work 3",
    ] {
        refused(&format!("{APP}{call}\n"), "x", "line 3");
    }
    // The global command, while the script finds the one of the namespace.
    let program = APP.replace('|', "").replace("proc p", "proc |work");
    let call = "if 1 {set n app; namespace eval $n {work 1}}";
    refused(&format!("{program}{call}\n"), "x", "line 3");
}

#[test]
fn a_global_name_where_the_namespace_has_its_own_refuses() {
    let app = APP.replace('|', "");
    for script in ["set cnt", "list $cnt", "namespace which -variable cnt"] {
        let program = format!("{app}set |cnt 1\nnamespace eval app {{{script}}}\n");
        let reason = renamed_in("tcl8.6", &program, "x").expect_err(&program);
        assert!(reason.contains("line 4"), "{program}\n{reason}");
        // Tcl 9 doesn't look for a global variable there.
        let expected = program.replace("|cnt", "x");
        assert_eq!(renamed(&program, "x"), Ok(expected));
    }
    becomes(
        "set |cnt 1\nnamespace eval none {}\nset ::cnt\n",
        "x",
        "set x 1\nnamespace eval none {}\nset ::x\n",
    );
}

#[test]
fn a_call_behind_the_words_of_another_command_refuses() {
    let work = "proc |work a {return $a}\n";
    for call in [
        "coroutine co eval {yield; work 1}",
        "coroutine co if 1 {work 1}",
        "proc t {} {tailcall eval {work 1}}",
        "interp alias {} z {} eval {work 1}",
        "coroutine co eval {work 1}",
        "after 0 eval {{work 1}}",
    ] {
        refused(&format!("{work}{call}\n"), "x", "line 2");
    }
    for call in [
        "coroutine co set cnt",
        "proc t {} {tailcall incr cnt}",
        "interp alias {} z {} set cnt",
    ] {
        refused(&format!("set |cnt 1\n{call}\n"), "x", "line 2");
    }
    becomes(
        "proc |work a {return $a}\ncoroutine co work 1\n",
        "x",
        "proc x a {return $a}\ncoroutine co x 1\n",
    );
}

#[test]
fn a_name_that_a_child_interpreter_uses_refuses() {
    let work = "proc |work a {return $a}\ninterp create i\n";
    for call in [
        "i alias go work",
        "i alias go eval {work 1}",
        "i alias work work; i eval {work 1}",
        "interp eval i {proc work a {}; work 1}",
    ] {
        refused(&format!("{work}{call}\n"), "x", "line 3");
    }
    refused(
        "set c [interp create]\nproc |work a {}\n$c alias go work\n",
        "x",
        "line 3",
    );
    becomes(
        "proc |work a {return $a}\ninterp create i\ni alias go other\nwork 1\n",
        "x",
        "proc x a {return $a}\ninterp create i\ni alias go other\nx 1\n",
    );
}

#[test]
fn a_parameter_that_the_program_asks_for_refuses() {
    let calc = "proc calc {n {|cnt 2}} {expr {$n+$cnt}}\n";
    for call in [
        "info default calc cnt v",
        "set x cnt; info default calc $x v",
        "if {\"cnt\" in [info args calc]} {puts yes}",
        "lsearch [info args calc] cnt",
    ] {
        refused(&format!("{calc}{call}\n"), "w", "line 2");
    }
    becomes(
        &format!("{calc}info default calc n v\nputs cnt\n"),
        "w",
        "proc calc {n {w 2}} {expr {$n+$w}}\ninfo default calc n v\nputs cnt\n",
    );
}

#[test]
fn a_pattern_that_is_compared_with_listed_names_refuses() {
    let work = "proc |work a {return $a}\n";
    for call in [
        "foreach p [info procs] {if {[string match w* $p]} {$p 1}}",
        "foreach p [info procs] {if {[regexp {^w} $p]} {$p 1}}",
        "foreach p [info procs] {switch -glob $p {w* {$p 1}}}",
        "lsearch -glob [info procs] w*",
    ] {
        refused(&format!("{work}{call}\n"), "x", "line 2");
    }
    becomes(
        &format!("{work}foreach p [info procs] {{puts $p}}\nputs [string match w* $argv0]\n"),
        "x",
        "proc x a {return $a}\nforeach p [info procs] {puts $p}\nputs [string match w* $argv0]\n",
    );
}

#[test]
fn a_backslash_in_a_pattern_is_read_as_tcl_reads_it() {
    let program = |call: &str| format!("proc |lane a {{return $a}}\n{call}\n");
    let listed = |test: &str| program(&format!("foreach p [info procs] {{{test}}}"));
    let clause = |list: &str| listed(&format!("switch -glob $p {list}"));
    let matched = |pattern: &str| {
        [
            listed(&format!("if {{[string match {pattern} $p]}} {{$p 1}}")),
            clause(&format!("{{{pattern} {{$p 1}}}}")),
        ]
    };
    // In braces `\n` is the letter. Without them it is a newline, and the
    // pattern of `l\*` is `l*`.
    for pattern in [r"{*\n*}", r"l\*", r#""l\*""#, r"\[a-l\]*", r#""\[a-l\]*""#] {
        for program in matched(pattern) {
            refused(&program, "x", "line 2");
        }
    }
    for pattern in [r"*\n*", r#""*\n*""#, r"{l\*}", r"l\\*", r"{\[a-l\]*}"] {
        for program in matched(pattern) {
            renamed(&program, "x").expect(&program);
        }
    }
    refused(&program(r"puts [info procs \[a-l\]*]"), "x", "line 2");
    renamed(&program(r"puts [info procs *\n*]"), "x").expect("a newline is no `n`");
}

#[test]
fn a_relative_path_that_can_mean_two_namespaces_refuses() {
    let own = "namespace eval app {variable cnt 5; variable |only 6}\n\
               namespace eval other {namespace eval app {variable cnt 8}}\n";
    for program in [
        "namespace eval other {proc go {} {set x $app::only}}\n",
        "namespace eval other {proc go {} {set app::only}}\n",
        "proc other::go {} {set app::only}\n",
    ] {
        let program = format!("{own}{program}");
        renamed_in("tcl8.6", &program, "w").expect_err(&program);
    }
    let program = "namespace eval app {variable |only 6}\nputs $app::only\n";
    let expected = program.replace('|', "").replace("only", "w");
    assert_eq!(renamed_in("tcl8.6", program, "w"), Ok(expected));
}

#[test]
fn a_text_that_runs_beside_a_local_variable_refuses() {
    for run in ["eval $s", "catch $s", "if 1 $s", "uplevel 0 $s"] {
        let program = format!("proc tmp {{s}} {{set |data 9; {run}}}\nputs [tmp {{incr data}}]\n");
        renamed(&program, "w").expect_err(&program);
    }
    for (run, text) in [
        ("expr $s", "{$data+1}"),
        ("subst $s", "{<$data>}"),
        ("set $s", "data"),
        ("info exists $s", "data"),
    ] {
        let program = format!("proc tmp {{s}} {{set |data 9; {run}}}\nputs [tmp {text}]\n");
        renamed(&program, "w").expect_err(&program);
    }
    let program = "proc tmp {s} {set |data 9; eval $s}\nputs [tmp {incr other}]\n";
    let expected = program.replace("|data", "w");
    assert_eq!(renamed(program, "w"), Ok(expected));
}

#[test]
fn a_name_that_a_loop_or_a_replaced_procedure_links_refuses() {
    for program in [
        "set cnt 1; set |data x\n\
         proc tmp {} {foreach v {cnt data} {global $v}; return $cnt$data}\nputs [tmp]\n",
        "set |cnt 1\nproc tmp {} {global cnt; incr cnt}\ntmp\n\
         proc tmp {{v cnt}} {global $v; set $v}\nputs [tmp]\n",
        "set |cnt 1\nproc tmp {{v cnt}} {global $v; set $v}\nputs [tmp]\n\
         proc tmp {} {global cnt; incr cnt}\ntmp\n",
    ] {
        renamed(program, "w").expect_err(program);
    }
}

#[test]
fn a_procedure_that_knows_the_name_of_its_callers_variable_refuses() {
    let caller = "proc tmp {} {set |data 9; q; set data}\nputs [tmp]\n";
    for own in [
        "proc q {} {set n data; upvar 1 $n w; incr w}\n",
        "proc q {{n data}} {uplevel 1 [list incr $n]}\n",
        "proc q {} {set d {n data}; dict with d {}; upvar 1 $n w; incr w}\n",
        "proc give {} {return {incr data}}\nproc q {} {uplevel 1 [give]}\n",
    ] {
        let program = format!("{own}{caller}");
        renamed_in("tcl8.6", &program, "w").expect_err(&program);
    }
}

#[test]
fn a_name_for_another_frame_does_not_refuse() {
    for program in [
        // `other` gives `q` the name of its own variable.
        "proc q {v} {upvar 1 $v w; set w 1}\nproc other {} {q data}\n\
         proc tmp {} {set |data 9; return $data}\n",
        // `q` never runs in the frame of `tmp`.
        "proc q {} {set n data; upvar 1 $n w; incr w}\nproc other {} {set data 1; q}\n\
         proc tmp {} {set |data 9; return $data}\n",
    ] {
        renamed_in("tcl8.6", program, "w").unwrap();
    }
}

#[test]
fn a_procedure_whose_name_is_the_end_of_a_computed_path_refuses() {
    let app = "namespace eval app {proc |inc {} {return 1}}\n";
    for body in [
        "app::$f",
        "set ns app; ${ns}::$f",
        "eval app::$f",
        "uplevel 1 [list app::$f]",
        "[format app::%s $f]",
        "[format %s::%s app $f]",
        "[join [list app $f] ::]",
        "set c app; append c :: $f; $c",
        "set c app::; append c $f; $c",
        "set c app::$f; $c",
    ] {
        refused(
            &format!("{app}proc tmp f {{{body}}}\ntmp inc\n"),
            "w",
            "line 3",
        );
    }
    refused(
        &format!("{app}foreach f {{inc}} {{app::$f}}\n"),
        "w",
        "line 2",
    );
}

#[test]
fn a_path_to_another_namespace_does_not_refuse() {
    becomes(
        "namespace eval app {proc |inc {} {return 1}}\nnamespace eval two {proc inc {} {return 2}}\nproc tmp f {two::$f}\ntmp inc\napp::inc\n",
        "w",
        "namespace eval app {proc w {} {return 1}}\nnamespace eval two {proc inc {} {return 2}}\nproc tmp f {two::$f}\ntmp inc\napp::w\n",
    );
}

#[test]
fn a_local_variable_whose_name_stands_only_in_values_refuses() {
    all_refused(&[
        (
            "proc get v {upvar 1 $v w; set w data}\nproc tmp {} {set |data 9; get k; set f k; incr [set $f]}\ntmp\n",
            "w",
            "line 1",
        ),
        (
            "proc q k {set |data 1; set d [dict create $k 5]; dict with d {}; return $data}\nq data\n",
            "w",
            "line 2",
        ),
    ]);
}

#[test]
fn a_call_through_a_value_that_names_the_ensemble_refuses() {
    let ens = "namespace eval ens {proc |sum {} {return e}; namespace export sum; namespace ensemble create}\n";
    for call in [
        "set o ens\n$o sum\n",
        "proc mk {} {return ens}\n[mk] sum\n",
        "proc mk {} {return ens}\nset o [mk]\n$o sum\n",
    ] {
        refused(&format!("{ens}{call}"), "w", "line");
    }
    refused(
        "proc |sum {} {return s}\nset o {}\n{*}$o sum\n",
        "w",
        "line 3",
    );
}

#[test]
fn a_letter_that_a_backslash_replaces() {
    let fill = "proc fill {v t} {upvar 1 $v x; set x $t}\n";
    becomes(
        &format!("{fill}proc go {{|n}} {{fill r \"a\\n\"; return \"$n\\n$r\"}}\ngo 3\n"),
        "fresh",
        &format!("{fill}proc go {{fresh}} {{fill r \"a\\n\"; return \"$fresh\\n$r\"}}\ngo 3\n"),
    );
    for text in ["{\\n}", "\"\\\\n\""] {
        refused(
            &format!("{fill}proc go {{|n}} {{fill r {text}; return $n}}\ngo 3\n"),
            "fresh",
            "caller",
        );
    }
    refused(
        &format!("{fill}proc go {{|s}} {{fill r \"\\s\"; return $s}}\ngo 3\n"),
        "fresh",
        "caller",
    );
}

#[test]
fn a_subcommand_behind_an_ensemble_that_is_a_value() {
    let ensemble = "namespace eval ens {proc |sum {} {return e}; proc two {} {return t}; namespace export sum two; namespace ensemble create}\nproc mk {} {return ens}\nset o [mk]\n";
    for call in [
        "eval $o sum",
        "eval [list $o sum]",
        "eval \"$o sum\"",
        "set m sum; $o $m",
        "set c $o; lappend c sum; {*}$c",
        "uplevel #0 [list $o sum]",
        "$o su",
        "eval $o su",
        "set m su; $o $m",
        "set m sum; ens $m",
        "set m su; ens $m",
        "set m sum; eval ens $m",
        "set m sum; eval [list ens $m]",
    ] {
        refused(&format!("{ensemble}{call}\n"), "fresh", "line 4");
    }
    for call in [
        "eval $script",
        "set s string; $s length su; puts sum",
        "set m two; ens $m; ens sum",
    ] {
        assert!(
            renamed(&format!("{ensemble}{call}\n"), "fresh").is_ok(),
            "{call}"
        );
    }
}

#[test]
fn a_computed_path_in_a_lambda() {
    let app = "namespace eval app {proc |inc {} {return 1}}\nnamespace eval other {proc x {} {}}\n";
    for call in [
        "set f inc\napply {n {app::$n}} $f",
        "set f inc\nset l {n {app::$n}}\napply $l $f",
        "set f inc\napply [list n {app::$n}] $f",
    ] {
        refused(&format!("{app}{call}\n"), "fresh", "line 3");
    }
    let other = format!("{app}set f inc\napply {{n {{other::$n}}}} x\n");
    assert!(renamed(&other, "fresh").is_ok());
}

#[test]
fn a_value_in_a_lambda_with_the_namespace_of_the_procedure() {
    let app = "namespace eval app {proc |inc {} {return 1}}\nnamespace eval other {proc x {} {}}\n";
    for call in [
        "apply {n {$n} ::app} inc",
        "apply {n {$n} app} inc",
        "set l {n {$n} ::app}; apply $l inc",
        "apply [list n {$n} ::app] inc",
        "apply {n {$n} ::app} [lindex {inc x} 0]",
    ] {
        refused(&format!("{app}{call}\n"), "fresh", "line 3");
    }
    for call in [
        "apply {n {$n} ::other} x; puts [list inc]",
        "apply {{} {puts hi} ::app}; puts [list inc]",
        "if {![llength $n field]} {puts [list inc]}",
    ] {
        assert!(
            renamed(&format!("{app}{call}\n"), "fresh").is_ok(),
            "{call}"
        );
    }
}

#[test]
fn an_ensemble_that_gets_another_name() {
    let ensemble = "namespace eval ens {proc |sum {} {return e}; namespace export sum; namespace ensemble create}\n";
    for call in [
        "rename ens K; K sum",
        "rename ens K; rename K L; L sum",
        "interp alias {} K {} ens; K sum",
        "proc go {n} {rename ens $n}; go K; K sum",
        "rename ens K; K su",
    ] {
        refused(&format!("{ensemble}{call}\n"), "fresh", "line 2");
    }
    for call in [
        "rename ens K; proc two {} {}; two",
        "rename two K; K sum",
        "rename ens K; string length sum",
    ] {
        assert!(
            renamed(&format!("{ensemble}{call}\n"), "fresh").is_ok(),
            "{call}"
        );
    }
}

#[test]
fn a_call_behind_a_value_that_can_be_empty() {
    let program = "proc |sum {} {return s}\n";
    for call in [
        "set o {}; {*}$o sum",
        "set o [list]; {*}$o sum",
        "set o [string range abc 5 6]; {*}$o sum",
        "{*}[list] sum",
        "{*}$a {*}$b sum",
    ] {
        refused(&format!("{program}{call}\n"), "fresh", "line 2");
    }
    for call in [
        "set o [list string length]; {*}$o abc; sum",
        "string length {*}$o sum",
    ] {
        assert!(
            renamed(&format!("{program}{call}\n"), "fresh").is_ok(),
            "{call}"
        );
    }
}

#[test]
fn a_name_that_a_command_joins_from_parts() {
    for body in [
        "append w da ta; set $w 9",
        "append w da; append w ta; set $w 9",
        "set w da; append w ta; set $w 9",
        "set [format %s%s da ta] 9",
        "set [join {da ta} {}] 9",
        "set [string cat da ta] 9",
    ] {
        let program = format!("proc tmp {{}} {{set |data 1; {body}; return $data}}\n");
        refused(&program, "fresh", "parts");
    }
    for body in [
        "append w da t; puts $w",
        "set w da; append v ta; puts $w$v",
        "set w da; set w {}; append w ta; puts $w",
        "set w da; append w $x ta; puts $w",
        "lappend w da ta; puts $w",
        "set w {}; append w data; puts $w",
        "append w data; puts $w",
        "append w {} data; puts $w",
    ] {
        let program = format!("proc tmp {{x}} {{set |data 1; {body}; return $data}}\n");
        assert!(renamed(&program, "fresh").is_ok(), "{body}");
    }
}

#[test]
fn a_local_that_the_procedure_lists_by_a_pattern() {
    let program = |call: &str| format!("proc go {{}} {{set |cnt 1; {call}}}\n");
    for call in ["info vars t*", "info locals c*", "set p t*; info vars $p"] {
        refused(&program(call), "tab", "pattern");
    }
    for call in ["info vars q*", "info vars *"] {
        assert!(renamed(&program(call), "tab").is_ok(), "{call}");
    }
    let other = format!(
        "{}proc two {{}} {{info vars t*}}\n",
        program("info vars q*")
    );
    assert!(renamed(&other, "tab").is_ok());
}

#[test]
fn a_listed_name_that_the_program_joins_with_another_text() {
    for program in [
        "proc go {} {set |tab 1; info vars t*}\nputs [go][pwd]\n",
        "proc go {} {set |tab 1; foreach v [info locals] {set r x$v}; return $r}\n",
        "proc go {} {set p t*; set |tab 1; set v [info vars $p]; return ${v}2}\n",
        "proc |tab {} {}\nforeach p [info procs t*] {puts ${p}_old}\n",
        "proc |tab {} {[lindex [info level 0] 0]2}\nproc tab2 {} {}\n",
        "proc who {} {return x[lindex [info level -1] 0]}\nproc |tab {} {who}\n",
    ] {
        refused(program, "tzz", "another text");
    }
    for program in [
        "proc go {} {set |tab 1; info vars t*}\nputs \"vars: [go], [pwd]\"\n",
        "proc go {} {set |tab 1; foreach v [info vars t*] {lappend r $v}}\nputs x[pwd]\n",
        "proc |tab {} {}\nproc go n {if {[info commands ::$n] eq {}} {puts a$n}}\n",
        "proc who {} {return x[lindex [info level -1] 0]}\nproc |tab {} {}\n",
        "proc |tab {} {}\nproc go {} {return x[lindex [info level 0] 0]}\n",
    ] {
        assert!(renamed(program, "tzz").is_ok(), "{program}");
    }
}

#[test]
fn a_variable_name_that_begins_with_a_value() {
    let program =
        |body: &str| format!("proc tmp {{}} {{set |data 1; {body}; return $data}}\ntmp\n");
    for body in [
        "set w da; set $w[string tolower TA] 9",
        "set w da; incr $w$x",
    ] {
        refused(&program(body), "fresh", "put");
    }
    for body in [
        "set w do; set $w[string tolower TA] 9",
        "set w da; puts $w$x",
    ] {
        assert!(renamed(&program(body), "fresh").is_ok(), "{body}");
    }
}

#[test]
fn a_variable_read_through_a_second_dollar() {
    let program = |before: &str, read: &str| {
        format!("proc tmp {{}} {{set |data 7; {before}; return [list [{read}] $data]}}\ntmp\n")
    };
    for read in ["subst $$x", "subst -nocommands $$x", "expr $$x"] {
        refused(&program("set x data", read), "fresh", "a text");
        let other = program("set y 3; set x y", read);
        assert!(renamed(&other, "fresh").is_ok(), "{other}");
    }
}

#[test]
fn a_name_in_the_numbers_of_its_characters() {
    let program = |text: &str| {
        format!("proc go {{x6e}} {{set z [subst {text}]; set |n 1; set $z 7; return $n}}\n")
    };
    for text in [r#""\\x6e""#, r"{\x6e}", r"{\u006e}", r"{\156}"] {
        refused(&program(text), "fresh", "backslash");
    }
    for text in [r"{\x6f}", r"{\t}", r#""\\d""#] {
        assert!(renamed(&program(text), "fresh").is_ok(), "{text}");
    }
}

#[test]
fn a_procedure_that_a_method_calls_by_its_own_name() {
    for class in [
        "oo::class create C {method speak {} {[self method]}}",
        "oo::class create C {method speak {} {[lindex [info level 0] 1]}}",
        "oo::class create C {method unknown {c args} {$c}}\n[C new] speak",
        "oo::class create C {forward go run speak}",
    ] {
        let program = format!("proc |speak {{}} {{return hi}}\n{class}\n");
        assert!(renamed(&program, "fresh").is_err(), "{program}");
    }
    for class in [
        "oo::class create C {method speak {} {return [self method]}}",
        "oo::class create C {method speak {} {}; forward go my speak}",
        "oo::class create C {method other {} {[self method]}}",
    ] {
        let program = format!("proc |speak {{}} {{return hi}}\n{class}\n");
        assert!(renamed(&program, "fresh").is_ok(), "{program}");
    }
}

#[test]
fn an_ensemble_that_a_moved_procedure_or_a_script_names() {
    let program = "oo::class create A {method sum {} {}}\nnamespace eval ens {proc |sum {} {}; namespace export sum; namespace ensemble create}\n";
    for call in [
        "proc mk {} {A new}\nproc oth {} {return ens}\nrename mk {}\nrename oth mk\nset o [mk]\n$o sum",
        "proc oth {} {return ens}\nrename oth two\nrename two mk\nset o [mk]\n$o sum",
        "proc mk {s} {eval $s}\nset o [mk [expr {0 ? {A new} : {return ens}}]]\n$o sum",
    ] {
        assert!(
            renamed(&format!("{program}{call}\n"), "fresh").is_err(),
            "{call}"
        );
    }
    for call in [
        "proc mk {} {A new}\nproc oth {} {return ens}\nrename oth two\nset o [mk]\n$o sum",
        "proc mk {s} {eval $s}\nset o [mk {A new}]\n$o sum",
    ] {
        assert!(
            renamed(&format!("{program}{call}\n"), "fresh").is_ok(),
            "{call}"
        );
    }
}

#[test]
fn a_call_by_a_name_that_is_put_together_refuses() {
    let program = |call: &str| {
        format!("proc |cmd_work {{}} {{return 1}}\nproc go {{c n}} {{{call}}}\nputs [go work x]\n")
    };
    for call in [
        "cmd_$c",
        "return [cmd_$c]",
        "${n}_work",
        "cmd_${n}rk",
        "cmd_[string tolower $c] 1",
        "eval cmd_$c",
        "eval \"cmd_$c 1\"",
        "::cmd_$c",
        "${n}::cmd_$c",
        "after idle cmd_$c",
    ] {
        // The value stays the same, so a new name that fits is no better.
        for new_name in ["x", "cmd_job"] {
            refused(&program(call), new_name, "line 2");
        }
    }
    for call in [
        "$c",
        "::$c",
        "${n}::$c",
        "act_$c",
        "cmd_$c-",
        "puts cmd_$c",
        "cmd_${n}::$c",
        "puts $c; # cmd_$c",
    ] {
        renamed(&program(call), "x").expect(call);
    }
}
