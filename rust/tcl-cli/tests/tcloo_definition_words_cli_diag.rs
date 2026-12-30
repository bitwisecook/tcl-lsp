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

//! The definition words of `TclOO` give the same reports in every spelling that
//! Tcl accepts (#3615).

mod common;
#[path = "common/reports.rs"]
mod reports;

use common::tclshs_from;
use reports::{diagnostics_at, run_tclsh};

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
oo::objdefine [oo::object new] method own {} {puts $undef7}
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
