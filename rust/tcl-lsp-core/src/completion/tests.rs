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

mod argument_values;
mod commands;
mod methods;
#[test]
fn dollar_trigger_at_eol_returns_partial() {
    let (trigger, partial) = variable_trigger("set x $", 0, 7).unwrap();
    assert_eq!(trigger, '$');
    assert_eq!(partial, "");
}

#[test]
fn dollar_trigger_with_partial_name() {
    let (trigger, partial) = variable_trigger("set y $foo", 0, 10).unwrap();
    assert_eq!(trigger, '$');
    assert_eq!(partial, "foo");
}

#[test]
fn brace_trigger_recognised() {
    let (trigger, partial) = variable_trigger("set y ${ba", 0, 10).unwrap();
    assert_eq!(trigger, '{');
    assert_eq!(partial, "ba");
}

#[test]
fn space_resets_trigger_context() {
    // The `$` is followed by a space + new identifier — no
    // variable trigger active at the cursor.
    assert!(variable_trigger("set $ ab", 0, 8).is_none());
}

// The shared candidate filter (prefix path + fuzzy fallback).

#[test]
fn filter_candidates_prefix_path_keeps_input_order() {
    let FilteredCandidates { candidates, fuzzy } =
        filter_candidates("alpha", vec!["delta", "alpha", "beta", "alphabet"], |n| *n);
    assert!(!fuzzy);
    assert_eq!(candidates, vec!["alpha", "alphabet"]);
}

#[test]
fn filter_candidates_empty_partial_keeps_everything() {
    let FilteredCandidates { candidates, fuzzy } = filter_candidates("", vec!["b", "a"], |n| *n);
    assert!(!fuzzy);
    assert_eq!(candidates, vec!["b", "a"]);
}

#[test]
fn filter_candidates_no_fallback_for_one_char_fragment() {
    let FilteredCandidates { candidates, fuzzy } =
        filter_candidates("q", vec!["set", "puts"], |n| *n);
    assert!(!fuzzy);
    assert_eq!(candidates, [] as [&str; 0]);
}

#[test]
fn filter_candidates_fuzzy_ranks_by_distance_then_name() {
    // No candidate prefix-matches `abcdef`; `zbcdef` is one edit
    // away, `abcdxy` two — distance outranks the name order.
    let FilteredCandidates { candidates, fuzzy } =
        filter_candidates("abcdef", vec!["abcdxy", "zbcdef", "qqqqqq"], |n| *n);
    assert!(fuzzy);
    assert_eq!(candidates, vec!["zbcdef", "abcdxy"]);
}

#[test]
fn filter_candidates_fuzzy_cap_respected() {
    // Nine candidates all one edit from `az` — the fallback caps
    // at MAX_FUZZY_SUGGESTIONS, keeping the name-order head.
    let names = vec!["aa", "ab", "ac", "ad", "ae", "af", "ag", "ah", "ai"];
    let FilteredCandidates { candidates, fuzzy } = filter_candidates("az", names, |n| *n);
    assert!(fuzzy);
    assert_eq!(candidates.len(), MAX_FUZZY_SUGGESTIONS);
    assert_eq!(candidates[0], "aa");
    assert!(!candidates.contains(&"ai"), "cap should drop the tail");
}

#[test]
fn filter_candidates_fuzzy_respects_distance_budget() {
    // `xyzzy` is beyond the scaled edit budget of every candidate.
    let FilteredCandidates { candidates, fuzzy } =
        filter_candidates("xyzzy", vec!["set", "puts"], |n| *n);
    assert!(!fuzzy);
    assert_eq!(candidates, [] as [&str; 0]);
}
