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

//! The last check of a rename (`rename_check`): what tclsh 8.6.18 or 9.0.4
//! prints must stay the same, or the rename is refused with the place named.
//!
//! In every program `|` marks the cursor.

use tcl_compiler::analyser::Analyser;
use tcl_lsp_core::definition::LspRange;
use tcl_lsp_core::rename::rename_with_diagnosis;
use tcl_lsp_core::rename_check::{self, RenamedDocument, refusal};
use tcl_registry::CommandRegistry;

/// The program with its symbol at `|` renamed to `new_name`, or why not.
fn renamed(program: &str, new_name: &str) -> Result<String, String> {
    let offset = program.find('|').expect("a cursor");
    let source = program.replacen('|', "", 1);
    let before = &source[..offset];
    let line = u32::try_from(before.matches('\n').count()).unwrap();
    let character = u32::try_from(before.len() - before.rfind('\n').map_or(0, |i| i + 1)).unwrap();
    let mut analyser = Analyser::new();
    let analysis = analyser.analyse(&source, "tcl9.0").clone();
    let registry = CommandRegistry::build_default();
    let dialect = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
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
    let reason = renamed(&program.replace('~', ""), new_name).expect_err(program);
    assert!(reason.contains(place), "{program}\n{reason}");
}

/// The rename changes every word `old` that `program` writes, apart from
/// those written `~old`.
#[track_caller]
fn changes(program: &str, old: &str, new_name: &str) {
    let kept = format!("~{old}");
    let source = program.replace('~', "");
    let expected = program
        .replace('|', "")
        .replace(&kept, "\u{1}")
        .replace(old, new_name)
        .replace('\u{1}', old);
    assert_eq!(renamed(&source, new_name).as_deref(), Ok(expected.as_str()));
}

#[test]
fn a_new_name_that_hides_the_method() {
    for program in [
        "oo::class create C {method |work {} {puts w}}\n[C new] work\n",
        "oo::class create C {method |work {} {puts w}; method go {} {[self] work}}\n[C new] go\n",
        "oo::class create M {superclass oo::class}\nM create C {method |work {} {puts w}}\nset o [C new]\n$o work\n",
    ] {
        refused(program, "Fresh", "small letter");
    }
    changes(
        "oo::class create C {method |work {} {puts w}; method go {} {my work}}\n[C new] go\n",
        "work",
        "Fresh",
    );
    changes(
        "oo::class create C {method |work {} {puts w}; export work}\n[C new] work\n",
        "work",
        "Fresh",
    );
}

#[test]
fn a_new_name_that_is_taken() {
    for (program, new_name) in [
        (
            "oo::class create C {method |work {} {puts w}; method go {} {my work}}\n[C new] go\n",
            "go",
        ),
        (
            "oo::class create A {method go {} {puts g}}\noo::class create C {superclass A; method |work {} {puts w}}\n[C new] go\n",
            "go",
        ),
        (
            "oo::class create C {method |work {} {puts w}}\n[C new] work\n",
            "destroy",
        ),
        (
            "oo::class create |C {}\noo::class create D {}\nC new\n",
            "D",
        ),
        ("oo::class create |C {}\nproc d {} {}\nC new\n", "d"),
        (
            "oo::class create C {variable |v; method m {} {set v 1; set w 2}}\n",
            "w",
        ),
        (
            "oo::class create C {variable |v w; method m {} {set v 1}}\n",
            "w",
        ),
        (
            "oo::configurable create C {property |p -get {return 1} -set {}; property q}\n",
            "q",
        ),
    ] {
        refused(program, new_name, "already has the name");
    }
}

#[test]
fn a_method_of_one_object_beside_the_method_of_its_class() {
    for class in [
        "oo::class create C {method work {} {puts w}}",
        "proc p {} {}\noo::class create C {forward work p}",
    ] {
        let program = format!(
            "{class}\nC create obj\noo::objdefine obj {{method |work {{}} {{next}}}}\nobj work\n"
        );
        refused(&program, "fresh", "");
        let program = format!(
            "{}\nC create obj\noo::objdefine obj {{method work {{}} {{next}}}}\nobj work\n",
            class.replace("work", "|work")
        );
        refused(&program, "fresh", "");
    }
    refused(
        "oo::class create C {method |work {} {puts w}}\nC create obj\noo::objdefine obj forward go my work\nobj go\n",
        "fresh",
        "line 3",
    );
}

#[test]
fn a_call_that_a_subclass_or_a_mixin_answers() {
    for program in [
        "oo::class create A {method go {} {my work}}\noo::class create C {superclass A; method |work {} {puts w}}\n[C new] go\n",
        "oo::class create A {method go {} {my work}}\noo::class create C {mixin A; method |work {} {puts w}}\n[C new] go\n",
    ] {
        refused(program, "fresh", "line 1");
    }
}

#[test]
fn a_definition_that_a_later_one_deletes() {
    refused(
        "oo::class create A {method |work {} {puts a}}\noo::class create C {superclass A; method work {} {puts c}}\noo::define C deletemethod work\n[C new] work\n",
        "fresh",
        "line",
    );
}

#[test]
fn an_object_and_a_method_in_a_list_or_a_text() {
    let class = "oo::class create C {method |work {} {puts w}}\nset o [C new]\n";
    for rest in [
        "{*}[list $o work]",
        "set cmd [list $o work]; {*}$cmd",
        "interp alias {} go {} $o work; go",
        "trace add variable tv write [list apply {{o args} {$o work}} $o]; set tv 1",
        "eval \"$o work\"",
        "interp eval {} \"$o work\"",
        "after 0 \"$o work\"; update",
        "subst \"\\[$o work\\]\"",
        "puts [expr {{work} in [info object methods $o]}]",
    ] {
        refused(&format!("{class}{rest}\n"), "fresh", "line 3");
    }
    changes(
        "oo::class create C {method |work {} {puts w}}\nset o [C new]\n# ~work\nputs \"~work it\"\n$o work\n",
        "work",
        "fresh",
    );
    changes(
        "oo::class create C {method |work {} {puts w}}\nset state ~work\nif {$state eq \"~work\"} {[C new] work}\n",
        "work",
        "fresh",
    );
}

#[test]
fn a_computed_method_name_in_the_method_of_one_object() {
    for call in [
        "set m Help; my $m",
        "[namespace which my] Help",
        "[self namespace]::my Help",
        "eval my Help",
    ] {
        refused(
            &format!(
                "oo::object create obj\noo::objdefine obj {{\n method |Help {{}} {{puts h}}\n method go {{}} {{{call}}}\n}}\nobj go\n"
            ),
            "Fresh",
            "",
        );
    }
}

#[test]
fn an_instance_variable_that_a_later_definition_uses() {
    changes(
        "oo::class create C {variable |cnt; constructor {} {set cnt 3}}\noo::define C {method two {} {incr cnt}}\n[C new] two\n",
        "cnt",
        "fresh",
    );
    changes(
        "oo::class create C {variable |cnt; constructor {} {set cnt 3}}\noo::define C method go {} {puts $cnt}\n[C new] go\n",
        "cnt",
        "fresh",
    );
    changes(
        "oo::class create C {variable cnt; constructor {} {set cnt 3}}\noo::define C {method go {} {puts $|cnt}}\n[C new] go\n",
        "cnt",
        "fresh",
    );
}

#[test]
fn an_instance_variable_named_in_another_way() {
    for body in [
        "my eval {puts $cnt}",
        "puts [set [self namespace]::cnt]",
        "namespace upvar [self namespace] cnt c; puts $c",
        "set n cnt; puts [set $n]",
        "puts [info vars cnt]",
        "my up cnt",
    ] {
        refused(
            &format!(
                "oo::class create C {{\n variable |cnt\n constructor {{}} {{set cnt 3}}\n method up {{n}} {{upvar 1 $n x; incr x}}\n method go {{}} {{{body}}}\n}}\n[C new] go\n"
            ),
            "fresh",
            "line 5",
        );
    }
    refused(
        "oo::object create obj\noo::objdefine obj {\n variable |cnt\n method init {} {set cnt 3}\n method go {} {puts [set [my varname cnt]]}\n}\nobj init\nobj go\n",
        "fresh",
        "line 5",
    );
}

#[test]
fn a_class_name_in_a_value() {
    let class = "oo::class create |Kid {method m {} {puts k}}\n";
    for rest in [
        "foreach c {Other Kid} {if {$c ne \"Other\"} {[$c new] m}}",
        "proc mk {c} {[$c new] m}\nmk Kid",
        "set d {k Kid}\n[[dict get $d k] new] m",
        "puts [info object isa class Kid]",
    ] {
        refused(&format!("{class}{rest}\n"), "Fresh", "main.tcl, line");
    }
    changes(
        "namespace eval n {oo::class create |Kid {}; namespace export Kid}\nnamespace import n::Kid\nKid new\n",
        "Kid",
        "Fresh",
    );
}

#[test]
fn a_property_in_a_value() {
    refused(
        "oo::configurable create C {property |work -get {return 1} -set {}}\nset o [C new]\nset p -work\nputs [$o configure $p]\n",
        "fresh",
        "line 3",
    );
}

#[test]
fn a_procedure_takes_the_name_of_another_command() {
    let start = "oo::class create C {method m {} {}}\nC create obj\nproc |work {} {}\n";
    refused(
        &format!("{start}interp alias {{}} go {{}} obj m\ngo\nwork\n"),
        "go",
        "already has the name",
    );
    changes(&format!("{start}work\n"), "work", "go");
    for other in ["interp alias {} go {} $o m", "rename obj go"] {
        refused(
            &format!("{start}{other}\nwork\n"),
            "go",
            "already has the name",
        );
    }
}

#[test]
fn a_parameter_beside_an_instance_variable_of_its_name() {
    changes(
        "oo::class create C {method set {|cnt} {puts p$cnt}}\noo::define C {variable other}\n",
        "cnt",
        "fresh",
    );
    let program = "oo::class create C {variable cnt; method set {|cnt} {puts p$cnt}; method go {} {puts $cnt}}\n";
    assert_eq!(
        renamed(program, "fresh"),
        Ok("oo::class create C {variable cnt; method set {fresh} {puts p$fresh}; method go {} {puts $cnt}}\n".to_owned())
    );
}

#[test]
fn a_method_of_a_class_with_a_computed_name() {
    let class = "proc mk {n} {oo::class create $n {method |work {} {puts w}}}\nmk C\n";
    for user in [
        "oo::class create Z {superclass C; method go {} {my work}}\n[Z new] go\n",
        "oo::class create Z {superclass C}\noo::define Z method work {} {puts z; next}\n[Z new] work\n",
    ] {
        refused(&format!("{class}{user}"), "fresh", "");
    }
    refused(
        "oo::class create Meta {superclass oo::class; method make {} {my new}}\nMeta create C {method work {} {puts w}}\nC create obj\noo::objdefine obj {method |work {} {puts ob; next}}\nobj work\n",
        "fresh",
        "",
    );
}

#[test]
fn a_class_named_only_in_the_second_file() {
    let library = "oo::class create Kid {method m {} {}}\n";
    let main = "source lib.tcl\noo::define Kid method n {} {}\n[Kid new] n\n";
    let dialect = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let [of_library, of_main] =
        [library, main].map(|source| Analyser::new().analyse(source, "tcl9.0").clone());
    let edit = |line, start| tcl_lsp_core::definition::LspRange {
        start_line: line,
        start_character: start,
        end_line: line,
        end_character: start + 3,
    };
    let documents = [
        RenamedDocument {
            uri: "file:///main.tcl",
            source: main,
            dialect,
            analysis: &of_main,
            edits: vec![edit(1, 11), edit(2, 1)],
        },
        RenamedDocument {
            uri: "file:///lib.tcl",
            source: library,
            dialect,
            analysis: &of_library,
            edits: Vec::new(),
        },
    ];
    let reason = refusal(&documents, "Fresh").expect("a refusal").reason;
    assert!(reason.contains("lib.tcl, line 1"), "{reason}");
}

#[test]
fn a_call_whose_method_keeps_its_name() {
    let source = "oo::class create C {classmethod work {} {puts w}}\n[C new] work\n";
    let documents = [RenamedDocument {
        uri: "file:///main.tcl",
        source,
        dialect: tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        analysis: &Analyser::new().analyse(source, "tcl9.0").clone(),
        edits: vec![tcl_lsp_core::definition::LspRange {
            start_line: 1,
            start_character: 8,
            end_line: 1,
            end_character: 12,
        }],
    }];
    let reason = refusal(&documents, "fresh").expect("a refusal").reason;
    assert!(reason.contains("main.tcl, line 1"), "{reason}");
}

#[test]
fn a_tail_call_of_another_class() {
    changes(
        "oo::class create D {method go {} {tailcall my other}; method other {} {}}\noo::class create C {method |work {} {}; method go {n} {tailcall my work}}\nset o [C new]\n$o go 1\n",
        "work",
        "fresh",
    );
    let program = "oo::class create D {method work {} {}; method go {} {tailcall my work}}\noo::class create C {method |work {} {}; method go {n} {$n go}}\n[D new] go\n";
    assert_eq!(
        renamed(program, "fresh"),
        Ok(program.replace("|work", "fresh"))
    );
}

#[test]
fn a_text_that_reaches_a_computed_method() {
    let class = "oo::class create C {method |work {} {}; method say {t} {puts $t}}\nset o [C new]\nproc call {x m} {$x $m}\n";
    for flow in [
        "call $o work",
        "set n work\ncall $o $n",
        "set n [string trim { work }]\nset k $n\ncall $o $k",
        "foreach n {work} {call $o $n}",
        "set d [dict create a work]\ncall $o [dict get $d a]",
        "proc which {} {return work}\ncall $o [which]",
        "proc which {} {puts a; set r work}\ncall $o [which]",
        "proc which {a} {if {$a} {return work}; puts a}\ncall $o [which 1]",
        "proc which {} {set m work; upvar 0 m k; return $k}\ncall $o [which]",
        "lappend all a work\nforeach {a n} $all {call $o $n}",
        "register work",
        "proc f {} {return -code return work}\nproc g {} {f}\ncall $o [g]",
        "catch {error work} m\ncall $o $m",
        "proc f {} {return {a \"work\"}}\nforeach k [f] {call $o $k}",
        "register {$o work}",
        "proc fill {n} {upvar 1 $n x; set x work}\nfill k\ncall $o $k",
        "set c call\n$c $o work",
        "set d {k work}\ndict with d {call $o $k}",
        "catch {error work} k\ncall $o $k",
        "try {error work} on error k {call $o $k}",
        "set k work\ncall $o [expr {$argc ? {} : $k}]",
        "foreach v {k} {set $v work}\ncall $o $k",
        "proc f {} {global k; set k work}\nf\ncall $o $k",
        "proc f {} {set ::k work}\nf\ncall $o $k",
        "proc f {} {uplevel 1 {set k work}}\nf\ncall $o $k",
        "namespace eval q {variable k work}\ncall $o $q::k",
        "set s {return work}\ncall $o [eval $s]",
        "switch $argc 0 {set k work}\ncall $o $k",
        "set k [switch $argc {0 {list work}}]\ncall $o $k",
        "oo::class create D {method f {} {return work}}\ncall $o [[D new] f]",
        "oo::class create D {constructor {t} {call $::o $t}}\nD new work",
    ] {
        refused(&format!("{class}{flow}\n"), "fresh", "");
    }
    for flow in [
        "set text work\nputs $text",
        "oo::define C method work? {} {}",
        "oo::define C {method work.all {} {}}",
        "if {$argv eq {work}} {puts a}",
        "if {{work} in $argv} {puts a}",
        "$o say work",
        "proc label {} {set text work; return $text}\nputs [string length work]",
        "register {the work is done}",
        "register <work>",
        "proc f {} {set k work; puts $k}\nproc g {k} {call $::o $k}",
        "proc f {} {return work}\nputs [f]",
        "proc f {} {return -code error \"cannot work here\"}\nputs [f]",
        "if {[catch {call $o go} m]} {puts $m}\nproc f {m} {return -code error \"cannot work: $m\"}\ncatch {f a} m\nputs $m",
        "proc f {} {return {<div id=\"work\">}}\nset m [f]\nputs $m",
        "proc f {} {return -code error \"cannot work here\"}\nset m [f]\nregister $m",
        "oo::class create D {constructor {t} {puts $t; return $t}}\nset d [D new work]\nregister $d",
        "proc f {} {return [chan create {read work} q]}\nset n [f]\nputs $n",
        "register {a work.tcl}",
        "oo::class create D {method work_all {t} {eval $t}}\nregister {[at work]}",
        "register other::work",
    ] {
        let program = format!("{class}{flow}\n");
        assert_eq!(
            renamed(&program, "fresh"),
            Ok(program.replace("|work", "fresh"))
        );
    }
}

#[test]
fn an_object_of_unknown_class_in_a_built_call() {
    let class = "proc mk {n} {oo::class create $n {method |work {} {}}}\nmk C\nset o [C new]\n";
    for call in [
        "eval [list $o work]",
        "set c [list $o work]\neval $c",
        "interp alias {} go {} $o work\ngo",
        "after 1 [list $o work]",
    ] {
        refused(&format!("{class}{call}\n"), "fresh", "");
    }
    refused(
        "oo::class create C {\n variable |count\n constructor {} {set count 3}\n method go {} {my eval {set count 8}; puts $count}\n}\n[C new] go\n",
        "fresh",
        "line 4",
    );
}

#[test]
fn a_method_of_one_object_and_a_call_on_another() {
    let objects = "oo::class create C {}\nC create one\nC create two\noo::objdefine one method |ping {} {}\none ping\n";
    let program = format!("{objects}catch {{two ping}}\n");
    let expected = program
        .replace("|ping", "pang")
        .replace("one ping", "one pang");
    assert_eq!(renamed(&program, "pang"), Ok(expected));
    for change in [
        "rename one three\nthree ping",
        "two destroy\noo::copy one two\ntwo ping",
        "set o one\n$o ping",
    ] {
        refused(&format!("{objects}{change}\n"), "pang", "main.tcl, line");
    }
}

#[test]
fn two_class_objects_of_one_name_and_a_call_that_fails() {
    changes(
        "namespace eval lib {\n oo::class create C {method go {} {[self class] make}}\n oo::objdefine C method |make {} {}\n}\nnamespace eval other {\n oo::class create C {}\n oo::objdefine C method ~make {} {}\n}\nputs [::other::C ~make]\n",
        "make",
        "build",
    );
    changes(
        "oo::class create Kid {method |greet {} {}}\nputs [[Kid new] greet]\nputs [catch {[Kid make] ~greet}]\n",
        "greet",
        "hello",
    );
    changes(
        "oo::class create Kid {method |greet {} {}; self method make {} {my new}}\nputs [[Kid make] greet]\n",
        "greet",
        "hello",
    );
}

#[test]
fn a_word_that_cannot_name_a_member_is_no_reason_to_refuse() {
    let calls = "proc call {o m} {$o $m}\n";
    for program in [
        // A part of a namespace path.
        "namespace eval ~work {variable n 1}\noo::class create C {variable |work\n constructor {} {set work 2}\n method get {} {return $work$::~work::n}}\nputs [[C new] get]\n",
        "namespace eval ~work {proc a {} {return 1}}\noo::class create C {method |work {} {return [::~work::a]}}\nset ns [list ::~work::a]\nputs [[C new] work]\n",
        // An option of a command.
        "oo::class create C {method |work {} {return 1}}\nproc f {} {return {a -~work b}}\nputs [f][[C new] work]\n",
        // The subcommand of an ensemble that the program makes.
        "namespace eval w {proc ~work {x} {return $x}; namespace export *; namespace ensemble create}\noo::class create C {variable |work\n method get {} {set work 1\n return $work[w ~work 2]}}\nputs [[C new] get]\n",
    ] {
        changes(&format!("{calls}{program}"), "work", "fresh");
    }
    changes(
        "oo::class create C {variable |object\n method get {} {set object 1\n return [info ~object isa ~object [self]]$object}}\nputs [[C new] get]\n",
        "object",
        "kind",
    );
}

const TWO: &str = "oo::class create C {method work {} {puts w}}\n\
                   oo::class create E {method |work {} {puts e}}\n";

#[test]
fn a_variable_that_gets_an_object_twice() {
    for later in [
        "proc mk {} {C new}\nset o [E new]\n$o work\nset o [mk]\n$o work\n",
        "set o [E new]\n$o work\nset o [oo::copy [C new]]\n$o work\n",
        "set o [E new]\nif {$argc} {set o [eval {C new}]}\n$o work\n",
        "set o [E new]\nwhile {[incr i] < 3} {$o work; set o [lindex [list [C new]] 0]}\n",
        "proc p o {$o work}\np [E new]\np [oo::copy [C new]]\n",
        "proc r v {upvar 1 $v o; set o [C new]}\nset o [E new]\nr o\n$o work\n",
        "proc r {} {global o; set o [eval {C new}]}\nset o [E new]\nr\n$o work\n",
        "namespace eval n {variable o [C new]; $o work}\nnamespace eval n {variable o [E new]; $o work}\n",
    ] {
        let place = "nothing proves that this call";
        refused(&format!("{TWO}{later}"), "wait", place);
    }
    for later in [
        "set o \"\"\nset o [E new]\n$o work\n",
        "set o [lindex $argv 0]\nset o [E new]\n$o work\n",
        "set o [E new]\n$o work\nset o [lindex $argv 0]\nputs $o\n",
        "proc a {} {set o [E new]; $o work}\nproc b {} {set o [eval {C new}]}\n",
        "proc p o {$o work}\nset e [E new]\np $e\np [E new]\n",
    ] {
        let two = TWO.replacen("work", "~work", 1);
        changes(&format!("{two}{later}"), "work", "wait");
    }
}

#[test]
fn a_call_on_an_object_that_may_be_the_renamed_one() {
    let program = "oo::class create C {method |work {} {puts w}}\n\
                   oo::class create D {method go {} {puts g}}\n\
                   set o [oo::copy [C new]]\n$o work\nset o [D new]\n$o go\n";
    refused(program, "wait", "line 4");
}

#[test]
fn a_name_compared_with_the_running_method_or_class() {
    for (program, new_name) in [
        (
            "oo::class create |C {method m {} {if {[self class] eq \"::C\"} {puts own}}}\n[C new] m\n",
            "K",
        ),
        (
            "oo::class create |C {method m {} {}}\nset o [C new]\n\
             if {[info object class $o] eq \"::C\"} {puts yes}\n",
            "K",
        ),
        (
            "oo::class create |C {method m {} {set c [self class]; if {$c eq \"::C\"} {puts own}}}\n",
            "K",
        ),
        (
            "oo::class create C {method |work {} {if {[self method] eq \"work\"} {puts own}}}\n[C new] work\n",
            "wait",
        ),
        (
            "oo::class create C {method |work {} {puts [string equal [self method] work]}}\n[C new] work\n",
            "wait",
        ),
    ] {
        refused(program, new_name, "can compare");
    }
    changes(
        "oo::class create C {method |work x {puts [self method]; if {$x eq \"~work\"} {puts same}}}\n\
         [C new] work go\n",
        "work",
        "wait",
    );
}

#[test]
fn an_export_behind_the_first_call() {
    let program = "oo::class create C {method |work {} {}}\nset o [C new]\n$o work\n\
                   oo::define C {unexport work; export work}\n[C new] work\n";
    refused(program, "Wait", "line 3");
    let program = "oo::class create C {method |work {} {}}\nproc cb o {$o work}\ncb [C new]\n\
                   oo::define C {unexport work; export work}\n[C new] work\n";
    refused(program, "Wait", "line 2");
    let program = "oo::class create C {method |work {} {}}\n\
                   puts [llength [info class methods C]]\n\
                   oo::define C {unexport work; export work}\n[C new] work\n";
    refused(program, "Wait", "line 4");
    let program = "oo::class create C {}\noo::define C {method |work {} {}; export work}\n\
                   proc cb o {$o work}\ncb [C new]\n[C new] work\n";
    changes(program, "work", "Wait");
}

#[test]
fn a_variable_in_a_method_body_on_one_line() {
    let class = "oo::class create C {\n variable |cnt\n constructor args {set cnt 3}\n}\n";
    let late = "oo::define C method late {} {upvar 0 cnt al; incr al; puts $cnt}\n[C new] late\n";
    refused(&format!("{class}{late}"), "fresh", "line 5");
}

#[test]
fn a_computed_call_on_a_variable_that_gets_an_object_twice() {
    let program = "oo::class create C {method |work {} {puts w}}\n\
                   oo::class create E {method go {} {puts e}}\n\
                   set o [C new]\nforeach m {work} {$o $m}\nset o [E new]\n$o go\n";
    refused(program, "wait", "line 4");
    let program = "oo::class create C {method |work {} {puts w}}\n\
                   oo::class create E {method ~work {} {puts e}}\n\
                   set o [E new]\nforeach m {~work} {$o $m}\n[C new] work\n";
    changes(program, "work", "wait");
}

#[test]
fn a_length_of_the_running_methods_name() {
    let program = "oo::class create C {\n method |sum {} {puts [string length [self method]]}\n\
                   method go {} {puts [self method]}\n}\n[C new] sum\n[C new] go\n";
    refused(program, "total", "line 2");
    let program = "oo::class create C {\n method sum {} {puts [string length [self method]]}\n\
                   method |go {} {set m [self method]; puts $m}\n}\n[C new] sum\n[C new] go\n";
    changes(program, "go", "run");
    let program = "oo::class create C {\n method |go {} {set m [self method]\nputs [string length $m]}\n}\n[C new] go\n";
    refused(program, "run", "line 3");

    let program = "oo::class create |A {\n method go {} {puts a}\n}\noo::class create B {\n\
                   method go {} {puts [string length [self class]]}\n}\n[A new] go\n[B new] go\n";
    changes(program, "A", "Other");
    let program = "oo::class create A {\n method go {} {puts a}\n}\noo::class create |B {\n\
                   method go {} {puts [string length [self class]]}\n}\n[A new] go\n[B new] go\n";
    refused(program, "Other", "line 5");
    let program = "oo::class create C {\n variable |count\n\
                   method go {} {set count 1; puts [string length [self method]]$count}\n}\n[C new] go\n";
    changes(program, "count", "n");
}

const TWO_CLASSES: &str = "oo::class create A {method ~go {} {puts a}; method sum {} {puts s}}\n\
                           oo::class create B {method |go {} {puts b}}\n";

#[test]
fn a_procedure_or_method_that_is_defined_twice() {
    let program = "proc cb {o} {$o go}\ncb [B new]\nset o [A new]\n\
                   proc cb {o} {$o sum}\ncb [A new]\n";
    refused(&format!("{TWO_CLASSES}{program}"), "run", "line 3");
    let program =
        "proc cb {o} {$o go}\nrename cb cc\nproc cb {o} {$o sum}\ncb [A new]\ncc [B new]\n";
    refused(&format!("{TWO_CLASSES}{program}"), "run", "line 3");
    let program = "oo::class create C {method f {o} {$o go}}\nset o [A new]\n[C new] f [B new]\n\
                   oo::define C method f {o} {$o sum}\n[C new] f $o\n";
    refused(&format!("{TWO_CLASSES}{program}"), "run", "line 3");
    let program = "proc mk {} {return [B new]}\nset o [mk]\n$o go\n\
                   proc mk {} {return [A new]}\nset p [mk]\n$p sum\n";
    refused(
        &format!("{TWO_CLASSES}{program}"),
        "run",
        "class is not tracked",
    );
}

#[test]
fn a_procedure_that_gets_another_name() {
    let program = "proc cb {o} {$o go}\ncb [A new]\nrename cb cc\ncc [B new]\n";
    refused(&format!("{TWO_CLASSES}{program}"), "run", "line 3");
    let program = "proc cb {o} {$o ~go}\ncb [A new]\n[B new] go\n";
    changes(&format!("{TWO_CLASSES}{program}"), "go", "run");
}

#[test]
fn a_class_variable_of_the_same_name_in_two_classes() {
    let program = "oo::class create A {\n initialise {variable |stat 7}\n\
                   method get {} {classvariable stat; puts $stat}\n}\n\
                   oo::class create B {\n initialise {variable ~stat 7}\n\
                   method get {} {classvariable ~stat; puts $~stat}\n}\n[A new] get\n[B new] get\n";
    changes(program, "stat", "count");
    let program = "oo::class create A {\n method set {} {variable |count; set count 1}\n\
                   method get {} {variable count; puts $count}\n}\n\
                   oo::class create B {\n method set {} {variable ~count; set ~count 1}\n}\n\
                   [A new] set\n[B new] set\n";
    changes(program, "count", "total");
}

#[test]
fn a_class_variable_beside_a_global_one_of_its_name() {
    // `V` is the variable of the class.
    let class = "oo::class create C {\n variable V\n constructor {} {set V 1}\n \
                 method go {} {incr V; return $V}\n}\n";
    for outside in [
        "set n G\nputs [[C new] go]\n",
        "for {set n 0} {$n < 2} {incr n} {puts [[C new] go]}\n",
        "foreach n {1 2} {puts [[C new] go]}\n",
        "proc p {} {global n; puts $n}\nset n 1\np\nputs [[C new] go]\n",
        "set n G\n",
        "set wait G\nputs [[C new] go]\n",
    ] {
        let program = format!("{class}{outside}");
        let expected = program.replace('V', "wait");
        for start in ["variable V", "set V", "incr V", "$V"] {
            let marked = start.replace('V', "|n");
            let source = program.replacen(start, &marked, 1).replace('V', "n");
            assert_eq!(renamed(&source, "wait").as_deref(), Ok(expected.as_str()));
        }
    }
    let taken = class.replacen("variable V", "variable |n", 1);
    let taken = taken
        .replace("incr V;", "set wait 2; incr V;")
        .replace('V', "n");
    refused(&format!("{taken}puts [[C new] go]\n"), "wait", "line 4");
}

/// `K new` and `S new` make another object before the rename than after it.
#[test]
fn a_class_name_that_goes_to_another_class() {
    let start = "oo::class create A {method |go {} {puts a}}\noo::class create K {superclass A}\n\
                 oo::class create B {method go {} {puts b}}\nproc run {o} {$o go}\n";
    for moves in [
        "rename K S\noo::class create K {superclass S}\nrun [K new]\n",
        "proc swap {} {rename K S; rename B K}\nswap\nrun [K new]\n",
    ] {
        refused(&format!("{start}{moves}"), "run", "line 5");
    }
    for moves in [
        "if {[info exists x]} {rename K S} else {rename B S}\n",
        "set n S\nrename K $n\n",
    ] {
        let program = format!("{start}{moves}run [S new]\n");
        refused(&program, "run", "class is not tracked");
    }
    let one = "oo::class create K {method |go {} {puts k}}\nrename K S\n[S new] go\n";
    changes(one, "go", "run");
}

/// Two classes with one last name part are told apart by their namespaces.
#[test]
fn a_moved_class_beside_one_of_another_namespace() {
    let start = "oo::class create K {method ~go {} {puts g}}\nnamespace eval other {\n\
                 oo::class create K {method |go {} {puts o}}\n";
    let program = format!("{start}[K new] go\n}}\nrename ::other::K ::other::S\n");
    changes(&program, "go", "run");
    changes(
        &format!("{program}namespace eval other {{[S new] go}}\n"),
        "go",
        "run",
    );
    let either = format!("{start}rename K S\n}}\n");
    refused(&either, "run", "line 4");
    let called = format!(
        "{start}proc run {{}} {{[K new] go}}\n}}\nother::run\n\
         rename ::other::K ::other::S\nother::run\n"
    );
    refused(&called, "run", "line 7");
}

#[test]
fn a_plain_name_after_its_class_went_away_is_the_global_class() {
    let classes = |global: &str, other: &str| {
        format!(
            "oo::class create K {{method {global} {{}} {{puts g}}}}\nnamespace eval other {{\n\
             oo::class create K {{method {other} {{}} {{puts o}}}}\n}}\n"
        )
    };
    let (of_global, of_other) = (classes("|go", "~go"), classes("~go", "|go"));
    for change in [
        "rename ::other::K ::other::S",
        "rename ::other::K {}",
        "::other::K destroy",
    ] {
        for call in ["[K new] go", "K create o\no go"] {
            let program = format!("{of_global}{change}\nnamespace eval other {{{call}}}\n");
            refused(&program, "run", "line 5");
        }
        let after = format!("{of_other}{change}\nnamespace eval other {{[K new] ~go}}\n");
        changes(&after, "go", "run");
        let before = format!("{of_other}namespace eval other {{[K new] go}}\n{change}\n");
        changes(&before, "go", "run");
        let again = "foreach i {1 2} {\nnamespace eval other {[K new] go}";
        for start in [&of_global, &of_other] {
            refused(&format!("{start}{again}\n{change}\n}}\n"), "run", "line 7");
        }
    }
    let path = "namespace eval p {oo::class create Q {method |go {} {puts q}}}\n\
                rename ::other::K {}\nrename ::p::Q ::p::K\n\
                namespace eval other {namespace path ::p; set o [K new]; $o go}\n";
    refused(&format!("{}{path}", classes("~go", "~go")), "run", "line 6");
}

#[test]
fn a_call_on_the_class_of_an_object() {
    let program = "oo::class create A {}\noo::objdefine A method |go {} {puts a}\n\
                   oo::class create B {}\noo::objdefine B method ~go {} {puts b}\n\
                   set o [A new]\n";
    changes(
        &format!("{program}[info object class $o] go\n"),
        "go",
        "run",
    );
    for change in ["class B", "{class B}", "class $c"] {
        let change = format!("set c B\noo::objdefine $o {change}\n");
        let program = format!("{program}{change}[info object class $o] go\n");
        refused(&program, "run", "line 8");
    }
}

/// The check looks at every class that declares the variable, whichever of
/// them the class table yields first.
#[test]
fn a_name_that_a_sister_class_uses_is_always_seen() {
    let program = "oo::class create Alpha {\n    variable cnt\n}\n\
                   oo::class create Beta {\n    superclass Alpha\n    variable cnt\n}\n\
                   oo::class create Gamma {\n    superclass Alpha\n    variable |cnt\n    \
                   constructor {} {set cnt 3}\n    \
                   method sum {} {dict set tab k 1; puts [dict get $tab k]}\n}\n\
                   [Gamma new] sum\n";
    for _ in 0..24 {
        refused(program, "tab", "already has the name");
    }
}

#[test]
fn a_class_that_a_helper_defines_further() {
    let class = "oo::class create |C {method q {} {}}\n";
    for (helper, call) in [
        (
            "proc add {cls n} {oo::define $cls method $n {} {return a}}",
            "add C foo",
        ),
        (
            "proc add {cls} {oo::define $cls {method foo {} {return a}}}",
            "add C",
        ),
        (
            "proc add {cls body} {oo::define $cls $body}",
            "add C {method foo {} {return a}}",
        ),
        (
            "proc add {cls} {oo::objdefine $cls method foo {} {return a}}",
            "add C",
        ),
    ] {
        refused(&format!("{helper}\n{class}{call}\n"), "D", "main.tcl");
    }
    changes(
        "oo::class create D {}\nproc add {cls} {oo::define $cls method foo {} {return a}}\noo::class create |C {method q {} {}}\nadd D\nputs ~C\n[C new] q\n",
        "C",
        "Fresh",
    );
}

#[test]
fn a_global_variable_that_a_class_body_reads() {
    for body in [
        "if {$::flag} {method a {} {}}",
        "if {$flag} {method a {} {}}",
        "set ::flag 2",
        "superclass $::flag",
        "eval $::flag",
    ] {
        for class in ["oo::class create C", "oo::class create C\noo::define C"] {
            refused(
                &format!("set |flag 1\n{class} {{{body}}}\n"),
                "fresh",
                "(main.tcl, line ",
            );
        }
    }
    changes(
        "set |flag 1\noo::class create C {method flag {} {return $::flag}; export flag}\nputs $flag\n"
            .replace("method flag", "method ~flag")
            .replace("export flag", "export ~flag")
            .as_str(),
        "flag",
        "fresh",
    );
}

#[test]
fn a_method_that_a_class_object_gets_from_a_mixin() {
    let mixin = "oo::class create S {method |inst {} {return x}}\n";
    for class in [
        "oo::class create C {self mixin S}\nputs [C inst]",
        "oo::class create C {self {mixin S}}\nputs [C inst]",
        "oo::class create C\noo::define C self mixin S\nputs [C inst]",
        "oo::class create C\noo::objdefine C mixin S\nputs [C inst]",
        "oo::class create C\nproc add {c m} {oo::objdefine $c mixin $m}\nadd C S\nputs [C inst]",
        "oo::class create C {self mixin S; self method go {} {my inst}}\nputs [C go]",
    ] {
        refused(&format!("{mixin}{class}\n"), "fresh", "main.tcl");
    }
    changes(
        "oo::class create S {method |inst {} {return x}}\noo::class create C {self method ~inst {} {return y}}\nputs [C ~inst][[S new] inst]\n",
        "inst",
        "fresh",
    );
}

#[test]
fn an_instance_variable_in_the_namespace_of_an_object() {
    let class =
        "oo::class create C {variable |count; constructor {} {set count 1}}\nset o [C new]\n";
    for write in [
        "namespace eval [info object namespace $o] {variable count 3}",
        "namespace eval [info object namespace $o] {set count 3}",
        "set n [info object namespace $o]\nnamespace eval $n {variable count 3}",
        "namespace upvar [info object namespace $o] count y\nset y 3",
    ] {
        refused(&format!("{class}{write}\n"), "fresh", "main.tcl");
    }
    changes(
        "oo::class create C {variable |count; constructor {} {set count 1}}\nC new\nnamespace eval ::other {variable ~count 3}\n",
        "count",
        "fresh",
    );
}

#[test]
fn a_variable_of_one_object_that_a_method_of_its_class_links() {
    for method in [
        "method get {} {my variable count; return $count}",
        "method get {} {set [my varname count]}",
        "variable count; method get {} {return $count}",
    ] {
        refused(
            &format!(
                "oo::class create C {{{method}}}\nset o [C new]\noo::objdefine $o {{variable |count; method put v {{set count $v}}}}\n"
            ),
            "fresh",
            "line 1",
        );
    }
    changes(
        "oo::class create C {method get {} {set ~count 1; return $~count}}\nset o [C new]\noo::objdefine $o {variable |count; method put v {set count $v}}\n",
        "count",
        "fresh",
    );
}

#[test]
fn a_method_name_that_an_unknown_method_compares() {
    let target = "oo::class create T {method |hi {} {return hi}}\n".replacen("hi}", "~hi}", 1);
    for test in ["$m in {hi}", "$m eq \"hi\"", "[lsearch {hi ho} $m] >= 0"] {
        refused(
            &format!(
                "{target}oo::class create P {{variable t; constructor o {{set t $o}}; method unknown {{m args}} {{if {{{test}}} {{return [$t $m]}}; next $m}}}}\nputs [[P new [T new]] hi]\n"
            ),
            "fresh",
            "main.tcl",
        );
    }
}

#[test]
fn a_procedure_in_the_namespace_of_an_object() {
    for define in [
        "proc |size x {return 1}",
        "namespace eval [self namespace] {proc |size x {return 1}}",
    ] {
        refused(
            &format!(
                "oo::class create C {{constructor {{}} {{{define}}}; method g {{}} {{return [size {{a b}}]}}}}\nputs [[C new] g]\n"
            ),
            "fresh",
            "line 1",
        );
    }
}

#[test]
fn a_value_in_another_frame_is_no_text_with_the_name() {
    changes(
        "namespace eval a {variable |field 1}\nproc run {ns body} {namespace eval $ns $body}\nproc go {~field} {run b $~field}\ngo {set w 1}\n",
        "field",
        "fresh",
    );
    refused(
        "namespace eval a {variable |field 1}\nproc run {ns body} {namespace eval $ns $body}\nrun a {puts $field}\n",
        "fresh",
        "line 3",
    );
}

const KID: &str =
    "oo::class create Kid {method |speak {} {return kid}}\nproc make {} {return [Kid new]}\n";

#[test]
fn a_method_whose_name_is_put_together() {
    for call in [
        "set m sp; append m eak\n[make] $m\n",
        "set m sp; append m eak\nforeach o [list [make]] {$o $m}\n",
        "set m eak\n[make] [format %s%s sp $m]\n",
    ] {
        refused(&format!("{KID}{call}"), "fresh", "line");
    }
    changes(
        &format!(
            "{KID}oo::class create X {{method ab {{}} {{return x}}}}\nset m a; append m b\n[X new] $m\n"
        ),
        "speak",
        "fresh",
    );
    changes(
        &format!("{KID}foreach m {{destroy}} {{[make] $m}}\n"),
        "speak",
        "fresh",
    );
}

#[test]
fn a_method_name_that_is_written_with_a_backslash() {
    refused(
        &format!("{KID}set pet [make]\n$pet spe\\x61k\n"),
        "fresh",
        "line 4",
    );
}

#[test]
fn a_method_that_a_channel_calls() {
    let class = "oo::class create H {\n method initialize {c m} {return {initialize finalize watch write}}\n method |finalize {c} {}\n method watch {c e} {}\n method write {c d} {string length $d}\n}\n";
    for make in [
        "chan create write [H new]\n",
        "set h [H new]\nchan create write $h\n",
        "H create h\nchan create write h\n",
        "chan push stdout [H new]\n",
    ] {
        refused(&format!("{class}{make}"), "fresh", "line");
    }
    let other = format!(
        "{}oo::class create Q {{method |write x {{return q$x}}}}\nchan create write [H new]\n[Q new] write 1\n",
        class.replace('|', "")
    );
    let after = renamed(&other, "fresh").expect("no refusal");
    assert!(
        after.ends_with("chan create write [H new]\n[Q new] fresh 1\n"),
        "{after}"
    );
}

#[test]
fn a_method_that_a_procedure_defines_for_the_class_it_is_given() {
    for program in [
        "proc acc c {oo::define $c method |m {} {return new}}\noo::class create C {method m {} {return old}}\nacc C\n[C new] m\n",
        "proc acc c {oo::define $c method m {} {return new}}\noo::class create C {method |m {} {return old}}\nacc C\n[C new] m\n",
    ] {
        refused(program, "fresh", "line");
    }
}

#[test]
fn a_class_method_of_an_object_that_is_made_again() {
    refused(
        "oo::class create A {self method |sum {} {return a}}\noo::class create B {self method sum {} {return b}}\nset o [A create ::ob]; $o destroy; B create $o\n[info object class $o] sum\n",
        "fresh",
        "line 4",
    );
}

#[test]
fn an_alias_of_one_class_or_another() {
    let classes = "oo::class create A {method |sum {} {return a}}\noo::class create B {method sum {} {return b}}\n";
    refused(
        &format!(
            "{classes}if {{$x}} {{interp alias {{}} S {{}} B}} else {{interp alias {{}} S {{}} A}}\n[S new] sum\n"
        ),
        "fresh",
        "line 3",
    );
    for other in [
        "oo::class create S {method sum {} {return s}}",
        "rename B S",
    ] {
        refused(
            &format!(
                "{classes}if {{$x}} {{{other}}} else {{interp alias {{}} S {{}} A}}\n[S new] sum\n"
            ),
            "fresh",
            "line 3",
        );
    }
    // In this order, the alias always replaces the class.
    changes(
        "oo::class create A {method ~sum {} {return a}}\noo::class create B {method |sum {} {return b}}\ninterp alias {} B {} A\n[B new] ~sum\n",
        "sum",
        "fresh",
    );
}

#[test]
fn a_new_name_whose_existence_a_method_asks_for() {
    for asks in [
        "info exists tab",
        "catch {set tab}",
        "catch {puts $tab}",
        "if {$tab} {}",
    ] {
        refused(
            &format!(
                "oo::class create A {{\n variable |cnt\n constructor {{}} {{set cnt 3}}\n method sum {{}} {{{asks}; puts $cnt}}\n}}\n"
            ),
            "tab",
            "line 4",
        );
    }
}

#[test]
fn a_rename_names_each_class_of_the_family() {
    let source = "oo::class create A {method sum {} {}}\noo::class create B {superclass A; method sum {} {}}\n";
    let edit = |line: u32, start_character: u32| LspRange {
        start_line: line,
        start_character,
        end_line: line,
        end_character: start_character + 3,
    };
    for _ in 0..8 {
        let analysis = Analyser::new().analyse(source, "tcl9.0").clone();
        let document = RenamedDocument {
            uri: "file:///main.tcl",
            source,
            dialect: tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            analysis: &analysis,
            edits: vec![edit(0, 28), edit(1, 42)],
        };
        let renamed = rename_check::renamed(&[document], "fresh").expect("a method");
        assert_eq!(
            (renamed.name.as_str(), renamed.named_by),
            ("sum", vec!["A".to_owned(), "B".to_owned()])
        );
    }
}

#[test]
fn a_class_beside_a_look_for_other_commands() {
    let class = "oo::class create |Kid {method m {} {return m}}\n[Kid new] m\n";
    for other in [
        "proc go {} {string length [namespace which other]}",
        "puts [string length [info commands ::_*]]",
    ] {
        changes(&format!("{class}{other}\n"), "Kid", "Fresh");
    }
    for own in [
        "puts [string length [namespace which Kid]]",
        "puts [string length [info commands ::K*]]",
        "puts [string length [info commands {::[JKL]id}]]",
        "puts [string length [info commands $pattern]]",
        // Finds the new name.
        "puts [string length [info commands ::F*]]",
    ] {
        refused(
            &format!("{class}{own}\n"),
            "Fresh",
            "characters of the name",
        );
    }
    let escaped = "puts [string length [info commands \\x4bid]]";
    refused(&format!("{class}{escaped}\n"), "Fresh", "a backslash");
}

#[test]
fn a_method_name_put_together_in_the_call() {
    let class = "oo::class create C {method |speak {} {return s}; method go m {my go2 $m}}\nproc make {} {C new}\nset o [make]\n";
    for call in [
        "[make] sp$m",
        "[make] \"${m}eak\"",
        "$o sp$m",
        "[C new] sp$m",
    ] {
        refused(&format!("{class}{call}\n"), "fresh", "line 4");
    }
    for call in ["[make] on_$m", "set t sp$m"] {
        changes(&format!("{class}{call}\n"), "speak", "fresh");
    }
}

#[test]
fn a_class_that_a_method_finds_by_its_own_name() {
    let class = "oo::class create |speak {method hi {} {return hi}}\n";
    let methods = [
        "method speak {{a 1}} {[[self method] new] hi}; method go {} {my speak 2}",
        "method speak {} {[[lindex [info level 0] 1] new] hi}",
        "method speak {} {}; method f args {set c [lindex [self target] 1]; $c new}; filter f",
        "method unknown {c args} {[$c new] hi}; method go {} {my speak}",
        "forward speak mk speak",
    ];
    for members in methods {
        let program = format!("{class}oo::class create C {{{members}}}\n");
        refused(&program, "fresh", "line 2");
    }
    let harmless =
        "oo::class create C {method speak {} {return [self method]}; method go {} {my speak}}\n";
    assert!(renamed(&format!("{class}{harmless}"), "fresh").is_ok());
}

#[test]
fn a_method_whose_own_name_is_used_as_a_class() {
    let refusal_of = |body: &str| {
        let source = format!(
            "oo::class create speak {{}}\noo::class create C {{\nmethod speak {{}} {{{body}}}\n}}\n"
        );
        let documents = [RenamedDocument {
            uri: "file:///main.tcl",
            source: &source,
            dialect: tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
            analysis: &Analyser::new().analyse(&source, "tcl9.0").clone(),
            edits: vec![LspRange {
                start_line: 2,
                start_character: 7,
                end_line: 2,
                end_character: 12,
            }],
        }];
        refusal(&documents, "fresh").map(|refusal| refusal.reason)
    };
    for body in ["[self method] new", "set c [self method]; $c new"] {
        let reason = refusal_of(body).expect(body);
        assert!(reason.contains("main.tcl, line 3"), "{reason}");
    }
    assert_eq!(refusal_of("return [self method]"), None);
}

#[test]
fn a_channel_that_a_value_makes() {
    let class = "oo::class create H {method |initialize {c m} {return {initialize finalize watch write}}; method finalize c {}; method watch {c e} {}; method write {c d} {}}\n";
    for call in [
        "set cc {chan create write}; {*}$cc [H new]",
        "set cc [list chan create write [H new]]; {*}$cc",
        "interp alias {} mkc {} chan create; mkc write [H new]",
        "chan $sub write [H new]",
    ] {
        refused(&format!("{class}{call}\n"), "fresh", "channel");
    }
    for call in ["set cc {list a}; {*}$cc [H new]", "chan close stdin"] {
        assert!(
            renamed(&format!("{class}{call}\n"), "fresh").is_ok(),
            "{call}"
        );
    }
}

#[test]
fn a_class_that_takes_the_name_of_an_alias_in_a_branch() {
    let classes = "oo::class create A {method |sum {} {return a}}\noo::class create B {method sum {} {return b}}\ninterp alias {} S {} A\n";
    for branch in [
        "if {$x} {rename B S}",
        "proc swap {} {rename S {}; rename B S}\nif {$x} swap",
    ] {
        refused(
            &format!("{classes}{branch}\n[S new] sum\n"),
            "fresh",
            "line 3",
        );
    }
}

#[test]
fn an_instance_variable_that_a_method_lists_by_a_pattern() {
    let program = |call: &str| {
        format!(
            "oo::class create C {{\n variable |cnt\n constructor {{}} {{set cnt 1}}\n method ls {{}} {{{call}}}\n}}\n"
        )
    };
    for call in [
        "info vars t*",
        "info vars c*",
        "info object vars [self] t*",
        "namespace eval [self namespace] {info vars t*}",
    ] {
        refused(&program(call), "tab", "line 4");
    }
    for call in ["info vars q*", "info vars"] {
        assert!(renamed(&program(call), "tab").is_ok(), "{call}");
    }
}

#[test]
fn a_member_name_that_the_program_joins_with_another_text() {
    let program = |body: &str, call: &str| {
        format!(
            "oo::class create C {{\n variable |tab\n constructor {{}} {{set tab 1}}\n method ls {{}} {{{body}}}\n}}\nset o [C new]\n{call}\n"
        )
    };
    for body in [
        "info vars t*",
        "info vars",
        "eval {info vars t*}",
        "set p t*; info vars $p",
        "info object vars [self] t*",
        "info class variables C",
        "namespace eval [self namespace] {info vars t*}",
    ] {
        refused(&program(body, "puts [$o ls][pwd]"), "tzz", "line 7");
        assert!(
            renamed(&program(body, "puts [$o ls]"), "tzz").is_ok(),
            "{body}"
        );
    }
    let body = "info object class [self]";
    assert!(renamed(&program(body, "puts [$o ls][pwd]"), "tzz").is_ok());

    let program = |result: &str| {
        format!(
            "oo::class create C {{method |speak {{}} {{return {result}}}}}\nputs [[C new] speak]\n"
        )
    };
    refused(&program("x[self method]"), "fresh", "line 1");
    assert!(renamed(&program("x-[self method]"), "fresh").is_ok());
}

/// A class can have one name twice: for its instances, and for itself (#3787).
#[test]
fn a_definition_word_acts_on_one_side_of_the_class() {
    let dog = "oo::class create Dog {method |old {} {puts i}; self method ~old {} {puts c}}\n";
    for word in [
        "self renamemethod ~old other",
        "self {renamemethod ~old other}",
        "{self {renamemethod ~old other}}",
        "self deletemethod ~old",
        "self unexport ~old",
        "self forward other my ~old",
        "unexport old",
        "forward other my old",
    ] {
        let program = format!("{dog}oo::define Dog {word}\n[Dog new] other\n");
        changes(&program, "old", "fresh");
    }
    let dog = "oo::class create Dog {method ~old {} {puts i}; self method |old {} {puts c}}\n";
    for word in [
        "self unexport old",
        "self {unexport old}",
        "self forward other my old",
        "unexport ~old",
        "deletemethod ~old",
        "forward other my ~old",
    ] {
        changes(&format!("{dog}oo::define Dog {word}\n"), "old", "fresh");
    }
}

#[test]
fn a_definition_word_of_a_subclass_acts_on_one_side() {
    for program in [
        "oo::class create A {method |old {} {puts a}; self method ~old {} {puts s}}\noo::class create B {superclass A; export old; self method ~old {} {puts b}; self export ~old}\n",
        "oo::class create A {classmethod |old {} {puts c}}\noo::class create B {superclass A; self export old}\nB old\n",
    ] {
        changes(program, "old", "fresh");
    }
}

/// The second file doesn't say on which side the class has the method.
#[test]
fn an_edit_of_the_other_side_in_another_file_is_refused() {
    let verdict = |declaration: &str, word: &str| {
        let class = format!("oo::class create Dog {{\n{declaration} {{}} {{puts c}}\n}}\n");
        let extension = format!("oo::define Dog {word}\n");
        let dialect =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let analyse = |source: &str| Analyser::new().analyse(source, "tcl9.0").clone();
        let analyses = [analyse(&class), analyse(&extension)];
        let edit = |source: &str, line| {
            let text = source.lines().nth(line).unwrap();
            let start_character = u32::try_from(text.find("old").unwrap()).unwrap();
            let line = u32::try_from(line).unwrap();
            vec![tcl_lsp_core::definition::LspRange {
                start_line: line,
                start_character,
                end_line: line,
                end_character: start_character + 3,
            }]
        };
        let documents = [
            RenamedDocument {
                uri: "file:///dog.tcl",
                source: &class,
                dialect,
                analysis: &analyses[0],
                edits: edit(&class, 1),
            },
            RenamedDocument {
                uri: "file:///main.tcl",
                source: &extension,
                dialect,
                analysis: &analyses[1],
                edits: edit(&extension, 0),
            },
        ];
        refusal(&documents, "fresh").map(|refusal| refusal.reason)
    };
    for word in ["unexport old", "deletemethod old", "forward other my old"] {
        assert!(
            verdict("self method old", word)
                .is_some_and(|reason| reason.contains("names the other one")),
            "{word}"
        );
        assert_eq!(verdict("classmethod old", word), None, "{word}");
        assert_eq!(verdict("method old", word), None, "{word}");
        let on_class = format!("self {word}");
        assert_eq!(verdict("self method old", &on_class), None, "{word}");
        assert_eq!(verdict("classmethod old", &on_class), None, "{word}");
    }
}

/// An instance method of `M` is a method of the classes that `M` makes
/// (#3828): with `self unexport old` left behind, `C fresh` runs.
#[test]
fn a_class_word_names_the_method_of_the_class_that_makes_it() {
    let meta = "oo::class create M {superclass oo::class; method |old {} {puts m}}\n";
    for made in [
        "M create C {self unexport old}\n",
        "M create C {self {unexport old}}\n",
        "M create C {}\noo::define C self unexport old\n",
        "M create C {self forward other my old}\nC other\n",
        "M create C {method ~old {} {puts i}; unexport ~old; self unexport old}\n",
        "oo::class create N {superclass M}\nN create C {self unexport old}\n",
        "M create C {self method ~old {} {puts c}; self unexport ~old}\n",
        "M create C {self method ~old {} {puts c}; self renamemethod ~old other}\n",
        "M create C {self method ~old {} {puts c}; self deletemethod ~old}\n",
    ] {
        changes(&format!("{meta}{made}"), "old", "fresh");
    }
    refused(
        "oo::class create M {method |old {} {puts m}}\noo::class create C {self mixin M; self forward other my old}\n",
        "fresh",
        "main.tcl, line 2",
    );
}

/// A file that makes a class by a class of classes of another file doesn't
/// tell that its body is a class definition (#3828).
#[test]
fn a_class_made_through_a_class_of_another_file_is_refused() {
    let library = "oo::class create M {superclass oo::class; method old {} {puts m}}\n\
                   oo::class create B {method old {} {puts b}}\n";
    let verdict = |renamed_class: &str, main: &str| {
        let dialect =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
        let analyse = |source: &str| Analyser::new().analyse(source, "tcl9.0").clone();
        let main = format!("oo::class create N {{superclass M}}\n{main}\n");
        let analyses = [analyse(library), analyse(&main)];
        let line = library
            .lines()
            .position(|line| line.contains(renamed_class))
            .unwrap();
        let start = library.lines().nth(line).unwrap().find("old").unwrap();
        let (line, start) = (u32::try_from(line).unwrap(), u32::try_from(start).unwrap());
        let edit = tcl_lsp_core::definition::LspRange {
            start_line: line,
            start_character: start,
            end_line: line,
            end_character: start + 3,
        };
        let document = |uri, source, analysis, edits| RenamedDocument {
            uri,
            source,
            dialect,
            analysis,
            edits,
        };
        let documents = [
            document("file:///lib.tcl", library, &analyses[0], vec![edit]),
            document("file:///main.tcl", main.as_str(), &analyses[1], Vec::new()),
        ];
        refusal(&documents, "fresh").map(|refusal| refusal.reason)
    };
    for body in [
        "self unexport old",
        "self {unexport old}",
        "self forward other my old",
        "self method other {} {my old}",
    ] {
        let main = format!("N create C {{{body}}}");
        assert!(verdict("create M", &main).is_some(), "{body}");
        assert_eq!(verdict("create B", &main), None, "{body}");
    }
    let later = "N create C {}\noo::define C self unexport old";
    assert!(verdict("create M", later).is_some());
    assert_eq!(verdict("create B", later), None);

    let of_b = "N create C {superclass B; export old}";
    assert!(verdict("create B", of_b).is_some());

    let its_own = "N create C {method old {} {puts c}}";
    assert_eq!(verdict("create M", its_own), None);
    assert_eq!(verdict("create B", its_own), None);
}

/// A class that `M` makes runs the instance methods of `M` in its own code
/// too, and `new` makes a class as well (#3865).
#[test]
fn a_use_in_the_code_of_a_made_class_is_refused() {
    let meta = "oo::class create M {superclass oo::class; method |old {} {puts m}}\n\
                oo::class create B {method ~old {} {puts b}}\n";
    for made in [
        "M create C {self method other {} {my old}}\n",
        "M create C {self {method other {} {my old}}}\n",
        "M create C {}\noo::define C self method other {} {my old}\n",
        "M create C {self method old {} {next}}\n",
        "M create C {self method old {} {puts [next]}}\n",
        "M create C {}\noo::objdefine C method old {} {next}\n",
        "oo::class create N {superclass M}\nN create C {self method old {} {next}}\n",
        "M new {self unexport old}\n",
        "set c [M new {self method other {} {my old}}]\n",
    ] {
        refused(&format!("{meta}{made}"), "fresh", "");
    }
    for made in [
        "M create C {}\noo::objdefine C method other {} {my old}\n",
        "M create C {self method other {} {my ~old}; self method ~old {} {puts c}}\n",
        "M create C {method other {} {my ~old}; method ~old {} {puts c}}\n",
        "M create C {superclass B; method other {} {my ~old}}\n",
        "M create C {superclass B; method ~old {} {next}}\n",
        "M create C {self method ~old {} {puts c}}\n",
        "M new {method ~old {} {puts c}}\n",
        "oo::class create C {self method ~old {} {puts c}; self method other {} {my ~old}}\n",
    ] {
        changes(&format!("{meta}{made}"), "old", "fresh");
    }
}

/// The class's own method answers the calls that `M` makes on itself, so
/// without the old name there, `M`'s own method runs.
#[test]
fn a_method_of_a_made_class_that_answers_a_renamed_call_is_refused() {
    for uses in ["method go {} {my old}", "forward go my old"] {
        let meta =
            format!("oo::class create M {{superclass oo::class; method |old {{}} {{}}; {uses}}}\n");
        for made in [
            "M create C {self method old {} {puts own}}\n",
            "M create C {}\noo::objdefine C method old {} {puts own}\n",
            "oo::class create N {superclass M}\nN create C {self method old {} {puts own}}\n",
        ] {
            refused(&format!("{meta}{made}"), "fresh", "");
        }
        let of_instances = "M create C {method ~old {} {puts own}}\n";
        changes(&format!("{meta}{of_instances}"), "old", "fresh");
    }
}
