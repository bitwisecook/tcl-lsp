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

//! Class factories: registry definers, user metaclass overrides and the members a manufacturer splices in.

use super::*;

#[test]
fn manufacturer_prologue_components_keep_original_reference_and_group_geometry() {
    for (source, expected) in [
        ("next $a:b", vec!["a", "opaque"]),
        ("next ${a:b}", vec!["a:b"]),
        ("next {$body}", vec!["opaque"]),
        (
            "next \"[list superclass {a]b}]\\;$body\"",
            vec!["group", "separator", "body"],
        ),
    ] {
        let image = tcl_lexer::SourceImage::document(source);
        let config = tcl_lexer::LexerConfig::default();
        let plan = tcl_lexer::native_script_words_in(
            image,
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let observed = prologue_pieces(&plan.commands[0].words[1]);
        let labels = observed
            .iter()
            .map(|piece| match piece {
                ProloguePiece::VarRead(name) => *name,
                ProloguePiece::Separator => "separator",
                ProloguePiece::Substitution(_) => "group",
                ProloguePiece::Opaque => "opaque",
            })
            .collect::<Vec<_>>();
        assert_eq!(labels, expected, "{source}");
    }
}

#[test]
fn factory_splices_keep_original_list_data_geometry_and_grammar() {
    let member = FactoryMember {
        words: vec![FactoryWord::CallerSplice(0)],
    };
    for (source, expected) in [
        ("maker {A B}", Some(vec!["A", "B"])),
        (
            "maker {A $literal [data]}",
            Some(vec!["A", "$literal", "[data]"]),
        ),
        (r"maker {escaped\ name}", Some(vec!["escaped name"])),
        ("maker {}", Some(Vec::new())),
        ("maker $dynamic", None),
        ("maker {*}{one two}", None),
        (r"maker {\uD800}", None),
        ("maker {one \"two}", None),
    ] {
        let config = tcl_lexer::LexerConfig {
            expand_syntax: true,
            ..tcl_lexer::LexerConfig::default()
        };
        let plan = tcl_lexer::native_script_words_in(
            tcl_lexer::SourceImage::document(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let original = &plan.commands[0].words[1..];
        let result = resolve_factory_member(&member, Some(original));
        assert_eq!(
            result.as_ref().map(|member| member
                .texts
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()),
            expected,
            "{source}"
        );
        if let Some(result) = result {
            let content = original[0].content_span().unwrap();
            assert_eq!(result.texts.len(), result.argv.len());
            assert!(
                result
                    .argv
                    .iter()
                    .all(|token| content.start() <= token.span.start()
                        && token.span.end() <= content.end())
            );
        }
        assert!(
            resolve_factory_member(&member, None).is_none(),
            "a report-only caller cannot donate an empty splice"
        );
    }
}
