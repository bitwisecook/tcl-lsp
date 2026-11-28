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

//! `set`, `incr`, loop variables and the other variables a command writes.

use super::*;

#[test]
fn handle_set_tracks_single_token_literal_value() {
    let a = analysed("set x hello\n");
    assert_eq!(
        a.const_strings
            .get(&Vec::new())
            .and_then(|values| values.get("x"))
            .map(|(value, _)| value.as_str()),
        Some("hello")
    );
}

#[test]
fn handle_set_tracks_braced_string_value() {
    let a = analysed("set x {hello world}\n");
    assert_eq!(
        a.const_strings
            .get(&Vec::new())
            .and_then(|values| values.get("x"))
            .map(|(value, _)| value.as_str()),
        Some("hello world")
    );
}

#[test]
fn handle_set_clears_const_string_for_interpolated_value() {
    // Re-assigning a value no literal spells clears the constant.
    let a = analysed("set x old\nset x [gets stdin]\n");
    assert_eq!(
        a.const_strings
            .get(&Vec::new())
            .and_then(|values| values.get("x"))
            .map(|(value, _)| value.as_str()),
        None
    );
}

/// A literal value word is recorded as Tcl reads it: the
/// `CellWrite` evaluation cooks a bare or quoted token, so `set p
/// "a\\d"` holds `a\d` — tclsh 8.4.20 to 9.1b0 print `a\d`.
#[test]
fn a_literal_value_word_is_recorded_as_tcl_reads_it() {
    let a = analysed("set p \"a\\\\d\"\n");
    assert_eq!(
        a.const_strings
            .get(&Vec::new())
            .and_then(|values| values.get("p"))
            .map(|(value, _)| value.as_str()),
        Some("a\\d")
    );
}
