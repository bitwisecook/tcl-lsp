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

//! Commands that exist only for a while or only in some places: an object
//! after `destroy` (#3224), `TclOO` helper commands outside a method (#2956), a
//! keyword rebound part way through a body (#3007), and instances of the
//! classes only the registry describes (#3139).
//!
//! Every expectation was read from tclsh 8.6.18 and 9.0.4 running the snippet
//! (9.0.4 with Tcllib 2.0 for the `tcl::chan` classes). Each case runs through
//! the whole-file and the per-item analysis and the two must agree.

use super::oo_method_tests::diags;

const DIALECTS: [&str; 2] = ["tcl8.6", "tcl9.0"];

/// The `(line, column)` of every `code` diagnostic, the same on every dialect.
fn places(src: &str, code: &str) -> Vec<(usize, usize)> {
    let on = |dialect| -> Vec<(usize, usize)> {
        diags(src, dialect, &[code])
            .into_iter()
            .map(|(_, line, col, _)| (line, col))
            .collect()
    };
    let found = on(DIALECTS[0]);
    assert_eq!(found, on(DIALECTS[1]), "dialects disagree on {src}");
    found
}

// ---- #3224: an object command goes with its object ------------------------

#[test]
fn a_destroyed_object_command_is_unknown_3224() {
    let class = "oo::class create K {method alpha {} {return hit}}\n";
    let sub =
        "oo::class create B {method alpha {} {return hit}}\noo::class create K {superclass B}\n";
    for (head, body, line) in [
        (
            class,
            "K create obj\nobj alpha\nobj destroy\nobj alpha\n",
            5,
        ),
        (
            class,
            "K create ::shim::obj\n::shim::obj alpha\n::shim::obj destroy\n::shim::obj alpha\n",
            5,
        ),
        (
            sub,
            "K create obj\nK create other\nobj destroy\nother alpha\nobj alpha\n",
            7,
        ),
    ] {
        let src = format!("{head}{body}");
        assert_eq!(places(&src, "W123"), [(line, 1)], "{src}");
        assert_eq!(places(&src, "W128"), [(line, 1)], "{src}");
    }
}

#[test]
fn a_destroyed_object_leaves_the_namespace_path_too_3224() {
    let src = "oo::class create K {method alpha {} {return hit}}\n\
               namespace eval shim {}\n\
               K create ::shim::obj\n\
               namespace eval app {namespace path ::shim; obj alpha}\n\
               ::shim::obj destroy\n\
               namespace eval app {obj alpha}\n";
    assert_eq!(places(src, "W123"), [(6, 21)]);
}

#[test]
fn a_teardown_reaches_what_the_namespace_path_finds_3224() {
    let head = "oo::class create K {method m {} {return hi}}\nK create obj\n";
    // The path leads to a procedure: `obj` stays, and so do its checks.
    let src = format!(
        "{head}namespace eval ::shim {{proc obj args {{}}}}\n\
         namespace eval app {{\nnamespace path ::shim\nobj destroy\n}}\nobj m\nobj nope\n"
    );
    assert_eq!(places(&src, "W123"), []);
    assert_eq!(places(&src, "W308"), [(9, 5)]);
    // The path leads to another object, once it is set: only the object that
    // is left still has its methods checked.
    for (body, left) in [
        ("namespace path ::shim\nobj destroy\n", (10, 5)),
        ("obj destroy\nnamespace path ::shim\n", (9, 13)),
    ] {
        let src = format!(
            "{head}namespace eval ::shim {{}}\nK create ::shim::obj\n\
             namespace eval app {{\n{body}}}\n::shim::obj nope\nobj nope\n"
        );
        assert_eq!(places(&src, "W308"), [left], "{src}");
    }
}

#[test]
fn destroying_a_class_destroys_its_instances_and_subclasses_3224() {
    let src = "oo::class create K {method alpha {} {return hit}}\n\
               oo::class create S {superclass K}\n\
               K create obj\n\
               K destroy\n\
               catch {obj alpha} e; puts $e\n\
               catch {S new} e; puts $e\n\
               K create obj2\n";
    assert_eq!(places(src, "W123"), [(5, 8), (6, 8), (7, 1)]);
}

#[test]
fn an_object_that_may_survive_destroy_stays_known_3224() {
    let class = "oo::class create K {method alpha {} {return hit}}\n";
    for src in [
        // Created again.
        format!("{class}K create obj\nobj destroy\nK create obj\nobj alpha\n"),
        // Destroyed on one path only.
        format!("{class}K create obj\nif {{[info exists env(NO)]}} {{obj destroy}}\nobj alpha\n"),
        // Called from a proc that runs before the teardown.
        format!("{class}K create obj\nproc p {{}} {{obj alpha}}\np\nobj destroy\n"),
        // `destroy` overridden: on the object, the class, an ancestor, a mixin.
        format!(
            "{class}K create obj\noo::objdefine obj method destroy {{}} {{}}\nobj destroy\nobj alpha\n"
        ),
        "oo::class create K {method alpha {} {}; method destroy {} {}}\n\
         K create obj\nobj destroy\nobj alpha\n"
            .to_owned(),
        "oo::class create B {method alpha {} {}; method destroy {} {}}\n\
         oo::class create K {superclass B}\nK create obj\nobj destroy\nobj alpha\n"
            .to_owned(),
        "oo::class create M {method destroy {} {}}\n\
         oo::class create K {mixin M; method alpha {} {}}\n\
         K create obj\nobj destroy\nobj alpha\n"
            .to_owned(),
        // `destroy` overridden for every object.
        format!(
            "{class}K create obj\noo::define oo::object method destroy {{}} {{}}\nobj destroy\nobj alpha\n"
        ),
        // Created again by a call that does not show the name.
        format!(
            "{class}proc mk {{}} {{uplevel #0 {{K create obj}}}}\nmk\nobj destroy\nmk\nobj alpha\n"
        ),
        format!("{class}K create obj\nobj destroy\noo::copy [K new] obj\nobj alpha\n"),
        format!("{class}K create obj\nobj destroy\nforeach n {{obj}} {{K create $n}}\nobj alpha\n"),
        format!(
            "{class}oo::class create F {{method build {{n}} {{K create ::$n}}}}\nF create f\n\
             K create obj\nobj destroy\nf build obj\nobj alpha\n"
        ),
        format!("{class}K create obj\nrename obj {{}}\noo::copy [K new] obj\nobj alpha\n"),
        format!("{class}set c {{K create obj}}\nK create obj\nobj destroy\ncatch $c\nobj alpha\n"),
        format!(
            "{class}proc mk {{}} {{uplevel #0 {{K create obj}}}}\nK create obj\n\
             after 0 mk\nobj destroy\nupdate\nobj alpha\n"
        ),
        "proc mk {} {uplevel #0 {oo::class create K {method alpha {} {return hit}}}}\n\
         mk\nK create obj\nK destroy\nmk\nK create obj\nobj alpha\n"
            .to_owned(),
        // The class object's own `destroy` overridden.
        "oo::class create K {self method destroy {} {}; method alpha {} {}}\n\
         K destroy\nK create obj\nobj alpha\n"
            .to_owned(),
    ] {
        assert_eq!(places(&src, "W123"), [], "{src}");
        assert_eq!(places(&src, "W128"), [], "{src}");
    }
}

#[test]
fn a_class_created_again_can_be_instantiated_3224() {
    // tclsh 8.6.18 and 9.0.4 print 1 for each `foo`.
    let c = "oo::class create C {superclass A; method foo {} {return 1}}\n";
    for src in [
        format!("oo::class create A {{}}\n{c}A destroy\nsource inc.tcl\nputs [[C new] foo]\n"),
        format!(
            "oo::class create A {{}}\n{c}A destroy\noo::class create A {{}}\n{c}\
             puts [[C new] foo]\nA destroy\noo::class create A {{}}\n{c}"
        ),
    ] {
        assert_eq!(places(&src, "W307"), [], "{src}");
        assert_eq!(places(&src, "W123"), [], "{src}");
    }
}

#[test]
fn a_call_that_creates_nothing_keeps_a_destroyed_object_unknown_3224() {
    let src = "oo::class create K {method alpha {} {return hit}}\n\
               proc log {text} {puts $text}\n\
               K create obj\nK create other\nobj destroy\nlog gone\nother alpha\nobj alpha\n";
    assert_eq!(places(src, "W123"), [(8, 1)]);
}

#[test]
fn a_literal_script_or_name_shows_what_it_creates_3224() {
    // A factory the calls in between never reach changes nothing either.
    let class = "oo::class create K {method alpha {} {return hit}}\n\
                 proc mk {} {uplevel #0 {K create obj}}\n";
    for between in [
        "namespace eval other {variable x 1}",
        "time {puts hi} 1",
        "eval {puts hi}",
        "interp alias {} zz {} puts",
    ] {
        let src = format!("{class}K create obj\nobj destroy\n{between}\nobj alpha\n");
        assert_eq!(places(&src, "W123"), [(6, 1)], "{src}");
        assert_eq!(places(&src, "W128"), [(6, 1)], "{src}");
    }
}

// ---- #2956: the helper commands exist inside methods ----------------------

const CALLBACK: &str = "proc ::oo::Helpers::callback {method args} {\n\
                        list [uplevel 1 {namespace which my}] $method {*}$args\n}\n";

#[test]
fn a_helper_command_outside_a_method_is_unknown_2956() {
    for (body, at) in [
        ("after 300 [callback Runtime x]\n", (4, 12)),
        ("proc q {} {callback H}\n", (4, 12)),
        ("puts [namespace eval ::app {callback H}]\n", (4, 29)),
    ] {
        let src = format!("{CALLBACK}{body}");
        assert_eq!(places(&src, "W123"), [at], "{src}");
    }
}

#[test]
fn a_helper_command_a_method_can_reach_is_known_2956() {
    let src = format!(
        "{CALLBACK}proc up {{}} {{uplevel 1 {{callback A}}}}\n\
         oo::class create E {{\n\
         method up {{}} {{up}}\n\
         method ev {{}} {{namespace eval [self namespace] {{callback B}}}}\n\
         method lam {{}} {{apply [list {{}} {{callback C}} [self namespace]]}}\n\
         method my2 {{}} {{my eval {{callback D}}}}\n\
         method plain {{}} {{callback F}}\n\
         }}\n\
         namespace eval p {{namespace path ::oo::Helpers; callback G}}\n\
         set e [E new]\n\
         namespace eval [info object namespace $e] {{callback I}}\n"
    );
    assert_eq!(places(&src, "W123"), []);
    // Inside a command substitution, and on a computed or remote path.
    for body in [
        "puts [namespace eval ::oo::Helpers {callback A}]\n",
        "oo::class create E {}\nset e [E new]\n\
         puts [namespace eval [info object namespace $e] {callback B}]\n",
        "oo::class create E {}\nset ns [info object namespace [E new]]\n\
         puts [namespace inscope $ns {callback C}]\n",
        "namespace eval app {namespace path [list {*}[namespace path] ::oo::Helpers]; \
         proc go {} {callback D}}\n",
        "proc setpath {} {uplevel 1 {namespace path ::oo::Helpers}}\n\
         namespace eval app {setpath; proc go {} {callback E}}\n",
    ] {
        let src = format!("{CALLBACK}{body}");
        assert_eq!(places(&src, "W123"), [], "{src}");
    }
}

// ---- #3139: classes the registry describes --------------------------------

fn tcl9(src: &str, code: &str) -> Vec<(usize, usize, String)> {
    diags(src, "tcl9.0", &[code])
        .into_iter()
        .map(|(_, line, col, message)| (line, col, message))
        .collect()
}

const EVENTS: &str = "package require tcl::chan::events\n";

#[test]
fn an_unknown_method_on_a_registry_class_instance_is_reported_3139() {
    for (body, line, col, class) in [
        (
            "set e [::tcl::chan::events create ::E1]\n$e nosuch\n",
            3,
            4,
            "'tcl::chan::events'",
        ),
        (
            "[tcl::chan::events new] nosuch\n",
            2,
            25,
            "'tcl::chan::events'",
        ),
        (
            "oo::class create H {superclass ::tcl::chan::events}\nset h [H new]\n$h nosuch\n",
            4,
            4,
            "'::H'",
        ),
    ] {
        let src = format!("{EVENTS}{body}");
        let got = tcl9(&src, "W308");
        assert!(
            matches!(&got[..], [(l, c, m)] if (*l, *c) == (line, col) && m.contains(class)),
            "{got:?}\n{src}"
        );
    }
}

#[test]
fn registry_method_arity_is_checked_on_instances_and_subclasses_3139() {
    let src = format!(
        "{EVENTS}set e [tcl::chan::events new]\n$e watch ch\n\
         oo::class create H {{superclass ::tcl::chan::events}}\n\
         set h [H new]\n$h watch ch\n$h watch ch {{read write}}\n$e {{*}}{{watch ch read}}\n"
    );
    let lines: Vec<usize> = tcl9(&src, "E002").iter().map(|d| d.0).collect();
    assert_eq!(lines, [3, 6]);
}

#[test]
fn registry_class_methods_that_exist_are_not_reported_3139() {
    let src = format!(
        "{EVENTS}oo::class create H {{\n\
         superclass ::tcl::chan::events\n\
         method read {{ch n}} {{ my Update; my allow read; return \"\" }}\n\
         export Allowance\n\
         }}\n\
         set h [H new]\n$h watch ch {{read write}}\n$h Allowance read yes\n$h destroy\n\
         set c [tcl::chan::events new]\noo::objdefine $c method extra {{}} {{}}\n$c extra\n\
         set t [tcl::chan::events create ::EV]\noo::objdefine ::EV method foo {{}} {{}}\n$t foo\n\
         proc add {{o}} {{oo::objdefine $o method bar {{}} {{}}}}\n\
         set s [tcl::chan::events new]\nadd $s\n$s bar\n"
    );
    assert_eq!(tcl9(&src, "W308"), []);
    assert_eq!(tcl9(&src, "E002"), []);
}

#[test]
fn an_expanded_method_word_is_read_as_the_words_it_expands_to_3139() {
    let src = "oo::class create A {method m {a b} {}}\n\
               set a [A new]\n\
               $a {*}{m 1 2}\n";
    assert_eq!(places(src, "W308"), []);
}

#[test]
fn a_registry_class_the_document_changes_is_not_checked_3139() {
    let use_it = "set u [::tcl::chan::events new]\n$u more\n";
    for src in [
        format!("{EVENTS}oo::define ::tcl::chan::events method more {{}} {{}}\n{use_it}"),
        format!("{EVENTS}oo::define ::tcl::chan::core {{method more {{}} {{}}}}\n{use_it}"),
        format!(
            "{EVENTS}oo::class create Mix {{method more {{}} {{}}}}\n\
             oo::define ::tcl::chan::events mixin Mix\n{use_it}"
        ),
        format!("oo::class create ::tcl::chan::events {{method more {{}} {{}}}}\n{use_it}"),
    ] {
        assert_eq!(tcl9(&src, "W308"), [], "{src}");
        assert_eq!(tcl9(&src, "W001"), [], "{src}");
    }
}
