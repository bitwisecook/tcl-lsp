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

use super::*;

// split_array_ref.

#[test]
fn split_array_ref_basic() {
    assert_eq!(split_array_ref("arr(key)"), Some(("arr", "key")));
}

#[test]
fn split_array_ref_no_parens() {
    assert_eq!(split_array_ref("scalar"), None);
}

#[test]
fn split_array_ref_nested() {
    assert_eq!(split_array_ref("arr(${inner})"), Some(("arr", "${inner}")));
}

/// The owner's edge cases hold through this facade:
/// both halves may be empty, and a `(` with nothing closing it is not a
/// reference. A local re-spelling that adds a "base must be non-empty"
/// test would silently demote `set (x) 5` to a scalar.
#[test]
fn split_array_ref_matches_the_owners_edges() {
    assert_eq!(split_array_ref("(x)"), Some(("", "x")));
    assert_eq!(split_array_ref("arr()"), Some(("arr", "")));
    assert_eq!(split_array_ref("()"), Some(("", "")));
    assert_eq!(split_array_ref(")"), None);
    assert_eq!(split_array_ref("a(b"), None);
    assert!(is_array_ref("(x)"));
}

// is_array_ref, is_qualified.

#[test]
fn is_array_ref_yes() {
    assert!(is_array_ref("a(1)"));
}

#[test]
fn is_array_ref_no() {
    assert!(!is_array_ref("x"));
}

#[test]
fn is_qualified_yes() {
    assert!(is_qualified("::foo"));
    assert!(is_qualified("n::foo"));
    assert!(is_qualified("k\0n::foo"));
}

#[test]
fn is_qualified_no() {
    assert!(!is_qualified("foo"));
    assert!(!is_qualified("a(k::z)"));
}

// parse_simple_var_ref.

#[test]
fn parse_simple_var_ref_basic() {
    assert_eq!(
        parse_simple_var_ref("${x}", tcl_dialect::BracedVarStyle::default()),
        Some("x")
    );
}

#[test]
fn parse_simple_var_ref_qualified() {
    assert_eq!(
        parse_simple_var_ref("${::foo}", tcl_dialect::BracedVarStyle::default()),
        Some("::foo")
    );
}

#[test]
fn parse_simple_var_ref_nested() {
    assert_eq!(
        parse_simple_var_ref("${::a(${::a(1)})}", tcl_dialect::BracedVarStyle::default()),
        Some("::a(${::a(1)})")
    );
}

#[test]
fn parse_simple_var_ref_bare_dollar() {
    assert_eq!(
        parse_simple_var_ref("$x", tcl_dialect::BracedVarStyle::default()),
        None
    );
}

#[test]
fn parse_simple_var_ref_no_close() {
    assert_eq!(
        parse_simple_var_ref("${x", tcl_dialect::BracedVarStyle::default()),
        None
    );
}

// is_integer_literal.

#[test]
fn integer_literal_positive() {
    assert!(is_integer_literal("42"));
}

#[test]
fn integer_literal_negative() {
    assert!(is_integer_literal("-7"));
}

#[test]
fn integer_literal_non_integer() {
    assert!(!is_integer_literal("abc"));
    assert!(!is_integer_literal(""));
}
