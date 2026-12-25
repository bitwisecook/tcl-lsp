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

//! Whether the interpreter may have recorded an error where a script reads it.

use tcl_lexer::LexerConfig;
use tcl_registry::clause_grammar::ClauseTiming;
use tcl_registry::facts::FactView as Registry;
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::segment_commands_with_offset_and_config;
use tcl_syntax::naming::without_leading_colons;

/// Whether a command of `source` before `read` catches errors, with none
/// after it that is certain to unset the global `name`. The read is `global`
/// if its script's own variables are.
pub(super) fn error_recorded_before(
    source: &str,
    (name, global): (&str, bool),
    read: u32,
    registry: Registry<'_>,
    config: LexerConfig,
) -> bool {
    let walk = Walk {
        name,
        global,
        read,
        registry,
        config,
    };
    walk.script(source, 0, 0).unwrap_or(false)
}

struct Walk<'a> {
    name: &'a str,
    global: bool,
    read: u32,
    registry: Registry<'a>,
    config: LexerConfig,
}

impl Walk<'_> {
    /// Whether an error may be on record after what `script`, at `start`, runs
    /// before the read. `None` if nothing there says.
    fn script(&self, script: &str, start: u32, depth: u32) -> Option<bool> {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return Some(true);
        }
        let mut recorded = None;
        let whole = Walk {
            read: u32::MAX,
            ..*self
        };
        for command in segment_commands_with_offset_and_config(script, start, self.config) {
            let Some((head, args)) = command.texts.split_first() else {
                continue;
            };
            if command.span.start() >= self.read {
                break;
            }
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let role = |role| self.registry.arg_indices_for_role(head, &words, role);
            let bodies = role(ArgRole::Body);
            for (index, word) in words.iter().enumerate() {
                let token = command.argv[index + 1];
                if bodies.contains(&index) {
                    let at = token.span.start() + u32::from(token.content_offset);
                    let inner = self.script(word, at, depth + 1);
                    let holds_read = token.span.start() < self.read && self.read < token.span.end();
                    // Another script may not run, or only later.
                    recorded = inner.filter(|&inner| inner || holds_read).or(recorded);
                } else {
                    let brackets =
                        tcl_binding::var_refs::command_subst_texts_with_config(word, self.config);
                    if brackets
                        .iter()
                        .any(|text| whole.script(text, 0, depth + 1) == Some(true))
                    {
                        recorded = Some(true);
                    }
                }
            }
            let protects = self
                .registry
                .get(without_leading_colons(head))
                .and_then(|spec| spec.clause_grammar)
                .is_some_and(|grammar| grammar.head.timing == ClauseTiming::Protected);
            let destroys = self
                .registry
                .call_traits(head, &words)
                .contains(Traits::DESTROYS_VARIABLE)
                && role(ArgRole::VarWrite)
                    .into_iter()
                    .filter_map(|index| words.get(index))
                    .any(|word| {
                        let plain = without_leading_colons(word);
                        plain == self.name && (self.global || plain != *word)
                    });
            // A read in the protected script itself follows no error yet.
            let inside = bodies.first().is_some_and(|&index| {
                let span = command.argv[index + 1].span;
                span.start() < self.read && self.read < span.end()
            });
            if protects && !inside {
                recorded = Some(true);
            } else if destroys {
                recorded = Some(false);
            }
        }
        recorded
    }
}
