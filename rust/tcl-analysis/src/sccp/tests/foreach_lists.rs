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

//! `foreach` iteration values: literal lists, nested braces and lists resolved through the lattice.

use super::*;

#[test]
fn extract_foreach_elements_literal_list() {
    // `list_text` is already delimiter-stripped by the segmenter, matching
    // the shape `foreach v {a b c}`'s `list_arg` is built in: the word's
    // own `{…}` is gone, leaving plain whitespace-separated text.
    assert_eq!(
        extract_foreach_elements("a b c", tcl_syntax::word_rules::WordValueRules::TCL),
        Some(vec!["a".into(), "b".into(), "c".into()])
    );
}

#[test]
fn extract_foreach_elements_rejects_substitutions() {
    assert_eq!(
        extract_foreach_elements("$lst", tcl_syntax::word_rules::WordValueRules::TCL),
        None
    );
    assert_eq!(
        extract_foreach_elements("[list a b c]", tcl_syntax::word_rules::WordValueRules::TCL),
        None
    );
}

#[test]
fn extract_foreach_elements_splits_nested_braces_as_tcl_list() {
    // `a {b c} d` is a three-element Tcl list — `a`, `b c`, `d` — not the
    // four whitespace runs `a`, `{b`, `c}`, `d`. A naive `split_ascii_whitespace`
    // corrupted the CONSTSET; the list-aware split fixes it.
    assert_eq!(
        extract_foreach_elements("a {b c} d", tcl_syntax::word_rules::WordValueRules::TCL),
        Some(vec!["a".into(), "b c".into(), "d".into()])
    );
    // Backslash-escaped whitespace groups an element too: `a\ b c` is two
    // elements `a b` and `c`.
    assert_eq!(
        extract_foreach_elements("a\\ b c", tcl_syntax::word_rules::WordValueRules::TCL),
        Some(vec!["a b".into(), "c".into()])
    );
}

#[test]
fn extract_foreach_elements_empty_list_returns_empty() {
    assert_eq!(
        extract_foreach_elements("", tcl_syntax::word_rules::WordValueRules::TCL),
        Some(Vec::new())
    );
}

// `list_text` already has its outer
// `foreach`-word delimiter removed by the segmenter (see
// `Statement::Foreach::list_arg`'s construction in
// `lowering::structured`), so a value that itself starts with `{` / `"`
// is a *nested* list element, not a delimiter to peel a second time.
#[test]
fn extract_foreach_elements_single_element_braced_list_not_double_stripped() {
    // Source `foreach v {{a b c}}`: the segmenter strips the word's own
    // outer `{…}`, leaving the single-element list `{a b c}` as
    // `list_text`. Splitting it as a Tcl list yields the one element
    // `a b c`, not the three whitespace-separated words `a`, `b`, `c`
    // a second brace-strip-then-split would wrongly produce.
    assert_eq!(
        extract_foreach_elements("{a b c}", tcl_syntax::word_rules::WordValueRules::TCL),
        Some(vec!["a b c".into()])
    );
}

#[test]
fn extract_foreach_elements_two_braced_elements_not_double_stripped() {
    // Source `foreach v {{a b} {c d}}`: `list_text` is `{a b} {c d}`.
    // The pre-fix double-strip peeled the text's own outer `{`/`}` too,
    // yielding the corrupted split `a`, `b}`, `{c`, `d` (lenient split of
    // `a b} {c d`). The correct split is the two nested-list elements.
    assert_eq!(
        extract_foreach_elements("{a b} {c d}", tcl_syntax::word_rules::WordValueRules::TCL),
        Some(vec!["a b".into(), "c d".into()])
    );
}

#[test]
fn extract_foreach_elements_quoted_word_already_delimiter_stripped() {
    // Source `foreach v "a b c"`: the segmenter strips the word's own
    // `"…"` delimiters the same way it strips `{…}`, so `list_text` is
    // plain `a b c` — no quote handling is needed (or wanted) here.
    assert_eq!(
        extract_foreach_elements("a b c", tcl_syntax::word_rules::WordValueRules::TCL),
        Some(vec!["a".into(), "b".into(), "c".into()])
    );
}
