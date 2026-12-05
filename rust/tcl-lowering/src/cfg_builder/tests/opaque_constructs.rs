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

//! Constructs kept opaque: `catch` and `try` that stay one statement, their body effects and frozen loops.

use super::*;

#[test]
fn drop_word_keeps_structured_words_aligned() {
    let tokens = CommandTokens::from_lossy_parts(
        vec![Span::new(0, 4), Span::new(5, 8), Span::new(9, 13)],
        vec!["dict".into(), "for".into(), "body".into()],
        vec![TokenType::Esc, TokenType::Esc, TokenType::Str],
        vec![true, true, true],
        Vec::new(),
        None,
    );
    let dropped = drop_word(&tokens, 1);
    assert_eq!(dropped.argv_texts, vec!["dict", "body"]);
    assert!(dropped.words_align_with_argv_text());
    assert_eq!(dropped.words()[1].legacy_text(), "body");
}

#[test]
fn dedup_preserves_order() {
    let mut v = vec!["a".into(), "b".into(), "a".into(), "c".into(), "b".into()];
    dedup_preserve_order(&mut v);
    assert_eq!(v, vec!["a", "b", "c"]);
}
