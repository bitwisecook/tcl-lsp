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

//! Command heads: computed and variable heads, operators, keywords, the default-library modifier and qualified names.

use super::*;

#[test]
fn original_keyword_contents_preserve_literal_closing_bytes() {
    let config = tcl_lexer::LexerConfig::for_profile(Some(tcl()));
    for (source, expected) in [
        ("{else{}}", "else{}"),
        ("\"else}\"", "else}"),
        ("{else}", "else"),
    ] {
        let plan = tcl_lexer::native_script_words_in(
            tcl_lexer::SourceImage::document(source),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let word = &plan.commands[0].words[0];
        let token = word.tokens()[0];
        assert_eq!(
            keyword_operand_content(source, token, Some(word), config)
                .unwrap()
                .1,
            expected
        );
        assert!(keyword_operand_content("foreign", token, Some(word), config).is_none());
    }
}
