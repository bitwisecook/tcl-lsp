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

//! Variable and execution traces the source spells outside the commands of its bodies:
//! `uplevel #0 [list trace add variable $n write cb]`, a script kept in a
//! variable, a lambda, or `$k add variable $n write cb` under a computed head
//! (#3294, #3456).
//!
//! A trace outlives the call that installs it, so no call site can account for
//! it. Reading a spelling that never runs only costs a rewrite.

use tcl_lexer::{LexerConfig, TokenType};
use tcl_registry::{CommandRegistry, CommandSpec, TraceTransition};

use super::{
    MAX_LOWER_NEST_DEPTH, populate_execution_trace_facts, populate_variable_trace_facts,
    trace_transitions,
};
use crate::ir::Module;
use crate::segmenter::{SegmentedCommand, segment_commands_local};

/// Stands for a word whose value the source does not give.
const COMPUTED_WORD: &str = "$_";

/// The most words after a trace command that say what it traces.
const INSTALLATION_WORDS: usize = 5;

/// Record in `module` every variable or execution trace its source spells.
pub(super) fn scan(module: &mut Module, registry: &CommandRegistry) {
    let source = std::mem::take(&mut module.source);
    Scan {
        tracers: registry.variable_tracers(),
        config: crate::dynamic_names::lexer_config_for(registry),
        module,
        registry,
    }
    .script(&source, 0);
    module.source = source;
}

struct Scan<'m, 'r> {
    tracers: &'r [&'static CommandSpec],
    config: LexerConfig,
    module: &'m mut Module,
    registry: &'r CommandRegistry,
}

impl Scan<'_, '_> {
    /// Read `text` as a script, and each word of it that may hold another.
    fn script(&mut self, text: &str, depth: u32) {
        if !self.may_install(text) {
            return;
        }
        if MAX_LOWER_NEST_DEPTH.exceeded(depth) {
            self.module.has_dynamic_variable_trace = true;
            self.module.has_dynamic_trace = true;
            return;
        }
        for command in segment_commands_local(text, self.config) {
            self.command(&command);
            for (word, fragments) in command.texts.iter().zip(&command.word_fragments) {
                if word.len() < text.len() {
                    self.script(word, depth + 1);
                    continue;
                }
                // The word is all of `text`: only what it substitutes is left.
                for fragment in fragments {
                    if fragment.token.kind == TokenType::Cmd {
                        let inner = fragment.text.strip_prefix('[').unwrap_or(&fragment.text);
                        self.script(inner.strip_suffix(']').unwrap_or(inner), depth + 1);
                    }
                }
            }
        }
    }

    /// Whether `text` holds the words that install a trace, in any quoting.
    fn may_install(&self, text: &str) -> bool {
        self.tracers.iter().any(|tracer| {
            text.contains(tracer.name)
                || tracer.subcommands.iter().any(|sub| {
                    text.match_indices(sub.name).any(|(at, _)| {
                        let rest = text[at + sub.name.len()..]
                            .trim_start_matches(|c: char| c.is_whitespace() || c == '\\');
                        trace_kinds(sub).any(|kind| rest.starts_with(kind))
                    })
                })
        })
    }

    /// Record the installation spelled from any word of `command` on.
    fn command(&mut self, command: &SegmentedCommand) {
        let words = &command.texts;
        for (index, word) in words.iter().enumerate() {
            let head = word.trim_start_matches("::");
            for at in 0..self.tracers.len() {
                let tracer = self.tracers[at];
                let args = if head == tracer.name {
                    &words[index + 1..]
                } else if words.get(index + 1).is_some_and(|kind| {
                    tracer
                        .subcommands
                        .iter()
                        .any(|sub| sub.name == word && trace_kinds(sub).any(|it| it == kind))
                }) {
                    &words[index..]
                } else {
                    continue;
                };
                let args = completed(tracer, args);
                if removes_a_trace(tracer, &args, self.registry) {
                    continue;
                }
                populate_execution_trace_facts(tracer.name, &args, self.module, self.registry);
                populate_variable_trace_facts(tracer.name, &args, self.module, self.registry);
            }
        }
    }
}

/// The words of a call of `tracer`, with a computed word for each one that the
/// source leaves out or escapes.
fn completed(tracer: &CommandSpec, args: &[String]) -> Vec<String> {
    let count = args
        .first()
        .and_then(|sub| tracer.resolve_subcommand(sub))
        .map_or(INSTALLATION_WORDS, |sub| {
            INSTALLATION_WORDS.min(usize::from(sub.arity.max) + 1)
        });
    args.iter()
        .map(String::as_str)
        // The words a script adds to a list are not in the source.
        .chain(std::iter::repeat(COMPUTED_WORD))
        .take(count)
        .map(|word| {
            if word.contains('\\') {
                COMPUTED_WORD
            } else {
                word
            }
        })
        .map(str::to_owned)
        .collect()
}

/// Whether this call of `tracer` ends a trace. An expanded word
/// (`trace remove variable $n {*}$info`) stands for the words left out.
pub(super) fn removes_a_trace(
    tracer: &CommandSpec,
    args: &[String],
    registry: &CommandRegistry,
) -> bool {
    trace_transitions(tracer.name, &completed(tracer, args), registry)
        .iter()
        .any(|it| matches!(it, TraceTransition::Remove { .. }))
}

/// The few words `sub` takes first (`add variable`), which no other command is
/// likely to spell after its name.
fn trace_kinds(sub: &tcl_registry::SubCommand) -> impl Iterator<Item = &'static str> {
    sub.arg_values
        .iter()
        .filter(|(index, _)| *index == 0 && sub.closed_value_args.contains(&0))
        .flat_map(|(_, values)| values.iter().map(|value| value.value))
}
