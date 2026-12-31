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

//! The commands a selection of lines stands in.
//!
//! A selection can start in the middle of a command or a string. The lines
//! laid out are those of the whole commands it touches, in the innermost
//! script that holds them.

use std::ops::RangeInclusive;

use tcl_lexer::{LineIndex, SourceMap, TokenType};
use tcl_registry::CommandRegistry;

use super::config::FormatterConfig;
use super::engine::{
    ArgKind, MAX_FORMAT_DEPTH, ParsedCommand, case_list_body_index, identify_body_args,
    parse_commands,
};
use super::script_layout::closed_tokens;

/// Whole commands of one script, on lines of their own.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Selected {
    pub(super) lines: RangeInclusive<u32>,
    /// How deep the script is nested, which is the level it is indented at.
    pub(super) level: usize,
}

/// What the search reads: a document and how it is formatted.
pub(super) struct Document<'d> {
    pub(super) source: &'d str,
    pub(super) index: &'d LineIndex,
    pub(super) config: &'d FormatterConfig,
    pub(super) registry: &'d CommandRegistry,
    pub(super) identities: &'d tcl_compiler::realm::CommandBindingRealm,
}

/// A script of the document: its bytes, and its nesting.
struct Script {
    start: u32,
    end: u32,
    level: usize,
}

impl Document<'_> {
    /// The commands that `lines` touches. `None` where the document does not
    /// tokenise.
    pub(super) fn selected(&self, lines: &RangeInclusive<u32>) -> Option<Selected> {
        let whole = Script {
            start: 0,
            end: u32::try_from(self.source.len()).ok()?,
            level: 0,
        };
        self.selected_in(&whole, lines)
    }

    fn line(&self, offset: u32) -> u32 {
        self.index.position_at(offset).line
    }

    /// Whether `line` ends in a backslash that is not itself escaped.
    fn continues(&self, line: u32) -> bool {
        let next = self.index.line_start(line + 1) as usize;
        let text = self.source[..next].trim_end_matches('\n');
        text.len() + 1 == next && (text.len() - text.trim_end_matches('\\').len()) % 2 == 1
    }

    /// The lines that hold nothing but `script`. Its first and last line are
    /// shared with the braces around it.
    fn own_lines(&self, script: &Script) -> RangeInclusive<u32> {
        if script.level == 0 {
            return 0..=self.line(script.end);
        }
        self.line(script.start) + 1..=self.line(script.end).saturating_sub(1)
    }

    fn selected_in(&self, script: &Script, lines: &RangeInclusive<u32>) -> Option<Selected> {
        let own = self.own_lines(script);
        if !(own.contains(lines.start()) && own.contains(lines.end()))
            || MAX_FORMAT_DEPTH.exceeded(u32::try_from(script.level).ok()?)
        {
            return None;
        }
        let text = &self.source[script.start as usize..script.end as usize];
        let sm = SourceMap::new(text);
        let tokens = closed_tokens(text, self.config.lexer_config())?;
        let place =
            |start: u32, end: u32| self.line(script.start + start)..=self.line(script.start + end);
        let mut units: Vec<_> = tokens
            .iter()
            .filter(|token| token.kind == TokenType::Comment)
            .map(|token| place(token.span.start(), token.span.end()))
            .collect();
        for mut command in parse_commands(text, &sm, &tokens).0 {
            let mut words = command.args.iter().flat_map(|arg| &arg.tokens);
            let Some(first) = words.next() else {
                continue;
            };
            let last = words.next_back().unwrap_or(first);
            let unit = place(first.span.start(), last.span.end());
            if unit.start() <= lines.start() && lines.end() <= unit.end() {
                let inner = self
                    .scripts_of(&mut command, script)
                    .iter()
                    .find_map(|inner| self.selected_in(inner, lines));
                if inner.is_some() {
                    return inner;
                }
            }
            units.push(unit);
        }
        let (mut start, mut end) = (*lines.start(), *lines.end());
        loop {
            let before = (start, end);
            for unit in units
                .iter()
                .filter(|unit| *unit.start() <= before.1 && before.0 <= *unit.end())
            {
                start = start.min(*unit.start());
                end = end.max(*unit.end());
            }
            // A backslash at the end of the line above takes this one in.
            if start > *own.start() && self.continues(start - 1) {
                start -= 1;
            }
            if (start, end) == before {
                break;
            }
        }
        (own.contains(&start) && own.contains(&end)).then_some(Selected {
            lines: start..=end,
            level: script.level,
        })
    }

    /// The scripts of `command`, a command of `script`, that the formatter
    /// lays out on lines of their own.
    fn scripts_of(&self, command: &mut ParsedCommand, script: &Script) -> Vec<Script> {
        identify_body_args(command, self.registry, self.identities, script.start);
        let clauses = case_list_body_index(command, self.config, self.registry);
        let mut scripts = Vec::new();
        for (index, arg) in command.args.iter().enumerate() {
            // Text after the closing brace is no part of the script.
            let [token] = arg.tokens[..] else {
                continue;
            };
            if !arg.is_braced {
                continue;
            }
            let start = script.start + token.span.start() + u32::from(token.content_offset);
            let mut add = |range: std::ops::Range<usize>, levels: usize| {
                if let (Ok(from), Ok(to)) = (u32::try_from(range.start), u32::try_from(range.end)) {
                    scripts.push(Script {
                        start: start + from,
                        end: start + to,
                        level: script.level + levels,
                    });
                }
            };
            if let Some((_, spec)) = clauses.filter(|(clauses, _)| *clauses == index) {
                let shape = tcl_syntax::case_list::CaseListShape {
                    clause_flags: spec.clause_flags,
                    clause_value_flags: spec.clause_value_flags,
                };
                tcl_syntax::case_list::split_case_list(&arg.text, &shape)
                    .into_iter()
                    .filter(|clause| clause.valid)
                    .filter_map(|clause| clause.body.filter(|body| body.braced))
                    .for_each(|body| add(body.content_range(), 2));
            } else if arg.kind == ArgKind::Body {
                add(0..arg.text.len(), 1);
            }
        }
        scripts
    }
}
