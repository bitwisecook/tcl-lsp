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
fn handle_set_defines_variable() {
    let a = analysed("set x 1\n");
    assert!(a.result.global_scope.variables.contains_key("x"));
    assert!(a.result.global_scope.variables["x"].warn_if_unused);
}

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

// `incr` / `append` / `lappend` / `dict` — bound by role

#[test]
fn incr_binds_its_target_by_role() {
    let a = analysed("incr counter\n");
    assert!(a.result.global_scope.variables.contains_key("counter"));
    // A read-modify-write target is read before it is written, so the
    // binding is a side effect, never a "set but unused" write.
    assert!(!a.result.global_scope.variables["counter"].warn_if_unused);
}

#[test]
fn handle_incr_with_amount() {
    let a = analysed("incr counter 5\n");
    assert!(a.result.global_scope.variables.contains_key("counter"));
    assert!(!a.result.global_scope.variables.contains_key("5"));
}

#[test]
fn a_written_array_element_binds_its_array_and_a_computed_name_binds_nothing() {
    // `incr hits($word)` writes an element of `hits` whatever the key;
    // `append $name x` and `incr $count` write a variable no static name
    // spells.
    let a = analysed(
        "set word k\nincr hits($word)\nset name v\nappend $name x\n\
             set count n\nset n 1\nincr $count\nlappend items x\n",
    );
    assert!(a.result.global_scope.variables.contains_key("hits"));
    assert!(a.result.global_scope.variables.contains_key("items"));
    assert!(!a.result.global_scope.variables.contains_key("v"));
    assert!(!a.result.global_scope.variables.contains_key("$name"));
    assert!(!a.result.global_scope.variables.contains_key("$count"));
}

#[test]
fn dict_for_and_dict_update_bind_their_loop_variables_by_role() {
    let a = analysed("set d {}\ndict for {k v} $d {}\ndict update d key w {}\n");
    for name in ["k", "v", "w"] {
        assert!(
            a.result.global_scope.variables.contains_key(name),
            "{name}: {:?}",
            a.result.global_scope.variables.keys().collect::<Vec<_>>()
        );
    }
    // Neither the key word nor the dictionary variable is a loop variable.
    assert!(!a.result.global_scope.variables.contains_key("key"));
}
