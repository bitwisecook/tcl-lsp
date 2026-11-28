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
use tcl_compiler::analyser::Analyser;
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

fn analyse(source: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(source, "tcl8.6").clone()
}

/// Apply every edit's `(range, new_text)` back onto `source` — the
/// same thing an editor does — sorted back-to-front so earlier byte
/// offsets stay valid as later edits are spliced in. Some tests below
/// use this to check the *result*, not just that `new_text` looks
/// right in isolation: a rename edit range short by one byte is
/// invisible to a test that only asserts `new_text` and never applies
/// it.
fn apply_edits(source: &str, edits: &[TextEdit]) -> String {
    let line_index = LineIndex::new(source);
    let mut spans: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| {
            let start = crate::definition::byte_offset_at(
                &line_index,
                source,
                e.range.start_line,
                e.range.start_character,
            ) as usize;
            let end = crate::definition::byte_offset_at(
                &line_index,
                source,
                e.range.end_line,
                e.range.end_character,
            ) as usize;
            (start, end, e.new_text.as_str())
        })
        .collect();
    spans.sort_by_key(|s| std::cmp::Reverse(s.0));
    let mut result = source.to_string();
    for (start, end, new_text) in spans {
        result.replace_range(start..end, new_text);
    }
    result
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
