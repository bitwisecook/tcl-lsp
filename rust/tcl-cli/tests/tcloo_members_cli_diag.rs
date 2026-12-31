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

//! W308 "Unknown method" on classes and objects whose members are defined by
//! code: silent where the program may define the method, and still given where
//! it cannot (#3616).

mod common;
#[path = "common/reports.rs"]
mod reports;

use common::tclshs_from;
use reports::{diagnostics_at, run_tclsh};

/// Whether `tcl diag` gives W308, which must match whether tclsh rejects the
/// method.
fn assert_unknown_method(cases: &[(&str, bool)]) {
    for (series, tclsh) in tclshs_from("8.6") {
        for (source, unknown) in cases {
            let (ran, _) = run_tclsh(&tclsh, source).expect("run tclsh");
            assert_eq!(ran, !unknown, "tclsh{series}:\n{source}");
            let reported = diagnostics_at(source, &format!("tcl{series}"), &[])
                .iter()
                .any(|(_, _, code)| code == "W308");
            assert_eq!(reported, *unknown, "tcl{series}:\n{source}");
        }
    }
}

#[test]
fn a_method_that_code_may_define_is_not_unknown() {
    assert_unknown_method(&[
        (
            "oo::class create C \"method a {} {}\\nmethod b {} {}\"\n[C new] b\n",
            false,
        ),
        (
            "set body {method a {} {}}\noo::class create C $body\n[C new] a\n",
            false,
        ),
        (
            "oo::class create C\nset body {method a {} {}}\noo::define C $body\n[C new] a\n",
            false,
        ),
        (
            "oo::class create C\nset m {method a {} {}}\noo::define C {*}$m\n[C new] a\n",
            false,
        ),
        (
            "oo::class create C\nforeach n {red green} {oo::define C method $n {} [list return $n]}\n\
             [C new] red\n",
            false,
        ),
        (
            "proc accessor {cls n} {oo::define $cls method $n {} {}}\noo::class create C\n\
             accessor C foo\n[C new] foo\n",
            false,
        ),
        (
            "oo::class create C {method add n {oo::define [self class] method $n {} {}}}\n\
             set c [C new]\n$c add zip\n$c zip\n",
            false,
        ),
        (
            "oo::class create M {superclass oo::class\n\
             constructor b {next; oo::define [self] $b}}\n\
             M create K {method own {} {}}\n[K new] own\n",
            false,
        ),
        (
            "oo::define [oo::class create C] method b {} {}\n[C new] b\n",
            false,
        ),
    ]);
}

#[test]
fn a_method_that_an_object_may_give_itself_is_not_unknown() {
    let make = |definition: &str| {
        format!(
            "oo::class create Ext {{method late {{}} {{}}}}\n\
             oo::class create Q {{constructor {{}} {{oo::objdefine [self] {definition}}}}}\n\
             oo::class create R {{superclass Q}}\n\
             set q [Q new]\n$q late\nset r [R new]\n$r late\n"
        )
    };
    for definition in [
        "method late {} {}",
        "{method late {} {}}",
        "mixin Ext",
        "[list method late {} {}]",
    ] {
        assert_unknown_method(&[(&make(definition), false)]);
    }
    assert_unknown_method(&[
        (
            "oo::class create C\nproc extend o {oo::objdefine $o method late {} {}}\n\
             set c [C new]\nextend $c\n$c late\n",
            false,
        ),
        (
            "oo::class create C\nproc extend {o body} {oo::objdefine $o $body}\n\
             set c [C new]\nextend $c {method late {} {}}\n$c late\n",
            false,
        ),
    ]);
}

#[test]
fn a_method_that_no_definition_adds_stays_unknown() {
    assert_unknown_method(&[
        ("oo::class create C {method a {} {}}\n[C new] b\n", true),
        (
            "oo::class create C {self {method s {} {set x 1; return $x}}}\n[C new] b\n",
            true,
        ),
        (
            "oo::class create C\nset c [C new]\noo::objdefine $c method a {} {}\n$c b\n",
            true,
        ),
        (
            "oo::class create C\nset c [C new]\noo::objdefine $c method a {} {}\n$c a\n",
            false,
        ),
        (
            "oo::class create C {method b {} {}}\nset c [C new]\n\
             oo::objdefine $c method a {} {}\n$c a\noo::objdefine $c deletemethod a\n",
            false,
        ),
        (
            "oo::class create D {method b {} {}}\noo::class create C\nset c [C new]\n\
             oo::objdefine $c class D\n$c b\n",
            false,
        ),
        (
            "oo::class create D {method b {} {}}\noo::class create C\nset c [C new]\n\
             oo::objdefine $c mixin D\n$c b\n",
            false,
        ),
        (
            "oo::class create C\nset c [C new]\n\
             oo::objdefine $c method unknown args {}\n$c b\n",
            false,
        ),
        (
            "oo::class create C {method add {} {oo::define [self class] method late {} {}}}\n\
             set c [C new]\n$c add\n$c other\n",
            true,
        ),
        (
            "oo::class create Q {constructor {} {oo::objdefine [self] method late {} {}}}\n\
             set q [Q new]\n$q other\n",
            true,
        ),
    ]);
}

/// A short or qualified definition word must get the reports of the full word.
#[test]
fn a_definition_word_is_read_however_it_is_spelt() {
    const FULL: &str = "\
oo::class create C {
    variable n
    constructor {} {set n 1; puts $undef1}
    destructor {puts $undef2}
    method speak {a} {set n 0; while {$n < 3} {my inc}; puts $n$undef3}
    method inc {} {incr n}
    forward go my speak
}
oo::define C method late {} {puts $undef4}
oo::define C self method cls {} {puts $undef5}
oo::define C {self {method cls2 {} {puts $undef6}}}
set o [oo::object new]
oo::objdefine $o method own {} {puts $undef7}
";
    let short = [
        ("variable", "vari"),
        ("constructor", "constr"),
        ("destructor", "dest"),
        ("forward", "forw"),
        ("self", "sel"),
        ("method", "meth"),
    ]
    .iter()
    .fold(FULL.to_owned(), |text, (full, word)| {
        text.replace(full, word)
    });
    let qualified = FULL
        .replace("\n    method", "\n    ::oo::define::method")
        .replace("\n    constructor", "\n    ::oo::define::constructor");
    for (series, tclsh) in tclshs_from("8.6") {
        let dialect = format!("tcl{series}");
        let reports = |source: &str| -> Vec<(u64, String)> {
            diagnostics_at(source, &dialect, &[])
                .into_iter()
                .map(|(line, _, code)| (line, code))
                .collect()
        };
        let expected = reports(FULL);
        assert!(
            expected.iter().any(|(_, code)| code == "W210"),
            "{expected:?}"
        );
        for source in [short.as_str(), qualified.as_str()] {
            let (ran, output) = run_tclsh(&tclsh, source).expect("run tclsh");
            assert!(ran, "tclsh{series}: {output}\n{source}");
            assert_eq!(reports(source), expected, "tcl{series}:\n{source}");
        }
    }
}
