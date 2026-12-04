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
mod commands;
mod variables;

#[test]
fn rename_edit_plan_refuses_conflicts_before_utf16_publication() {
    use tcl_lexer::Span;
    let source = "αbc def";
    let index = LineIndex::new(source);
    let edit = |start, end, text: &str| PendingRenameEdit {
        span: Span::new(start, end),
        new_text: text.to_owned(),
    };
    let same = edit(0, 3, "x");
    let accepted = finish_rename_edits(
        source,
        &index,
        vec![same.clone(), edit(5, 8, "y"), same.clone()],
    )
    .unwrap();
    assert_eq!(accepted.len(), 2);
    assert_eq!(accepted[0].range.end_character, 2);
    assert_eq!(accepted[0].new_text, "x");
    assert!(finish_rename_edits(source, &index, vec![same.clone(), edit(0, 3, "z")]).is_err());
    assert!(finish_rename_edits(source, &index, vec![same.clone(), edit(2, 4, "x")]).is_err());
    assert!(finish_rename_edits(source, &index, vec![edit(0, 8, "x"), same]).is_err());
    assert!(finish_rename_edits(source, &index, vec![edit(1, 3, "x")]).is_err());
    assert!(finish_rename_edits(source, &index, vec![edit(5, 9, "x")]).is_err());
    assert!(finish_rename_edits(source, &index, vec![edit(2, 2, "x")]).is_err());
    assert_eq!(
        finish_rename_edits(source, &index, vec![edit(2, 3, "x"), edit(3, 4, "y")])
            .unwrap()
            .len(),
        2
    );
}

// safety gating

#[test]
fn is_safe_symbol_name_accepts_canonical_identifiers() {
    assert!(is_safe_symbol_name("foo"));
    assert!(is_safe_symbol_name("Foo"));
    assert!(is_safe_symbol_name("_underscore"));
    assert!(is_safe_symbol_name("a1"));
    assert!(is_safe_symbol_name("snake_case_42"));
}

#[test]
fn is_safe_symbol_name_rejects_invalid_shapes() {
    assert!(!is_safe_symbol_name(""), "empty name should be invalid");
    assert!(!is_safe_symbol_name("1leading_digit"));
    assert!(!is_safe_symbol_name("has space"));
    assert!(!is_safe_symbol_name("has-dash"));
    assert!(!is_safe_symbol_name("has::colon"));
    assert!(!is_safe_symbol_name("with$dollar"));
    // Tcl-valid but rename-rejects (forces editor to refuse
    // partially-edited symbols).
    assert!(!is_safe_symbol_name("dotted.name"));
}

// Exercise the lexer span and whole-reference spelling contracts together.
pub(super) fn build_var_ref_replacement(
    source: &str,
    span: tcl_lexer::Span,
    new_tail: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<String> {
    if source.as_bytes().get(span.start() as usize) != Some(&b'$') {
        return None;
    }
    let original =
        tcl_lexer::scan_var_ref(source.as_bytes(), span.start() as usize, config).ok()??;
    let whole = tcl_lexer::Span::new(span.start(), u32::try_from(original.next).ok()?);
    if span != whole
        && Some(span) != original.source_span(source.as_bytes(), span.start() as usize, 0)
    {
        return None;
    }
    let text = source.get(whole.as_range())?;
    tcl_syntax::naming::variable_source_reference_with_tail(text, new_tail, config)
}
