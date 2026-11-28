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

//! The receiver and method word at the cursor, and `next`/`nextto` targets.

use super::*;

#[test]
fn instance_method_at_cursor_detects_dollar_head() {
    let src = "$d bark\n";
    let got = instance_method_at_cursor(src, 0, 4, tcl_lexer::LexerConfig::default());
    assert_eq!(got, Some(("d".to_string(), "bark".to_string(), true)));
}

#[test]
fn instance_method_var_decoration_vectors_keep_unclosed_braces() {
    assert_eq!(
        instance_method_at_cursor("${x} bark\n", 0, 5, tcl_lexer::LexerConfig::default()),
        Some(("x".to_string(), "bark".to_string(), true))
    );
    assert_eq!(
        instance_method_at_cursor("$x bark\n", 0, 3, tcl_lexer::LexerConfig::default()),
        Some(("x".to_string(), "bark".to_string(), true))
    );
    assert_eq!(
        instance_method_at_cursor("$arr(idx) bark\n", 0, 10, tcl_lexer::LexerConfig::default()),
        Some(("arr(idx)".to_string(), "bark".to_string(), true))
    );
    assert_eq!(
        instance_method_at_cursor("$::a:::b bark\n", 0, 9, tcl_lexer::LexerConfig::default()),
        Some(("::a:::b".to_string(), "bark".to_string(), true))
    );
    assert_eq!(
        instance_method_at_cursor("$foo::: bark\n", 0, 9, tcl_lexer::LexerConfig::default()),
        Some(("foo:::".to_string(), "bark".to_string(), true))
    );
    // The malformed source is tokenised before this feature sees it;
    // assert the shared codec's contract directly, while the following
    // feature-level test proves it cannot resolve the real `x` object.
    assert_eq!(tcl_syntax::naming::var_reference("${x"), "{x");
}

#[test]
fn instance_method_at_cursor_reports_bare_head_as_non_dollar() {
    // `foo bark` — a bare-word receiver (an object command); reported
    // with `is_dollar == false`.  Whether it actually resolves to a
    // class is decided later by `logical_receiver_candidate_at`.
    let src = "foo bark\n";
    assert_eq!(
        instance_method_at_cursor(src, 0, 5, tcl_lexer::LexerConfig::default()),
        Some(("foo".to_string(), "bark".to_string(), false))
    );
}

#[test]
fn instance_method_at_cursor_extracts_a_substituted_head_verbatim() {
    // `[x] bark` — a command-substitution head is not a bare object
    // command, but this function only extracts the receiver text;
    // whether `[x]` names anything a caller can resolve is a semantic
    // question answered downstream by the original selected descriptor, not here. Rejecting every bracketed head
    // outright would also reject `[self]` / `[self object]`, TclOO's own
    // same-object dispatch spelling.
    let src = "[x] bark\n";
    assert_eq!(
        instance_method_at_cursor(src, 0, 5, tcl_lexer::LexerConfig::default()),
        Some(("[x]".to_string(), "bark".to_string(), false))
    );
}

#[test]
fn instance_method_at_cursor_extracts_a_self_receiver_head_with_brackets_intact() {
    // `[self] m`. The brackets must survive
    // extraction: `parse_command_substitution` (and so
    // `original_internal_dispatch`) requires them.
    let src = "[self] mrun\n";
    assert_eq!(
        instance_method_at_cursor(src, 0, 8, tcl_lexer::LexerConfig::default()),
        Some(("[self]".to_string(), "mrun".to_string(), false))
    );
}

#[test]
fn instance_method_at_cursor_still_rejects_a_malformed_bracket_head() {
    // A stray, unmatched `]` with no opening `[` in scope is not a
    // well-formed command substitution and not a bare identifier
    // either, so it is rejected.
    let src = "x] bark\n";
    assert_eq!(
        instance_method_at_cursor(src, 0, 4, tcl_lexer::LexerConfig::default()),
        None
    );
}

// Method names with non-identifier characters.
// Oracle (tclsh 8.6.14 + 9.0.4): `method with-dash`, `method a.b`, and
// TIP 558's `<ReadProp-x>` / `<WriteProp-x>` all dispatch for real.

#[test]
fn instance_method_at_cursor_keeps_a_hyphenated_method_name_whole() {
    // TP — `-` is part of the method word, not a boundary.
    let src = "$d with-dash\n";
    assert_eq!(
        instance_method_at_cursor(src, 0, 8, tcl_lexer::LexerConfig::default()),
        Some(("d".to_string(), "with-dash".to_string(), true))
    );
}

#[test]
fn instance_method_at_cursor_keeps_an_angle_bracketed_method_name_whole() {
    // TP — the TIP 558 property-accessor shape, cursor inside the name.
    let src = "my <ReadProp-colour>\n";
    assert_eq!(
        instance_method_at_cursor(src, 0, 8, tcl_lexer::LexerConfig::default()),
        Some(("my".to_string(), "<ReadProp-colour>".to_string(), false))
    );
}

#[test]
fn instance_method_at_cursor_keeps_a_dotted_method_name_whole() {
    // TP — `method a.b` dispatches in real Tcl; `.` is not a boundary.
    let src = "$d a.b\n";
    assert_eq!(
        instance_method_at_cursor(src, 0, 4, tcl_lexer::LexerConfig::default()),
        Some(("d".to_string(), "a.b".to_string(), true))
    );
}

#[test]
fn instance_method_at_cursor_rejects_subtraction_in_an_expression() {
    // TN — `$x-1` is arithmetic. The whole `x-1` run is one word whose
    // head slice is a bare `$`, so nothing dispatches.
    let src = "expr {$x-1}\n";
    assert_eq!(
        instance_method_at_cursor(src, 0, 8, tcl_lexer::LexerConfig::default()),
        None
    );
    assert_eq!(
        instance_method_at_cursor(src, 0, 9, tcl_lexer::LexerConfig::default()),
        None
    );
}

#[test]
fn instance_method_at_cursor_rejects_a_bare_comparison_operator() {
    // TN — `expr {$a < $b}` must not read as `$a` dispatching `<`:
    // the word carries no alphanumeric content.
    let src = "expr {$a < $b}\n";
    assert_eq!(
        instance_method_at_cursor(src, 0, 9, tcl_lexer::LexerConfig::default()),
        None
    );
}
