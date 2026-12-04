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

#[test]
fn original_bare_script_geometry_keeps_actual_text_and_value_boundaries() {
    for (source, expected) in [
        ("if 1 break", Some("break")),
        ("if 1 $", Some("$")),
        ("if 1 \"break\"", Some("break")),
        ("if 1 $body", None),
        ("if 1 prefix[body]", None),
        (r"if 1 escaped\ body", None),
        (r#"if 1 "br\u0065ak""#, None),
        ("if 1 {*}{break}", None),
    ] {
        let config = LexerConfig {
            expand_syntax: true,
            ..LexerConfig::default()
        };
        let plan = tcl_lexer::native_script_words_in(
            SourceImage::document(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let word = &plan.commands[0].words[2];
        let geometry = original_word_script_body_geometry(word);
        assert_eq!(
            geometry
                .as_ref()
                .map(|body| source.get(body.content.as_range()).unwrap()),
            expected,
            "{source}"
        );
        if let Some(geometry) = geometry {
            assert_eq!(&geometry.container, word);
            assert_eq!(geometry.container.config(), config);
            assert!(
                word.span().start() <= geometry.content.start()
                    && geometry.content.end() <= word.span().end()
            );
        }
    }
}
