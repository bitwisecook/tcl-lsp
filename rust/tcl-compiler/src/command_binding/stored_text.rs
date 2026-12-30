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

//! The commands that code stored as text may replace.
//!
//! The binding lattice replays the code it can follow. A script that a value
//! or a callback holds (`set c {proc string …}`, `after 0 {rename g {}}`,
//! `[list rename g {}]`) may run where the lattice sees no call, so every
//! place in the module that reads as such a command counts, whether or not
//! the lattice reaches it.

use std::collections::{HashMap, HashSet};

use tcl_registry::{CommandBindingTransition, CommandRegistry, StateTransition, TransitionSubject};

use super::{default_binding, nqn, untrusted_names_for};
use crate::ir::Module;
use crate::ir_helpers::tokenise_command_words;

/// The commands of a module that its text replaces somewhere.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct StoredRebindings {
    /// The builtins, by canonical name.
    pub(super) builtins: HashSet<String>,
    /// The module's own procedures, by qualified name.
    pub(super) procedures: HashSet<String>,
}

impl StoredRebindings {
    pub(super) fn of(module: &Module, registry: &CommandRegistry) -> Self {
        let source = module.source.as_ref();
        let declared: HashSet<usize> = module
            .procedures
            .values()
            .filter_map(|procedure| usize::try_from(procedure.span.start()).ok())
            .collect();
        let mut procedures: HashMap<&str, Vec<&String>> = HashMap::new();
        for name in module.procedures.keys() {
            procedures.entry(tail(name)).or_default().push(name);
        }
        let mut found = Self::default();
        let mut mutators: HashMap<&str, bool> = HashMap::new();
        for (start, word) in words_of(source) {
            let mutates = *mutators.entry(word).or_insert_with(|| {
                registry.get(word).is_some_and(|spec| {
                    spec.states_table_effect()
                        || spec
                            .subcommands
                            .iter()
                            .any(tcl_registry::SubCommand::states_table_effect)
                })
            });
            if !mutates {
                continue;
            }
            let place = Place::of(source, start);
            let known_command = |name: &str| {
                name.starts_with('$')
                    || registry.get(tail(name)).is_some()
                    || procedures.contains_key(tail(name))
            };
            if place.is_prose(known_command) {
                continue;
            }
            let command = first_command(source, start, place.quoted);
            let may_matter = words_of(command).skip(1).any(|(_, name)| {
                procedures.contains_key(tail(name))
                    || registry.get(tail(name)).is_some()
                    || registry.ensemble_implemented_by(name).is_some()
            });
            if !may_matter {
                continue;
            }
            for name in names_bound_by(command, registry) {
                untrusted_names_for(
                    &name,
                    default_binding(&name, registry).kind,
                    registry,
                    &mut found.builtins,
                );
                if !declared.contains(&start)
                    && let Some(replaced) = procedures.get(tail(&name))
                {
                    found.procedures.extend(replaced.iter().copied().cloned());
                }
            }
        }
        found
    }
}

fn tail(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// The runs of `text` that hold no blank and no quoting, with their offsets.
pub(super) fn words_of(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    text.split(|c: char| c.is_whitespace() || "{}[]\"\\;$".contains(c))
        .map(move |word| {
            let start = at + text[at..].find(word).unwrap_or(0);
            at = start + word.len();
            (start, word)
        })
        .filter(|(_, word)| !word.is_empty())
}

/// Where a word of the source stands.
struct Place<'a> {
    /// Whether a quotation mark on the line opens the text that holds it.
    quoted: bool,
    /// What the line, script or string that holds the word has before it.
    before: &'a str,
}

impl<'a> Place<'a> {
    fn of(source: &'a str, start: usize) -> Self {
        let line = source[..start].rfind('\n').map_or(0, |at| at + 1);
        let text = &source[line..start];
        let mut depth = 0_u32;
        for (at, c) in text.char_indices().rev() {
            let left = &text[..at];
            let backslashes = left.len() - left.trim_end_matches('\\').len();
            if backslashes % 2 == 1 {
                continue;
            }
            let opens = match c {
                '}' | ']' => {
                    depth += 1;
                    false
                }
                '{' | '[' if depth > 0 => {
                    depth -= 1;
                    false
                }
                '{' | '[' => true,
                '"' => {
                    depth == 0
                        && left
                            .chars()
                            .next_back()
                            .is_none_or(|c| c.is_whitespace() || "{[(".contains(c))
                }
                _ => false,
            };
            if opens {
                return Self {
                    quoted: c == '"',
                    before: &text[at + 1..],
                };
            }
        }
        Self {
            quoted: false,
            before: text,
        }
    }

    /// Whether the word is part of a comment, or of a string that no command
    /// starts (`"usage: proc name args body"`).
    fn is_prose(&self, known_command: impl Fn(&str) -> bool) -> bool {
        let line = self.before.trim_start();
        if line.starts_with('#') && !line.contains(['[', ']', '{', '}', '"']) {
            return true;
        }
        let command = self.before.rsplit(';').next().unwrap_or_default();
        self.quoted
            && command
                .split_whitespace()
                .next()
                .is_some_and(|head| !known_command(head))
    }
}

/// The text from `start` to the end of its line, less what follows the word,
/// list or string that holds the command.
fn first_command(source: &str, start: usize, quoted: bool) -> &str {
    let text = &source[start..];
    let (mut depth, mut escaped) = (0_u32, false);
    for (at, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' | '[' => depth += 1,
            '}' | ']' if depth == 0 => return &text[..at],
            '}' | ']' => depth -= 1,
            '"' if quoted && depth == 0 => return &text[..at],
            '\n' => return &text[..at],
            _ => {}
        }
    }
    text
}

/// The literal names whose command `text`'s first command defines, moves or
/// deletes.
fn names_bound_by(text: &str, registry: &CommandRegistry) -> Vec<String> {
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let commands = tokenise_command_words(text, config);
    let Some((head, arguments)) = commands.first().and_then(|words| words.split_first()) else {
        return Vec::new();
    };
    let Some(head) = head.literal() else {
        return Vec::new();
    };
    let arguments: Vec<_> = arguments
        .iter()
        .map(|word| word.invocation_word())
        .collect();
    let transitions = crate::alias::invocation_transitions(registry, head, &arguments);
    let subjects = transitions.facts().iter().flat_map(|fact| {
        let StateTransition::CommandBinding(transition) = &fact.transition else {
            return Vec::new();
        };
        match transition {
            CommandBindingTransition::Move { from, to } => vec![from, to],
            CommandBindingTransition::Delete { name, .. }
            | CommandBindingTransition::Define { name, .. } => vec![name],
            CommandBindingTransition::Alias { alias, .. } => vec![alias],
            CommandBindingTransition::Unknown { .. } => Vec::new(),
        }
    });
    subjects
        .filter_map(TransitionSubject::literal)
        // Text in a string may spell a name it has yet to compute.
        .filter(|name| !name.is_empty() && !name.contains(['$', '[']))
        .map(nqn)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Place;

    #[test]
    fn a_word_in_prose_starts_no_command() {
        let known = |name: &str| name.starts_with('$') || ["after", "eval"].contains(&name);
        for (before, prose) in [
            ("", false),
            ("# ", true),
            ("  # see ", true),
            ("# [", false),
            ("set s {", false),
            ("puts \"usage: ", true),
            ("eval \"", false),
            ("eval \"set x 1; ", false),
            ("set s \"after 0 ", false),
            ("set s \"$run ", false),
            ("puts \"a\" ; ", false),
            ("puts \"now [", false),
            ("eval \"list {a} \\\"", true),
        ] {
            let source = format!("set x 1\n{before}rename string {{}}");
            let start = source.len() - "rename string {}".len();
            assert_eq!(Place::of(&source, start).is_prose(known), prose, "{before}");
        }
    }
}
