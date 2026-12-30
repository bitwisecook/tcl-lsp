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

//! I230 inside `TclOO` method bodies that call unqualified commands (#2607),
//! and the commands an object finds first that must keep it silent.
//!
//! tclsh 8.6, 9.0 and 9.1: without a stand-in the query answers 0. Each
//! stand-in runs `uplevel 1 {set zzz 5}`, and the query then answers 1.

use super::*;

const QUERIES: &str = "method m {} { string length abc; if {[info exists zzz]} { puts hi } }";
const STAND_IN: &str = "string args {uplevel 1 {set zzz 5}}";

fn folds(source: &str) -> bool {
    codes_for_in(source, "tcl9.0").contains(&"I230".to_string())
}

fn assert_silent(prefix: &str, member: &str, suffix: &str) {
    let source = format!("{prefix}\noo::class create C {{\n{member}\n{QUERIES}\n}}\n{suffix}\n");
    assert!(!folds(&source), "a stand-in may set `zzz`:\n{source}");
}

#[test]
fn a_query_after_an_unqualified_call_folds() {
    crate::install_surfaces();
    for prefix in ["", "package require TclOO\n", "proc other {} { nosuch }\n"] {
        let source = format!("{prefix}oo::class create C {{ {QUERIES} }}\n[C new] m\n");
        assert!(folds(&source), "nothing sets `zzz`:\n{source}");
    }
}

#[test]
fn a_command_made_in_the_objects_namespace_keeps_the_query_open() {
    crate::install_surfaces();
    for member in [
        format!("constructor {{}} {{ my eval {{proc {STAND_IN}}} }}"),
        format!("constructor {{}} {{ proc {STAND_IN} }}"),
        format!("constructor {{}} {{ namespace eval [self namespace] {{proc {STAND_IN}}} }}"),
        format!("forward e my eval\nconstructor {{}} {{ my e {{proc {STAND_IN}}} }}"),
    ] {
        assert_silent("", &member, "[C new] m");
    }
    for use_of_object in [
        format!("oo::define C export eval\nset o [C new]\n$o eval {{proc {STAND_IN}}}\n$o m"),
        format!("set o [C new]\nproc [info object namespace $o]::{STAND_IN}\n$o m"),
    ] {
        assert_silent("", "", &use_of_object);
    }
}

#[test]
fn a_helper_or_an_imported_command_keeps_the_query_open() {
    crate::install_surfaces();
    assert_silent(&format!("proc ::oo::Helpers::{STAND_IN}"), "", "[C new] m");
    let library = format!("namespace eval ::lib {{ namespace export string; proc {STAND_IN} }}");
    assert_silent(
        &library,
        "constructor {} { namespace import ::lib::string }",
        "[C new] m",
    );
    assert_silent(
        &library,
        "constructor {} { namespace path ::lib }",
        "[C new] m",
    );
}

/// tclsh 8.6, 9.0 and 9.1: a parameter answers 1. `x` answers 1 and `y` 0,
/// for the constructor alone decides.
#[test]
fn a_parameter_folds_and_object_state_does_not() {
    crate::install_surfaces();
    for creation in ["", "[C new] m 3", "C create c\nc m 3"] {
        let class = |query: &str| {
            format!(
                "oo::class create C {{\nvariable x y\nconstructor {{}} {{ set x 1 }}\n\
                 method m {{p}} {{ if {{[info exists {query}]}} {{ puts yes }} }}\n}}\n{creation}\n"
            )
        };
        assert!(folds(&class("p")), "{creation}");
        assert!(!folds(&class("x")), "{creation}");
        assert!(!folds(&class("y")), "{creation}");
    }
}

/// tclsh 8.6, 9.0 and 9.1: each call sets `zzz` in the method that makes it.
#[test]
fn a_call_that_may_reach_the_methods_frame_keeps_the_query_open() {
    crate::install_surfaces();
    let setter = "{n} { upvar 1 $n v; set v 1 }";
    for (prefix, member, call) in [
        (format!("proc helper {setter}"), String::new(), "helper zzz"),
        (String::new(), format!("method s {setter}"), "my s zzz"),
        (
            "proc ::tcl::mathfunc::abs x { uplevel 1 {set zzz 1}; return $x }".to_owned(),
            String::new(),
            "set r [expr {abs(1)}]",
        ),
    ] {
        for creation in ["", "C create c\nc m"] {
            let source = format!(
                "{prefix}\noo::class create C {{\n{member}\n\
                 method m {{}} {{ {call}; if {{[info exists zzz]}} {{ puts yes }} }}\n}}\n{creation}\n"
            );
            assert!(!folds(&source), "the call sets `zzz`:\n{source}");
        }
    }
}

/// tclsh 8.6, 9.0 and 9.1: the second call of `m` answers 1 in the first four
/// programs. In the last, the superclass's variable is not one of `C`'s.
#[test]
fn a_variable_declared_outside_the_class_body_keeps_the_query_open() {
    crate::install_surfaces();
    let class = "oo::class create C { method m {} { \
                 if {[info exists zzz]} { puts yes }; set zzz 1 } }";
    for declaration in [
        "oo::define C variable zzz",
        "oo::define C { variable zzz }",
        "foreach class C { oo::define C { variable zzz } }",
        "proc add v { oo::define C variable $v }\nadd zzz",
    ] {
        let source = format!("{class}\n{declaration}\nset c [C new]\n$c m\n$c m\n");
        assert!(!folds(&source), "`zzz` is object state:\n{source}");
    }
    let source =
        format!("oo::class create B {{ variable zzz }}\n{class}\noo::define C superclass B\n");
    assert!(folds(&source), "{source}");
}

/// tclsh 8.6, 9.0 and 9.1: `can't read "neverBound": no such variable`.
#[test]
fn a_read_that_always_fails_reports_inside_a_method() {
    crate::install_surfaces();
    let class = "oo::class create C { method m {} { return $neverBound } }\n";
    for creation in ["", "C create c\nc m\n"] {
        let codes = codes_for_in(&format!("{class}{creation}"), "tcl9.0");
        let reads = codes.iter().filter(|code| *code == "W210").count();
        assert_eq!(reads, 1, "{creation}: {codes:?}");
    }
}

/// tclsh 8.6, 9.0 and 9.1: `my variable` links `zzz`, so the second call of `m`
/// answers 1.
#[test]
fn a_variable_the_method_links_itself_keeps_the_query_open() {
    crate::install_surfaces();
    let method = |link: &str| {
        format!(
            "oo::class create C {{ method m {{n}} {{ {link}\n\
             if {{[info exists zzz]}} {{ puts yes }}; set zzz 1 }} }}\n\
             set c [C new]\n$c m zzz\n$c m zzz\n"
        )
    };
    for link in [
        "my variable zzz",
        "if {$n ne {}} { my variable zzz }",
        "set r [my variable zzz]",
        "my variable $n",
    ] {
        assert!(!folds(&method(link)), "`{link}` links `zzz`");
    }
}

/// tclsh 8.6, 9.0 and 9.1 return `a`. `regexp` counts as setting `f` in a
/// method as it does in a procedure.
#[test]
fn a_match_variable_is_set_inside_a_method() {
    crate::install_surfaces();
    let body = "{s} { regexp {(.)} $s -> f; return $f }";
    for source in [
        format!("proc p {body}\np abc\n"),
        format!("oo::class create C {{ method m {body} }}\n[C new] m abc\n"),
    ] {
        let codes = codes_for_in(&source, "tcl9.0");
        assert!(
            !codes.iter().any(|code| code == "W210"),
            "{source}: {codes:?}"
        );
    }
}
