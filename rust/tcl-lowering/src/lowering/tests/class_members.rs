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

//! Members lifted out of class definitions: `TclOO`, snit and itcl method units, declared variables and the evidence left by unreadable bodies.

use super::*;

#[test]
fn definition_member_words_use_positioned_source_and_retained_grammar() {
    // Software source projection only: no runtime member or frame grant.
    use tcl_binding::registry_invocation::EffectiveInvocationWord as Word;
    let source = "method {a\\\n  b} \"$name\" {*}$args";
    let config = tcl_lexer::LexerConfig::for_dialect("tcl8.6");
    for (config, expected) in [
        (config, "a b"),
        (
            tcl_lexer::LexerConfig {
                brace_backslash_newline: tcl_dialect::BraceBackslashNewline::Literal,
                ..config
            },
            "a\\\n  b",
        ),
    ] {
        let segment =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .pop()
                .expect("one original member invocation");
        let tokens =
            CommandTokens::from_segmented(&tcl_lexer::SourceMap::new(source), config, &segment);
        assert_eq!(
            statement_words(&tokens, config),
            vec![
                Word::Literal("method".to_owned()),
                Word::Literal(expected.to_owned()),
                Word::Dynamic,
                Word::Expanded,
            ]
        );
    }
}
