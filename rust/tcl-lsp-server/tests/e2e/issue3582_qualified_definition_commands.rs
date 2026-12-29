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

//! #3582: a `TclOO` definition command written with its namespace
//! (`oo::objdefine $o ::oo::objdefine::method …`) reads as the short word does.
//! tclsh 8.6.18 and 9.0.4 run every program here.

use std::time::Duration;

use serde_json::Value;

use crate::common::helpers::{SemToken, decode_semantic_tokens};
use crate::common::{Lsp, unique_uri};
use crate::issue2992_ensembles::{edit_sites, reference_sites};

/// `@` stands for `::oo::define::` and `%` for `::oo::objdefine::`. The first
/// `shown` of each program is the method that both spellings must find.
const PROGRAMS: &[&str] = &[
    // The report: one member as trailing words.
    "oo::class create C {}\nC create o\noo::objdefine o %method shown {page} {\n    # note\n    variable Editor\n    set restore [expr {[string first a $page] == 0}]\n    if {$restore} {\n        return $unset\n    }\n    next $page\n}\no shown 1\n",
    "oo::class create C {}\noo::define C @method shown {} {\n    set x [llength {a b}]\n    return $x$unset\n}\n[C new] shown\n",
    "oo::class create C {\n    @variable v\n    @constructor {} {\n        set v 1\n    }\n    @method shown {} {\n        return [string bogus $v]\n    }\n    @export shown\n}\n[C new] shown\n",
    "oo::class create C {}\noo::define C {\n    @method shown {} {\n        return $unset\n    }\n}\n[C new] shown\n",
    "oo::class create C {}\nC create o\noo::objdefine o {\n    %method shown {} {\n        return $unset\n    }\n}\no shown\n",
    "oo::class create C {\n    @self %method shown {} {\n        return $unset\n    }\n}\nC shown\n",
];

/// What the server answers for one spelling, at the short spelling's columns.
#[derive(Debug, PartialEq)]
struct Answers {
    references: Vec<(u64, u64)>,
    edits: Vec<(u64, u64)>,
    codes: Vec<String>,
    symbols: Vec<String>,
    /// Tokens of the lines that name no definition command.
    tokens: Vec<SemToken>,
}

/// Open `source` and return the sorted codes of its last diagnostics.
fn open_codes(lsp: &mut Lsp, uri: &str, source: &str) -> Vec<String> {
    let since = lsp.notification_cursor();
    lsp.open_ready(uri, source);
    let mut codes: Vec<String> = lsp
        .await_deep_diagnostics(uri, Duration::from_secs(20), since)
        .iter()
        .map(|d| d["code"].as_str().unwrap_or_default().to_owned())
        .collect();
    codes.sort();
    codes
}

fn symbol_names(symbols: &Value, out: &mut Vec<String>) {
    for symbol in symbols.as_array().into_iter().flatten() {
        out.push(symbol["name"].as_str().unwrap().to_owned());
        symbol_names(&symbol["children"], out);
    }
}

fn answers(program: &str, class_side: &str, object_side: &str) -> Answers {
    let source = program.replace('@', class_side).replace('%', object_side);
    let column = |line: u64, ch: u64| {
        let written = program.lines().nth(usize::try_from(line).unwrap()).unwrap();
        let prefixes = written.matches('@').count() * class_side.len()
            + written.matches('%').count() * object_side.len();
        (line, ch - prefixes as u64)
    };
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let codes = open_codes(&mut lsp, &uri, &source);
    let (line, text) = (0..)
        .zip(source.lines())
        .find(|(_, l)| l.contains("shown"))
        .unwrap();
    let ch = u32::try_from(text.find("shown").unwrap()).unwrap();
    let sites = |sites: Vec<(String, u64, u64)>| {
        sites
            .into_iter()
            .map(|(_, line, ch)| column(line, ch))
            .collect()
    };
    let mut symbols = Vec::new();
    symbol_names(&lsp.document_symbols(&uri), &mut symbols);
    let tokens = decode_semantic_tokens(&lsp.semantic_tokens_settled(&uri))
        .into_iter()
        .filter(|token| {
            let line = program.lines().nth(usize::try_from(token.line).unwrap());
            line.is_some_and(|line| !line.contains(['@', '%']))
        })
        .collect();
    Answers {
        references: sites(reference_sites(&lsp.references(&uri, line, ch, true))),
        edits: sites(edit_sites(&lsp.rename(&uri, line, ch, "fresh"))),
        codes,
        symbols,
        tokens,
    }
}

#[test]
fn a_qualified_definition_command_reads_as_the_short_word_3582() {
    for program in PROGRAMS {
        let short = answers(program, "", "");
        assert_eq!(
            short.references.len(),
            if program.contains("export") { 3 } else { 2 }
        );
        assert!(!short.codes.is_empty(), "{program}");
        for (class_side, object_side) in [
            ("::oo::define::", "::oo::objdefine::"),
            ("oo::define::", "oo::objdefine::"),
        ] {
            assert_eq!(
                answers(program, class_side, object_side),
                short,
                "{class_side} in {program}"
            );
        }
    }
}

/// The class object gets a method that the class record does not hold, so no
/// call on it is reported.
#[test]
fn an_object_command_in_a_class_definition_makes_a_class_method_3582() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let found = open_codes(
        &mut lsp,
        &uri,
        "oo::class create C {}\noo::define C ::oo::objdefine::method e {} {return e}\nC e\n",
    );
    assert_eq!(found, Vec::<String>::new());
}
