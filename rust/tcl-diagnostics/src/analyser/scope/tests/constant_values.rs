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

//! Constant strings: the Logical lookup through frames and namespaces, and the per-scope tables.

use super::*;

#[test]
fn set_const_string_retains_the_value() {
    let mut a = Analyser::new();
    a.set_const_string("x", "hello".to_string(), span(0, 5), &[]);
    assert_eq!(
        a.const_strings
            .get(&Vec::new())
            .and_then(|values| values.get("x"))
            .map(|(value, _)| value.as_str()),
        Some("hello")
    );
}

#[test]
fn const_string_tables_keep_independent_values() {
    let mut a = make_analyser_with_namespace("ns1");
    a.set_const_string("x", "outer".to_string(), span(0, 5), &[]);
    a.set_const_string("x", "inner".to_string(), span(10, 15), &[0]);
    assert_eq!(
        a.const_strings
            .get(&vec![0])
            .and_then(|values| values.get("x"))
            .map(|(value, _)| value.as_str()),
        Some("inner")
    );
    assert_eq!(
        a.const_strings
            .get(&Vec::new())
            .and_then(|values| values.get("x"))
            .map(|(value, _)| value.as_str()),
        Some("outer")
    );
}

#[test]
fn clear_const_string_removes_entry() {
    let mut a = Analyser::new();
    a.set_const_string("x", "hello".to_string(), span(0, 5), &[]);
    a.clear_const_string("x", &[]);
    assert_eq!(
        a.const_strings
            .get(&Vec::new())
            .and_then(|values| values.get("x"))
            .map(|(value, _)| value.as_str()),
        None
    );
}

#[test]
fn const_string_table_starts_empty() {
    let a = Analyser::new();
    assert_eq!(
        a.const_strings
            .get(&Vec::new())
            .and_then(|values| values.get("x"))
            .map(|(value, _)| value.as_str()),
        None
    );
}
