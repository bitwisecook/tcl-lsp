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

//! The arguments Tcl delivers for a call whose written words include `{*}`.

use tcl_lexer::{LexerConfig, Token, TokenType};
use tcl_syntax::word_rules::WordValueRules;

/// A call's arguments with every `{*}` over a literal list replaced by that
/// list's elements. A computed expansion supplies any number of words, so it
/// stays as written and the positions from it on are unknown.
pub(in crate::analyser) struct DeliveredWords {
    pub args: Vec<String>,
    /// The written word that supplies each argument.
    pub tokens: Vec<Token>,
    /// The index of that written word.
    pub written: Vec<usize>,
    known: usize,
}

impl DeliveredWords {
    /// Read `args`, whose `{*}` marks are `expanded`. `None` when no word is
    /// expanded, so the written words are the delivered ones.
    pub fn read(
        args: &[String],
        tokens: &[Token],
        expanded: &[bool],
        config: &LexerConfig,
    ) -> Option<Self> {
        if !expanded.contains(&true) {
            return None;
        }
        let rules = WordValueRules::from_config(config);
        let mut words = Self {
            args: Vec::with_capacity(args.len()),
            tokens: Vec::with_capacity(args.len()),
            written: Vec::with_capacity(args.len()),
            known: usize::MAX,
        };
        for (index, (text, &token)) in args.iter().zip(tokens).enumerate() {
            if expanded.get(index) != Some(&true) {
                words.push(text.clone(), token, index);
                continue;
            }
            let value = matches!(token.kind, TokenType::Esc | TokenType::Str)
                .then(|| {
                    crate::value_transfer::recorded_word_value(
                        text,
                        token.kind == TokenType::Str,
                        config,
                    )
                })
                .flatten();
            let elements = value
                .as_deref()
                .and_then(|value| rules.split_list(value).ok());
            if let Some(elements) = elements {
                for element in elements {
                    words.push(element.into_owned(), token, index);
                }
            } else {
                words.known = words.known.min(words.args.len());
                words.push(text.clone(), token, index);
            }
        }
        Some(words)
    }

    fn push(&mut self, text: String, token: Token, index: usize) {
        self.args.push(text);
        self.tokens.push(token);
        self.written.push(index);
    }

    /// How many leading arguments have a known position.
    pub fn known(&self) -> usize {
        self.known.min(self.args.len())
    }

    /// Whether every argument is known.
    pub fn is_complete(&self) -> bool {
        self.known() == self.args.len()
    }
}
