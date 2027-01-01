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

//! W308 on a method that a definition adds which is not read as one (#3754):
//! behind an alias, in a file with a computed path, under a computed class
//! name, or through a variable.
//!
//! Every silent program runs in tclsh 8.6.18 and 9.0.4, and every reported
//! call fails there with `unknown method`.

use crate::analyser::Analyser;

const C: &str = "oo::class create C {method m {} {}}\n";

/// The methods that W308 names, checked identical between the whole-file and
/// per-item paths.
fn unknown_methods(source: &str) -> Vec<String> {
    let collect = |result: crate::analyser::AnalysisResult| {
        let mut out: Vec<String> = result
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str() == "W308")
            .map(|d| source[d.span.start() as usize..d.span.end() as usize].to_owned())
            .collect();
        out.sort();
        out
    };
    let whole = collect(Analyser::new().analyse(source, "tcl9.0").clone());
    let per_item = collect(Analyser::new().analyse_per_item(source, "tcl9.0"));
    assert_eq!(
        whole, per_item,
        "whole-file and per-item disagree on {source}"
    );
    whole
}

fn reports(source: &str, methods: &[&str]) {
    assert_eq!(unknown_methods(source), methods, "{source}");
}

#[test]
fn an_alias_of_the_definer_adds_a_method() {
    let define = "interp alias {} def {} oo::define\n";
    for (setup, definition) in [
        (
            "interp alias {} cmeth {} oo::define C method\n",
            "cmeth h {} {}",
        ),
        (define, "def C {method h {} {}}"),
        (define, "def C method h {} {}"),
        (define, "def C forward h list"),
        (define, "def C {method g {} {}; renamemethod g h}"),
        (define, "foreach x {C} {def $x method h {} {}}"),
        (
            "interp alias {} d {} oo::define\ninterp alias {} def {} d C\n",
            "def method h {} {}",
        ),
    ] {
        let source = format!("{setup}{C}{definition}\nset o [C new]\n$o h\n$o nope\n");
        reports(&source, &["nope"]);
    }
    let object = "interp alias {} def {} oo::objdefine\n";
    reports(
        &format!("{object}{C}set o [C new]\ndef $o method h {{}} {{}}\n$o h\n$o nope\n"),
        &["nope"],
    );
    reports(
        &format!("{object}{C}def C method h {{}} {{}}\nC h\nC nope\n"),
        &["nope"],
    );
}

#[test]
fn an_alias_that_has_nothing_to_do_with_the_class() {
    for (alias, call) in [
        ("interp alias {} l {} list\n", "l h"),
        (
            "interp alias {} def {} oo::define\noo::class create D\n",
            "def D method h {} {}",
        ),
        ("interp alias {} def {} oo::define\n", "def C variable h"),
    ] {
        reports(&format!("{alias}{C}{call}\n[C new] h\n"), &["h"]);
    }
}

#[test]
fn a_file_whose_path_is_computed_may_add_a_method() {
    for source in [
        "foreach f [glob *.tcl] {source $f}\n",
        "proc inc f {uplevel #0 [list source $f]}\ninc more.tcl\n",
    ] {
        reports(&format!("{C}{source}[C new] h\n"), &[]);
    }
    for source in [
        "source more.tcl\n",
        "source [file join [file dirname [info script]] more.tcl]\n",
        "set dir [file dirname [info script]]\nsource $dir/more.tcl\n",
    ] {
        reports(&format!("{C}{source}[C new] h\n"), &["h"]);
    }
}

#[test]
fn a_class_made_under_a_computed_name() {
    let made = "set k [string toupper c]\noo::class create $k {method m {} {my h}}\n";
    reports(
        &format!("{made}oo::define C {{method h {{}} {{}}}}\n[C new] m\n"),
        &[],
    );
    reports(
        &format!("{made}oo::define C {{method g {{}} {{}}}}\n[C new] m\n"),
        &["h"],
    );
}

#[test]
fn an_object_that_is_defined_through_a_variable() {
    let mixed = "oo::class create X {method xm {} {}}\noo::class create C {constructor {} \
                 {set me [self]; oo::objdefine $me mixin X}}\n";
    reports(&format!("{mixed}[C new] xm\n[C new] nope\n"), &["nope"]);
    for definition in [
        "set c C\noo::objdefine $c method f {} {}\n",
        "foreach c {C} {oo::objdefine $c method f {} {}}\n",
    ] {
        reports(&format!("{C}{definition}C f\nC nope\n"), &["nope"]);
    }
}

#[test]
fn a_class_of_the_same_name_in_the_namespace() {
    let inner = "oo::class create C {method f {} {}}";
    for (inside, outside) in [("[C new] f", "[C new] m"), ("proc p {} {[C new] f}", "p")] {
        reports(
            &format!("{C}namespace eval n {{{inner}}}\nnamespace eval n {{{inside}}}\n{outside}\n"),
            &[],
        );
    }
    reports(
        &format!("{C}namespace eval n {{{inner}}}\nnamespace eval n {{[C new] g}}\n[C new] f\n"),
        &["f", "g"],
    );
}
