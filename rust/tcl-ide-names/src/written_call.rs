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

//! The command around a cursor, read from the text, also while its words are
//! still incomplete.

use tcl_lexer::{LexerConfig, Token, TokenType};
use tcl_registry::definer::{DefinitionBodyGrammar, MemberKind};
use tcl_registry::facts::FactView;
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

use crate::original_oo::instance_completion::completion_gap;

type Grammar = &'static DefinitionBodyGrammar;

/// The command that holds the cursor.
pub struct WrittenCall {
    pub command: SegmentedCommand,
    /// The word the cursor is in, or would start.
    pub word: usize,
    /// The grammar of the definition body the command stands in.
    pub grammar: Option<Grammar>,
    /// The commands before it in that body.
    pub earlier: Vec<SegmentedCommand>,
}

/// Where a cursor stands among commands.
pub enum WrittenPlace {
    Call(Box<WrittenCall>),
    /// Between the commands of a definition body.
    Member(Grammar),
}

/// A script as text, with what its commands' words mean.
#[derive(Clone, Copy)]
pub struct WrittenScript<'a> {
    pub source: &'a str,
    pub registry: FactView<'a>,
    pub config: LexerConfig,
}

impl<'a> WrittenScript<'a> {
    /// The innermost command around `cursor`.
    #[must_use]
    pub fn place_at(&self, cursor: u32) -> Option<WrittenPlace> {
        self.place(cursor, (0, self.source), 0, None)
    }

    /// Follow the script into the word that holds the cursor.
    fn place(
        &self,
        cursor: u32,
        (start, script): (u32, &str),
        depth: u32,
        grammar: Option<Grammar>,
    ) -> Option<WrittenPlace> {
        if tcl_source::limits::MAX_SOURCE_NEST_DEPTH.exceeded(depth) {
            return None;
        }
        let config = if depth == 0 {
            self.config
        } else {
            self.config.nested()
        };
        let between = || grammar.map(WrittenPlace::Member);
        let mut earlier: Vec<SegmentedCommand> =
            segment_commands_with_offset_and_config(script, start, config)
                .into_iter()
                .take_while(|command| command.span.start() <= cursor)
                .collect();
        let Some(command) = earlier.pop() else {
            return between();
        };
        let holds = |start: u32, end: u32| start <= cursor && cursor <= end;
        let word = match command
            .argv
            .iter()
            .position(|token| holds(token.span.start(), token.span.end()))
        {
            Some(word) => word,
            None if completion_gap(
                self.source,
                self.after_closers(command.argv.last()?.span.end()),
                cursor,
                config,
            ) =>
            {
                command.argv.len()
            }
            // The closing delimiter of the last word.
            None => {
                return if cursor > command.span.end() {
                    between()
                } else {
                    None
                };
            }
        };
        let inside = |token: &&Token| token.span.start() < cursor && cursor <= token.span.end();
        if let Some(token) = command
            .all_tokens
            .iter()
            .filter(|token| token.kind == TokenType::Cmd)
            .find(inside)
        {
            return self.place(cursor, self.interior(token)?, depth + 1, None);
        }
        if let Some(token) = command
            .argv
            .get(word)
            .filter(|token| token.kind == TokenType::Str && !token.in_quote)
            .filter(|token| inside(token))
        {
            let inner = self.body_grammar(&command, word, grammar);
            return self.place(cursor, self.interior(token)?, depth + 1, inner);
        }
        Some(WrittenPlace::Call(Box::new(WrittenCall {
            command,
            word,
            grammar,
            earlier,
        })))
    }

    /// `end` moved over the closing delimiters there, which the span of a word
    /// leaves out.
    fn after_closers(&self, end: u32) -> u32 {
        let rest = self.source.as_bytes().iter().skip(end as usize);
        rest.take_while(|byte| matches!(byte, b']' | b'}' | b'"'))
            .fold(end, |end, _| end + 1)
    }

    /// The text inside the delimiters of `token`, with its offset.
    #[must_use]
    pub fn interior(&self, token: &Token) -> Option<(u32, &'a str)> {
        let start = token.span.start() + u32::from(token.content_offset);
        // The span of an empty word reaches over its closing delimiter.
        let end = token.span.end().max(start);
        let text = self.source.get(start as usize..end as usize)?;
        let empty = matches!(text, "}" | "]");
        Some((start, if empty { "" } else { text }))
    }

    /// The grammar of the definition body in `word` of `command`.
    fn body_grammar(
        &self,
        command: &SegmentedCommand,
        word: usize,
        grammar: Option<Grammar>,
    ) -> Option<Grammar> {
        let head = command.name();
        if let Some(grammar) = grammar {
            return (grammar.member(head)?.kind == MemberKind::Wrapper && word == 1)
                .then_some(grammar);
        }
        let last = word + 1 == command.argv.len() && word >= 2;
        last.then(|| self.registry.get(head)?.definition_body)
            .flatten()
    }
}
