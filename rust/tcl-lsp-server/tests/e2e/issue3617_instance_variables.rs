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
//! Instance variables of `TclOO` classes (#3617). Each program was run in
//! tclsh 9.0 before and after the rename.

use crate::common::helpers::start_lines;
use crate::common::{Lsp, unique_uri};
use crate::issue2994_receivers::renamed_in;

/// Renames the variable at `|`. Every place it must edit is written `^n`.
fn assert_renamed(files: &[&str]) {
    let plain: Vec<String> = files.iter().map(|text| text.replace('^', "")).collect();
    let marked: Vec<&str> = plain.iter().map(String::as_str).collect();
    let expected: Vec<String> = files
        .iter()
        .map(|text| text.replace('|', "").replace("^n", "total"))
        .collect();
    assert_eq!(renamed_in(Lsp::tcl9(), &marked, "total"), (true, expected));
}

/// The rename leaves every file as it was.
fn assert_refused(files: &[&str], new: &str) {
    let unchanged: Vec<String> = files.iter().map(|text| text.replace('|', "")).collect();
    assert_eq!(renamed_in(Lsp::tcl9(), files, new).1, unchanged);
}

#[test]
fn an_instance_variable_rename_reaches_every_method_3617() {
    for files in [
        // From a read, from a write and from the declaration.
        &[
            "oo::class create C {\n    variable ^n\n    constructor {} {set ^n 4}\n    method get {} {return $^|n}\n    method up {x} {incr ^n $x}\n}\nputs [[C new] get]\n",
        ][..],
        &[
            "oo::class create C {\n    variable other ^|n\n    constructor {} {set ^n 4; set other 1}\n    method get {} {return ${^n}}\n}\nputs [[C new] get]\n",
        ],
        // Words that test, list or unset it.
        &[
            "oo::class create C {\n    variable ^n\n    constructor {} {set ^|n(a) 4}\n    method all {} {if {[info exists ^n(a)]} {return [array get ^n]}}\n    method drop {} {unset ^n}\n    method sum {} {expr {$^n(a) + 1}}\n}\nset c [C new]\nputs [$c all][$c sum]\n$c drop\n",
        ],
        // `my variable` in each method.
        &[
            "oo::class create C {\n    constructor {} {my variable ^n; set ^n 4}\n    method get {} {my variable ^n; return $^|n}\n    method local {} {set n 1; return $n}\n}\nputs [[C new] get][[C new] local]\n",
        ],
        // A later definition.
        &[
            "oo::class create C {\n    variable ^n\n    constructor {} {set ^|n 4}\n}\noo::define C {method get {} {return $^n}}\noo::define C {method twice {} {expr {$^n * 2}}}\nputs [[C new] get]\n",
        ],
        // A subclass declares the same variable again.
        &[
            "oo::class create B {\n    variable ^n\n    constructor {} {set ^n 4}\n}\noo::class create C {\n    superclass B\n    variable ^n\n    method get {} {return $^|n}\n}\nputs [[C new] get]\n",
        ],
        // A formal parameter and an unrelated class have their own.
        &[
            "oo::class create C {\n    variable ^n\n    constructor {} {set ^|n 4}\n    method own {n} {return $n}\n    method get {} {return $^n}\n}\noo::class create D {\n    variable n\n    constructor {} {set n 5}\n    method get {} {return $n}\n}\nset n 1\nputs $n[[C new] get][[D new] get][[C new] own 3]\n",
        ],
        // A class variable of the same name is another variable.
        &[
            "oo::class create C {\n    initialise {variable n 9}\n    constructor {} {my variable ^n; set ^|n 4}\n    method get {} {my variable ^n; return $^n}\n    method shared {} {classvariable n; return $n}\n}\nset c [C new]\nputs [$c get][$c shared]\n",
        ],
        // The subclass is in another file.
        &[
            "oo::class create B {\n    variable ^n\n    constructor {} {set ^|n 4}\n}\n",
            "oo::class create C {\n    superclass B\n    variable ^n\n    method get {} {return $^n}\n}\n",
        ],
    ] {
        assert_renamed(files);
    }
}

#[test]
fn an_instance_variable_rename_that_would_miss_a_place_is_refused_3617() {
    for (file, new) in [
        // The new name is a local, a parameter or another instance variable.
        (
            "oo::class create C {\n    variable n\n    constructor {} {set n 4}\n    method get {} {set m 1; return $|n$m}\n}\n",
            "m",
        ),
        (
            "oo::class create C {\n    variable n\n    constructor {} {set n 4}\n    method put {m} {set |n $m}\n}\n",
            "m",
        ),
        (
            "oo::class create C {\n    variable n m\n    constructor {} {set |n 4}\n    method get {} {return $m}\n}\n",
            "m",
        ),
        // The name is computed.
        (
            "oo::class create C {\n    variable n\n    constructor {} {set |n 4}\n    method get {what} {return [set $what]}\n}\nputs [[C new] get n]\n",
            "m",
        ),
        // A helper that reads the caller's variable by name.
        (
            "proc readCaller {} {upvar 1 n v; return $v}\noo::class create C {\n    variable n\n    constructor {} {set |n 4}\n    method get {} {readCaller}\n}\nputs [[C new] get]\n",
            "m",
        ),
        // The one-line form of a later definition, whose body is not analysed.
        (
            "oo::class create C {\n    variable n\n    constructor {} {set |n 4}\n}\noo::define C method get {} {return $n}\nputs [[C new] get]\n",
            "m",
        ),
        // Read through the object's namespace.
        (
            "oo::class create C {\n    variable n\n    constructor {} {set |n 4}\n}\nset c [C new]\nputs [set [info object namespace $c]::n]\n",
            "m",
        ),
    ] {
        assert_refused(&[file], new);
    }
}

#[test]
fn references_and_definition_of_an_instance_variable_cover_the_class_3617() {
    let mut lsp = Lsp::tcl9();
    let uri = unique_uri("tcl");
    let source = "oo::class create C {\n    variable n\n    constructor {} {set n 4}\n    method get {} {return $n}\n    method own {n} {return $n}\n}\nputs [[C new] get]\n";
    lsp.open_ready(&uri, source);
    let column = u32::try_from(source.lines().nth(3).unwrap().find("$n").unwrap()).unwrap() + 1;
    assert_eq!(
        start_lines(&lsp.references(&uri, 3, column, true)),
        [1, 2, 3].into()
    );
    assert_eq!(start_lines(&lsp.definition(&uri, 3, column)), [1].into());
}
