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

//! Rename of the members of `TclOO` classes: every word that names the member
//! changes, or the rename is refused (#3617). Each result was run in tclsh
//! 8.6.18 and 9.0.4.
//!
//! In every program `|` marks the cursor.

use tcl_compiler::analyser::Analyser;
use tcl_lsp_core::rename::rename_with_diagnosis;
use tcl_registry::CommandRegistry;

/// The program after its symbol at `|` is renamed to `fresh`, or why not.
fn renamed(program: &str) -> Result<String, String> {
    let offset = program.find('|').expect("a cursor");
    let source = program.replacen('|', "", 1);
    let before = &source[..offset];
    let line = u32::try_from(before.matches('\n').count()).unwrap();
    let character = u32::try_from(before.len() - before.rfind('\n').map_or(0, |i| i + 1)).unwrap();
    let mut analyser = Analyser::new();
    let analysis = analyser.analyse(&source, "tcl9.0").clone();
    let registry = CommandRegistry::build_default();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let mut edits = rename_with_diagnosis(
        &source,
        profile,
        line,
        character,
        "fresh",
        &analysis,
        Some(&registry),
    )
    .map_err(|refusal| refusal.reason)?;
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

/// `#name#` in `program` marks each word that must change.
#[track_caller]
fn changes(program: &str) {
    let mut parts = program.split('#');
    let mut source = parts.next().unwrap().to_owned();
    let mut expected = source.clone();
    let mut marked = true;
    let mut first = true;
    for part in parts {
        if marked {
            if first {
                source.push('|');
                first = false;
            }
            source.push_str(part);
            expected.push_str("fresh");
        } else {
            source.push_str(part);
            expected.push_str(part);
        }
        marked = !marked;
    }
    assert_eq!(
        renamed(&source).as_deref(),
        Ok(expected.as_str()),
        "{source}"
    );
}

#[track_caller]
fn refused(program: &str) {
    let result = renamed(program);
    assert!(result.is_err(), "{program}\nwas renamed to\n{result:?}");
}

#[test]
fn a_method_for_a_class_the_program_computes() {
    refused("oo::define [oo::class create C] method |b {} {return b}\nputs [[C new] b]\n");
}

#[test]
fn an_object_named_by_a_call_nothing_follows() {
    refused(
        "oo::class create C {method |g {} {return 1}}\nset a [C new]; oo::copy $a named\nputs [named g]\n",
    );
    refused(
        "oo::class create C {method |n {} {return 1}}\noo::objdefine C export createWithNamespace\nC createWithNamespace foo ::foons; puts [foo n]\n",
    );
}

#[test]
fn an_object_named_with_its_namespace() {
    changes(
        "namespace eval ::app {\n    oo::class create Kid {method #k# {} {return k}}\n}\n::app::Kid create ::app::kk\nputs [::app::kk #k#]\n",
    );
}

#[test]
fn the_class_that_nextto_names() {
    changes(
        "oo::class create #A# {method m {x} {return A$x}}\noo::class create D {superclass #A#; method m {x} {return D[nextto #A# $x]}}\nputs [[D new] m 3]\n",
    );
}

#[test]
fn a_classmethod_called_through_my_and_myclass() {
    changes(
        "oo::class create C {classmethod #find# {x} {return $x}; method z {} {return [my #find# 2]}; method y {} {myclass #find# 3}}\nputs [C #find# 1][[C new] z][[C new] y]\n",
    );
}

#[test]
fn a_variable_of_the_class() {
    changes(
        "oo::class create C {initialise {variable #count# 0}; constructor {} {classvariable #count#; incr #count#}; method n {} {classvariable #count#; return $#count#}}\nputs [[C new] n]\n",
    );
    changes(
        "oo::class create C {initialize {variable #cv# 3}; method m {} {classvariable #cv#; return $#cv#}}\nputs [[C new] m]\n",
    );
}

#[test]
fn a_private_variable() {
    changes(
        "oo::class create C {private {variable #y#}; constructor {} {set #y# 2}; method t {} {return $#y#}}\nputs [[C new] t]\n",
    );
    changes(
        "oo::class create C {private variable #x#; constructor {} {set #x# 2}; method t {} {return $#x#}}\nputs [[C new] t]\n",
    );
}

#[test]
fn a_variable_in_which_a_property_keeps_its_value() {
    refused(
        "oo::configurable create C {property x; variable |x; constructor {} {set x 1}}\nputs [[C new] configure -x]\n",
    );
    refused(
        "oo::configurable create C {property |d -set {my variable d; set d [string toupper $value]}}\nset o [C new]; $o configure -d x; puts [$o configure -d]\n",
    );
}

#[test]
fn a_method_called_by_a_property() {
    changes(
        "oo::configurable create P {property a -get {return [my #G#]} -set {}; method #G# {} {return g}}\nputs [[P new] configure -a]\n",
    );
}

#[test]
fn a_command_that_a_definition_script_finds_by_name() {
    refused(
        "namespace eval defs {proc |say x {puts $x}; namespace path ::oo::define}\noo::class create M {superclass oo::class; definitionnamespace ::defs}\nM create N {say hello; method z {} {return z}}\nputs [[N new] z]\n",
    );
    changes(
        "namespace eval oo::define {proc #accessor# args {foreach a $args {uplevel 1 [list method $a {} \"return $a\"]}}}\noo::class create C {#accessor# p q}\nputs [[C new] p]\n",
    );
}

#[test]
fn a_command_found_through_the_path_of_an_object() {
    refused(
        "oo::class create C {constructor {} {namespace path [list {*}[namespace path] ::hh]}; method m {} {hello}}\nnamespace eval hh {proc |hello {} {return hello}}\nputs [[C new] m]\n",
    );
}

#[test]
fn a_class_created_twice() {
    changes(
        "oo::class create #C# {method a {} {return 1}}\n#C# destroy\noo::class create #C# {method b {x} {return $x}}\nputs [[#C# new] b 2]\n",
    );
}

#[test]
fn a_call_in_a_namespace_body() {
    changes(
        "namespace eval ::app {\n    oo::class create Kid {method #k# {} {return k}}\n    set o [Kid new]; puts [$o #k#]\n}\n",
    );
    changes(
        "oo::class create Kid {method #k# {} {return k}}\noo::class create Other {method k {} {return o}}\nset o [Other new]; puts [$o k]\nnamespace eval app {\n    variable o [Kid new]; puts [$o #k#]\n}\n",
    );
}

#[test]
fn a_lambda_does_not_see_the_variable_around_it() {
    refused(
        "oo::class create Kid {method |k {} {return k}}\nproc f {} {\n    set o [Kid new]\n    apply {{o} {$o k}} $o\n}\nputs [f]\n",
    );
}

#[test]
fn a_last_parameter_named_args() {
    refused("oo::class create C {method m {a |args} {return $args}}\nputs [[C new] m 1 2 3]\n");
    refused("oo::class create C {constructor |args {puts $args}}\nC new 1 2\n");
    refused("proc p {a |args} {return $args}\nputs [p 1 2 3]\n");
    changes("oo::class create C {method m {#args# b} {return $#args#$b}}\nputs [[C new] m 1 2]\n");
    changes("oo::class create C {method m {a #b#} {return $a$#b#}}\nputs [[C new] m 1 2]\n");
}

#[test]
fn a_method_beside_one_of_the_class_object() {
    changes(
        "oo::class create A {method #speak# {} {return hi}; self method make {} {return [my new]}}\nputs [[A make] #speak#]\n",
    );
}

/// `my` in a method of one object reaches the methods of the object's class.
#[test]
fn a_call_in_a_method_of_one_object() {
    changes(
        "oo::class create C {method #a# {} {return a}}\nset o [C new]\noo::objdefine $o {method f {} {return [my #a#]}}\nputs [$o f]\n",
    );
    changes(
        "oo::class create C {method #a# {} {return a}}\nC create o\noo::objdefine o method f {} {return [[self] #a#]}\nputs [o f]\n",
    );
    changes(
        "oo::class create C {classmethod #a# {} {return a}}\noo::objdefine C method f {} {return [my #a#]}\nputs [C f]\n",
    );
    changes(
        "oo::class create C {method #a# {} {return a}}\noo::class create D {method a {} {return d}}\nset o [C new]\nset p [D new]\noo::objdefine $p {method f {} {return [my a]}}\nputs [$o #a#][$p f]\n",
    );
    changes(
        "oo::class create C {method #a# {} {return a}}\nproc p o {oo::objdefine $o {method f {} {return [my #a#]}}}\nset o [C new]\np $o\nputs [$o f]\n",
    );
    refused(
        "oo::class create C {method |a {} {return a}}\nset all [list 1 [C new]]\nset o [lindex $all end]\noo::objdefine $o {method f {} {return [my a]}}\nputs [$o f]\n",
    );
}

/// `[K new] m` where something else than `K` answers `new`.
#[test]
fn a_constructor_that_makes_another_object() {
    refused("oo::class create C {method |g {} {return g}}\noo::copy C D\nputs [[D new] g]\n");
    refused(
        "oo::class create Single {\n    superclass oo::class\n    method new args {return [next {*}$args]}\n}\nSingle create S {method |x {} {return 1}}\nputs [[S new] x]\n",
    );
    let alias = |actual: &str, kid: &str| {
        format!(
            "oo::class create Actual {{\n    method {actual} {{}} {{return a}}\n    self method make args {{return [Actual new]}}\n}}\noo::class create Kid {{method {kid} {{}} {{return k}}}}\ninterp alias {{}} Kid {{}} Actual make\nputs [[Kid new] greet]\n"
        )
    };
    changes(&alias("greet", "#greet#"));
    refused(&alias("|greet", "greet"));
    refused(
        "oo::class create Actual {method |greet {} {return a}}\nproc Kid args {return [lindex [list [Actual new]] 0]}\nputs [[Kid new] greet]\n",
    );
    changes(
        "oo::class create Kid {method #greet# {} {return k}}\nputs [catch {[Kid make] greet}][[Kid new] #greet#]\n",
    );
}

#[test]
fn a_variable_that_a_procedure_of_the_definition_gets() {
    refused(
        "proc ::oo::define::accessor a {uplevel 1 [list method $a {} \"my variable $a; return \\$$a\"]}\noo::class create C {\n    accessor p\n    constructor {} {my variable |p; set p 1}\n}\nputs [[C new] p]\n",
    );
}

#[test]
fn a_call_in_a_word_that_goes_on_after_the_bracket() {
    for (inside, outside) in [
        ("return [my #draw#]2", "puts [$w #draw#][$w two]"),
        (
            "return [my #draw#][my #draw#]",
            "puts [$w #draw#][$w #draw#]",
        ),
        (
            "return [string length [my #draw#]3][my #draw#]",
            "puts [list [$w #draw#]x [$w #draw#]$w]",
        ),
    ] {
        changes(&format!(
            "oo::class create Widget {{method #draw# {{}} {{return d}}; method two {{}} {{{inside}}}}}\n\
             set w [Widget new]\n{outside}\n"
        ));
    }
}
