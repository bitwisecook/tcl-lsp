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

use tcl_lexer::{LineIndex, SourceMap};
use tcl_registry::CommandRegistry;

use super::config::{Alignment, FormatterConfig};
use super::directives::{Blocks, is_directive};
use super::engine::{
    ArgKind, CommentLine, MAX_FORMAT_DEPTH, ParsedCommand, case_list_body_index,
    identify_body_args, parse_commands,
};
use super::script_layout::closed_tokens;

/// Whole commands of one script, on lines of their own.
pub(super) struct Selected {
    pub(super) lines: RangeInclusive<u32>,
    /// How deep the script is nested, which is the level it is indented at.
    pub(super) level: usize,
    /// The options in force where the lines begin.
    pub(super) blocks: Blocks,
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
pub(super) struct Script {
    pub(super) start: u32,
    pub(super) end: u32,
    pub(super) level: usize,
}

/// `lines` and the `rows` above and below them with no blank line between:
/// they may share columns.
fn with_neighbours(
    (mut start, mut end): (u32, u32),
    mut rows: Vec<RangeInclusive<u32>>,
) -> (u32, u32) {
    rows.sort_by_key(|row| *row.start());
    if rows.iter().any(|row| row.contains(&start)) {
        for row in rows.iter().rev() {
            if row.contains(&start) || *row.end() + 1 == start {
                start = *row.start();
            }
        }
    }
    if rows.iter().any(|row| row.contains(&end)) {
        for row in &rows {
            if row.contains(&end) || *row.start() == end + 1 {
                end = *row.end();
            }
        }
    }
    (start, end)
}

/// The commands of a script, and the comments behind the last one.
pub(super) struct Parsed {
    pub(super) commands: Vec<ParsedCommand>,
    pub(super) trailing: Vec<CommentLine>,
}

impl Document<'_> {
    /// The commands that `lines` touches. `None` where the document does not
    /// tokenise.
    pub(super) fn selected(&self, lines: &RangeInclusive<u32>) -> Option<Selected> {
        self.selected_in(&self.whole(), lines, self.config)
    }

    /// Call `read` with `source` as a document, in the line endings of Tcl.
    pub(super) fn with<T>(
        source: &str,
        config: &FormatterConfig,
        registry: &CommandRegistry,
        read: impl FnOnce(&Document<'_>) -> T,
    ) -> T {
        let identities = tcl_compiler::realm::document_realm_bindings_with_config(
            source,
            config.lexer_config(),
            registry,
        );
        read(&Document {
            source,
            index: &LineIndex::new(source),
            config,
            registry,
            identities: &identities,
        })
    }

    pub(super) fn whole(&self) -> Script {
        Script {
            start: 0,
            end: u32::try_from(self.source.len()).unwrap_or(u32::MAX),
            level: 0,
        }
    }

    /// The commands of `script`. `None` where the formatter leaves it as it
    /// is: it doesn't tokenise, or is nested too deep.
    pub(super) fn parsed(&self, script: &Script) -> Option<Parsed> {
        if MAX_FORMAT_DEPTH.exceeded(u32::try_from(script.level).ok()?) {
            return None;
        }
        let text = self
            .source
            .get(script.start as usize..script.end as usize)?;
        let tokens = closed_tokens(text, self.config.lexer_config())?;
        let (commands, trailing) = parse_commands(text, &SourceMap::new(text), &tokens);
        Some(Parsed { commands, trailing })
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

    /// `config` is what holds where `script` begins.
    fn selected_in(
        &self,
        script: &Script,
        lines: &RangeInclusive<u32>,
        config: &FormatterConfig,
    ) -> Option<Selected> {
        let own = self.own_lines(script);
        if !(own.contains(lines.start()) && own.contains(lines.end())) {
            return None;
        }
        let Parsed { commands, trailing } = self.parsed(script)?;
        let place =
            |start: u32, end: u32| self.line(script.start + start)..=self.line(script.start + end);
        let mut units = Vec::new();
        let mut blocks = Blocks::new(config.clone());
        let mut comments = Vec::new();
        for mut command in commands {
            units.extend(
                command
                    .comments()
                    .map(|comment| place(comment.span.start(), comment.span.end())),
            );
            for comment in command.standalone_comments() {
                blocks.pass(&comment.text, script.level);
                comments.push(comment.clone());
            }
            let Some(span) = command.span() else {
                continue;
            };
            let unit = place(span.start(), span.end());
            if unit.start() <= lines.start() && lines.end() <= unit.end() {
                let inner = self
                    .scripts_of(&mut command, script)
                    .iter()
                    .find_map(|inner| self.selected_in(inner, lines, blocks.current()));
                if inner.is_some() {
                    return inner;
                }
            }
            units.push(unit);
        }
        comments.extend(trailing.iter().cloned());
        units.extend(
            trailing
                .iter()
                .map(|comment| place(comment.span.start(), comment.span.end())),
        );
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
        let place = |comment: &CommentLine| self.line(script.start + comment.span.start());
        let blocks_at = |line: u32| {
            let mut blocks = Blocks::new(config.clone());
            for comment in comments.iter().filter(|comment| place(comment) < line) {
                blocks.pass(&comment.text, script.level);
            }
            blocks
        };
        let mut blocks = blocks_at(start);
        if blocks.current().alignment != Alignment::Collapse {
            let limits: Vec<u32> = comments
                .iter()
                .filter(|comment| is_directive(&comment.text))
                .map(place)
                .collect();
            units.retain(|unit| self.may_be_row(unit) && !limits.contains(unit.start()));
            (start, end) = with_neighbours((start, end), units);
            blocks = blocks_at(start);
        }
        (own.contains(&start) && own.contains(&end)).then_some(Selected {
            lines: start..=end,
            level: script.level,
            blocks,
        })
    }

    /// Whether the formatter may lay the lines of `unit` out as one.
    fn may_be_row(&self, unit: &RangeInclusive<u32>) -> bool {
        (*unit.start()..*unit.end()).all(|line| self.continues(line))
    }

    /// The scripts of `command`, a command of `script`, that the formatter
    /// lays out on lines of their own.
    pub(super) fn scripts_of(&self, command: &mut ParsedCommand, script: &Script) -> Vec<Script> {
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
