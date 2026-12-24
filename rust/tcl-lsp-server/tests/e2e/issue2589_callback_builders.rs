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

//! Issue #2589 over the wire — `callback m` / `mymethod m` name the method
//! wherever the built prefix goes, not only when a callback slot consumes it.
//!
//! tclsh 9.0.5 and 9.1.0 run every builder below, including the returned and
//! never-consumed ones; tclsh 8.6.18 has no `callback`, and runs `mymethod`
//! once `package require oo::util` loads Tcllib's `ooutil`.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::common::helpers::{rename_edits, starts};
use crate::common::{Lsp, unique_uri};

const BODY: &str = "oo::class create Browser {\n    method StartBrowser {args} { return 0 }\n    method go {} {\n        after 10 [callback StartBrowser a]\n        set cb [mymethod StartBrowser b]\n        after 10 $cb\n        set cb2 [callback StartBrowser c]\n        return $cb2\n    }\n    method hand {} {\n        return [mymethod StartBrowser d]\n    }\n}\n";

/// The 0-based `(line, character)` of every `StartBrowser` builder word, keyed
/// by the builder that names it, for a document with one header line.
const CALLBACK_SITES: [(i64, i64); 2] = [(4, 27), (7, 26)];
const MYMETHOD_SITES: [(i64, i64); 2] = [(5, 25), (11, 25)];

fn lens_on_line(lsp: &mut Lsp, uri: &str, line: i64) -> Value {
    let all = match lsp.code_lens(uri) {
        Value::Array(a) => a,
        _ => Vec::new(),
    };
    let lens = all
        .iter()
        .find(|l| l["range"]["start"]["line"].as_i64() == Some(line))
        .unwrap_or_else(|| panic!("no lens on line {line}: {all:?}"))
        .clone();
    lsp.code_lens_resolve(lens)["command"].clone()
}

#[test]
fn returned_and_unconsumed_builders_are_method_references_in_90() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = format!("# tcl-dialect: tcl9.0\n{BODY}");
    lsp.open_ready(&uri, &src);
    let sites: BTreeSet<(i64, i64)> = CALLBACK_SITES.into_iter().chain(MYMETHOD_SITES).collect();

    let refs = lsp.references(&uri, 2, 11, false);
    assert_eq!(starts(&refs), sites, "{refs:?}");

    let command = lens_on_line(&mut lsp, &uri, 2);
    let title = command["title"].as_str().unwrap_or_default();
    assert_eq!(
        title.trim_start_matches("at least "),
        "4 references",
        "{command:?}"
    );
    assert_eq!(starts(&command["arguments"][2]), sites, "{command:?}");

    for (line, ch) in &sites {
        let from_site = (u32::try_from(*line).unwrap(), u32::try_from(*ch).unwrap());
        let definition = lsp.definition(&uri, from_site.0, from_site.1);
        assert_eq!(
            starts(&definition),
            BTreeSet::from([(2, 11)]),
            "definition from {line}:{ch}: {definition:?}"
        );
        let back = lsp.references(&uri, from_site.0, from_site.1, false);
        assert_eq!(
            starts(&back),
            sites,
            "references from {line}:{ch}: {back:?}"
        );
    }

    let edits = rename_edits(&lsp.rename(&uri, 2, 11, "OpenBrowser"));
    let edited: BTreeSet<(i64, i64)> = edits
        .get(&uri)
        .into_iter()
        .flatten()
        .map(|e| {
            (
                e["range"]["start"]["line"].as_i64().unwrap(),
                e["range"]["start"]["character"].as_i64().unwrap(),
            )
        })
        .collect();
    let mut expected = sites.clone();
    expected.insert((2, 11));
    assert_eq!(edited, expected, "{edits:?}");
}

#[test]
fn only_mymethod_names_the_method_in_86_with_ooutil() {
    // 8.6 core has no `callback`; Tcllib's `oo::util` supplies `mymethod`.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = format!("package require oo::util\n{BODY}");
    lsp.open_ready(&uri, &src);

    let refs = lsp.references(&uri, 2, 11, false);
    assert_eq!(
        starts(&refs),
        MYMETHOD_SITES.into_iter().collect::<BTreeSet<_>>(),
        "{refs:?}"
    );
    let command = lens_on_line(&mut lsp, &uri, 2);
    let title = command["title"].as_str().unwrap_or_default();
    assert_eq!(
        title.trim_start_matches("at least "),
        "2 references",
        "{command:?}"
    );
}
