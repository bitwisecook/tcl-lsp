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

use super::{SymbolMap, remap_line_references, unminify_error};
use std::collections::BTreeMap;

#[test]
fn unminify_error_round_trips_via_symbol_map() {
    // The compact tier renames nothing until a shared rename planner exists,
    // so the map an earlier minification would have reported is built here.
    let mut sym = SymbolMap::default();
    sym.procs.insert("greet".to_owned(), "a".to_owned());
    sym.variables.insert(
        "::greet".to_owned(),
        BTreeMap::from([("name".to_owned(), "a".to_owned())]),
    );
    // Procs win the bare-name reverse entry, so `a` -> `greet`.
    assert_eq!(
        unminify_error("can't read \"a\": no such variable", &sym),
        "can't read \"greet\": no such variable",
    );
    assert_eq!(
        unminify_error("invalid command name \"a\"", &sym),
        "invalid command name \"greet\"",
    );
}

#[test]
fn remap_line_references_maps_proportionally() {
    let orig = "proc f {} {\n    set x 1\n    set y 2\n    set z 3\n}\n";
    let mini = "proc f {} {set x 1;set y 2;set z 3}";
    // min_commands = 3; line 2 -> proportional original line 3.
    assert_eq!(
        remap_line_references("error at line 2", mini, orig),
        "error at line 3 (minified line 2)",
    );
}

#[test]
fn remap_line_references_procline_single_pass() {
    let orig = "proc f {} {\n    set x 1\n    set y 2\n    set z 3\n}\n";
    let mini = "proc f {} {set x 1;set y 2;set z 3}";
    // Single pass: line 3 -> 5.
    assert_eq!(
        remap_line_references("(procedure \"f\" line 3)", mini, orig),
        "(procedure \"f\" line 5, minified line 3)",
    );
}

#[test]
fn unminify_error_parse_round_trip() {
    let mut sym = SymbolMap::default();
    sym.procs.insert("greet".to_owned(), "a".to_owned());
    let text = sym.format();
    let parsed = SymbolMap::parse(&text);
    assert_eq!(parsed.procs.get("greet").map(String::as_str), Some("a"));
    assert_eq!(
        unminify_error("calling $a now", &parsed),
        "calling $greet now"
    );
}

#[test]
fn report_scope_collisions_preserve_every_selected_mapping() {
    let first = BTreeMap::from([("longfirst".to_owned(), "a".to_owned())]);
    let second = BTreeMap::from([("longsecond".to_owned(), "b".to_owned())]);
    let map = SymbolMap {
        variables: BTreeMap::from([
            ("::same".to_owned(), first),
            ("::same [source 2]".to_owned(), second.clone()),
            ("::same [source 3]".to_owned(), second),
        ]),
        ..SymbolMap::default()
    };
    assert_eq!(SymbolMap::parse_structured(&map.format()), Ok(map));
}
