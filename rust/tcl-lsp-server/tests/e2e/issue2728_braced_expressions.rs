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

//! Method references inside braced expressions (#2728).

use crate::common::helpers::*;
use crate::common::{Lsp, unique_uri};
use crate::tcloo_navigation::{all_location_lines, lens_locations, resolve_lens_on_line};

/// #2728: expressions evaluate command substitutions even when the Tcl word
/// containing the expression is braced; ordinary braced data stays inert.
#[test]
fn method_references_reach_command_substitutions_in_braced_expressions_2728() {
    let source = r#"oo::class create myclass {
    variable _globalOptions

    constructor {args} {
        set _globalOptions [list]
    }

    method globalOptions {} {
        return $_globalOptions
    }
}

set class [myclass new]

# The method reference is not detected
if {[llength [$class globalOptions]]} {
    puts "Global options"
}

# The method reference is detected
# $class globalOptions

if {[$class globalOptions] ne {}} {puts yes}
set n [expr {[llength [$class globalOptions]] > 0}]
if "[llength [$class globalOptions]]" {puts yes}
set data {[$class globalOptions]}
"#;
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);

    let refs = lsp.references(&uri, 7, 11, false);
    let actual: std::collections::BTreeSet<_> = locations(&refs)
        .iter()
        .filter(|location| location.uri == uri)
        .map(|location| {
            (
                location.range["start"]["line"].as_u64().unwrap(),
                location.range["start"]["character"].as_u64().unwrap(),
                location.range["end"]["line"].as_u64().unwrap(),
                location.range["end"]["character"].as_u64().unwrap(),
            )
        })
        .collect();
    // Exact nested `if`, direct command substitution in a braced expression,
    // a braced `expr` command, and an unbraced/quoted control. The comment
    // and the bracket text in ordinary braced data are not references.
    let expected = std::collections::BTreeSet::from([
        (15, 21, 15, 34),
        (22, 12, 22, 25),
        (23, 30, 23, 43),
        (24, 21, 24, 34),
    ]);
    assert_eq!(actual, expected, "method call spans: {refs:?}");

    let command = resolve_lens_on_line(&mut lsp, &uri, 7);
    assert_eq!(command["command"], "tcl-lsp.showReferences", "{command:?}");
    let title = command["title"].as_str().unwrap_or_default();
    assert_eq!(
        title.trim_start_matches("at least "),
        "4 references",
        "{command:?}"
    );
    assert_eq!(
        all_location_lines(&lens_locations(&command)),
        all_location_lines(&refs),
        "the lens click and references must agree: {command:?} vs {refs:?}"
    );
}
