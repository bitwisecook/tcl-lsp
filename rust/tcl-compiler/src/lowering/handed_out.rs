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

//! The locals that no trace another procedure sets on a computed name
//! (`trace add variable $n write cb`) reaches. That needs the name of the
//! local: its own procedure hands it out (`watch i`), links it or lists it
//! (`info locals`), or the other one knows it (`foreach n {i j}`) or asks for
//! the names of its caller (#3780).

use std::collections::{BTreeMap, BTreeSet};

use tcl_lexer::{LexerConfig, TokenType};
use tcl_registry::frame_effect::FrameLevel;
use tcl_registry::prelude::Traits;
use tcl_registry::traits::FRAME_REACH_TRAITS;
use tcl_registry::{ArgRole, CommandRegistry};

use super::{MAX_LOWER_NEST_DEPTH, variable_trace_write_indices};
use crate::ir::Module;
use crate::script_binds::{case_list_arm_scripts, case_list_clause_index};
use crate::segmenter::{SegmentedCommand, segment_commands_local};

/// The procedures with private locals, each with the names of its others.
pub(super) fn shared_names(
    module: &Module,
    registry: &CommandRegistry,
) -> BTreeMap<String, BTreeSet<String>> {
    let Some(known) = names_in(&module.source, Extent::File, module, registry) else {
        return BTreeMap::new();
    };
    let shared = module.procedures.iter().filter_map(|(name, procedure)| {
        let body = procedure.body_source.as_ref()?;
        let mut names = names_in(body, Extent::Frame, module, registry)?;
        names.extend(known.iter().cloned());
        Some((name.clone(), names))
    });
    shared.collect()
}

/// The names that `text` holds as data, or none for a file where no procedure
/// reaches the locals of another with a trace; `None` where it may reach any.
fn names_in(
    text: &str,
    extent: Extent,
    module: &Module,
    registry: &CommandRegistry,
) -> Option<BTreeSet<String>> {
    let mut scan = Scan {
        module,
        registry,
        config: crate::dynamic_names::lexer_config_for(registry),
        extent,
        names: BTreeSet::new(),
        frame: Links::default(),
        reaches: false,
        lists: false,
    };
    scan.script(text, 0)?;
    scan.leave_frame();
    if extent == Extent::File && !scan.reaches {
        return Some(BTreeSet::new());
    }
    (!scan.lists).then_some(scan.names)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Extent {
    /// The body of one procedure, whose own locals it is about.
    Frame,
    /// The whole file, which may reach the locals of any procedure.
    File,
}

/// Of a command that gives the names of a frame's variables.
const LISTS_NAMES: Traits = Traits::CURRENT_FRAME_INTROSPECTION.union(Traits::INTROSPECTS_BY_NAME);

struct Scan<'a> {
    module: &'a Module,
    registry: &'a CommandRegistry,
    config: LexerConfig,
    extent: Extent,
    names: BTreeSet<String>,
    frame: Links,
    /// A procedure sets a trace and has a link to another frame.
    reaches: bool,
    /// A word holds a command that lists the names of a frame.
    lists: bool,
}

/// What the frame being read does.
#[derive(Default)]
struct Links {
    traces: bool,
    links: bool,
}

impl Scan<'_> {
    fn script(&mut self, text: &str, depth: u32) -> Option<()> {
        if MAX_LOWER_NEST_DEPTH.exceeded(depth) {
            return None;
        }
        for command in segment_commands_local(text, self.config) {
            self.command(&command, depth)?;
        }
        Some(())
    }

    /// Read `command`, and the scripts in its words.
    fn command(&mut self, command: &SegmentedCommand, depth: u32) -> Option<()> {
        let registry = self.registry;
        let (head, args) = command.texts.split_first()?;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let roles = |roles: &[ArgRole]| -> Vec<usize> {
            let positions = roles
                .iter()
                .map(|&role| registry.arg_indices_for_role(head, &args, role));
            positions.flatten().collect()
        };
        let in_file = self.extent == Extent::File;
        self.frame.links |= self.links_a_frame(head, &args);
        let owned: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        let traced = variable_trace_write_indices(registry, head, &owned);
        self.frame.traces |= !traced.is_empty();
        let mut named = Vec::new();
        let mut parameters = Vec::new();
        let mut scripts = Vec::new();
        let mut expressions = Vec::new();
        if self.is_builtin(head) && command.expand_word.is_none() {
            let traits = registry.call_traits(head, &args);
            let reaches = traits.intersects(FRAME_REACH_TRAITS);
            if reaches && !in_file {
                return None;
            }
            if !in_file && traced.iter().any(|&index| args[index].contains(['$', '['])) {
                return None;
            }
            if !traits.contains(Traits::CREATES_SCOPE_ALIAS) {
                named = roles(&[ArgRole::VarWrite, ArgRole::VarRead, ArgRole::LoopVarList]);
            }
            if !reaches {
                scripts = roles(&[ArgRole::Body]);
            }
            parameters = roles(&[ArgRole::ParamList]);
            expressions = roles(&[ArgRole::Expr]);
        }
        if in_file && self.holds_a_trace(command, &scripts) {
            return None;
        }
        let arms = case_list_clause_index(registry, head, &args);
        let outer = (!parameters.is_empty()).then(|| std::mem::take(&mut self.frame));
        for (index, fragments) in command.word_fragments.iter().enumerate() {
            let at = index.checked_sub(1);
            let is_among = |positions: &[usize]| at.is_some_and(|at| positions.contains(&at));
            for fragment in fragments {
                match fragment.token.kind {
                    TokenType::Cmd => self.substitution(&fragment.text, depth)?,
                    TokenType::Var => {}
                    _ if arms.is_some() && at == arms => {
                        let clauses = &fragment.text;
                        for arm in case_list_arm_scripts(registry, head, &args, clauses) {
                            self.script(&arm, depth + 1)?;
                        }
                    }
                    _ if is_among(&scripts) => self.script(&fragment.text, depth + 1)?,
                    _ if is_among(&expressions) => self.expression(&fragment.text, depth)?,
                    _ if is_among(&parameters) => self.defaults(&fragment.text),
                    _ if at.is_none() || is_among(&named) => {}
                    _ => self.text(&fragment.text),
                }
            }
        }
        if let Some(outer) = outer {
            self.leave_frame();
            self.frame = outer;
        }
        Some(())
    }

    fn leave_frame(&mut self) {
        self.reaches |= self.frame.traces && self.frame.links;
    }

    /// Whether the command links names to another frame than its own or the
    /// global one.
    fn links_a_frame(&self, head: &str, args: &[&str]) -> bool {
        let traits = self.registry.call_traits(head, args);
        traits.contains(Traits::ALIASES_CALLER_FRAME)
            && self.registry.frame_effect(head).is_none_or(|effect| {
                let (level, _) = effect.resolve_in(args, self.registry);
                !level.is_current_frame() && !level.is_global_frame()
            })
    }

    fn is_builtin(&self, head: &str) -> bool {
        let name = head.rsplit("::").next().unwrap_or(head);
        let is_taken = |qualified: &String| qualified.rsplit("::").next() == Some(name);
        self.registry.get(head).is_some() && !self.module.procedures.keys().any(is_taken)
    }

    fn substitution(&mut self, text: &str, depth: u32) -> Option<()> {
        let inner = text.strip_prefix('[').unwrap_or(text);
        self.script(inner.strip_suffix(']').unwrap_or(inner), depth + 1)
    }

    /// The commands in the brackets of an expression: its other words name no
    /// variable but by `$`.
    fn expression(&mut self, text: &str, depth: u32) -> Option<()> {
        let word = format!("\"{}\"", text.replace('"', " "));
        for command in segment_commands_local(&word, self.config) {
            for fragment in command.word_fragments.iter().flatten() {
                if fragment.token.kind == TokenType::Cmd {
                    self.substitution(&fragment.text, depth)?;
                }
            }
        }
        Some(())
    }

    /// Take the defaults of a parameter list (`{{n i}}`).
    fn defaults(&mut self, text: &str) {
        let rules = tcl_syntax::word_rules::WordValueRules::from_config(&self.config);
        for parameter in rules.split_list(text).unwrap_or_default() {
            let parts = rules.split_list(&parameter).unwrap_or_default();
            for default in parts.iter().skip(1) {
                self.text(default);
            }
        }
    }

    /// Whether a word of `args` that is no script of the command holds one that
    /// traces a computed name (`uplevel 1 [list trace add variable $n …]`).
    /// Notes those that list the names of a frame or link to one.
    fn holds_a_trace(&mut self, command: &SegmentedCommand, scripts: &[usize]) -> bool {
        let data = command.word_fragments.iter().skip(1).enumerate();
        let data = data.filter(|(index, _)| !scripts.contains(index));
        let texts = data.map(|(_, fragments)| {
            let texts = fragments.iter().map(|fragment| match fragment.token.kind {
                TokenType::Cmd => "",
                TokenType::Var => "$",
                _ => fragment.text.as_str(),
            });
            texts.collect::<String>()
        });
        let text = texts.collect::<Vec<_>>().join(" ");
        let words: Vec<&str> = text
            .split(|c: char| c.is_whitespace() || "{}[]\";".contains(c))
            .filter(|word| !word.is_empty())
            .collect();
        (0..words.len()).any(|at| {
            let (head, args) = (words[at], &words[at + 1..]);
            if self.registry.get(head).is_none() {
                return false;
            }
            let args = &args[..args.len().min(4)];
            let traits = self.registry.call_traits(head, args);
            let level = args
                .first()
                .and_then(|word| FrameLevel::parse_in(word, self.registry));
            self.reaches |= traits.contains(Traits::ALIASES_CALLER_FRAME)
                && !level.is_some_and(|level| level.is_current_frame() || level.is_global_frame());
            self.lists |= traits.contains(LISTS_NAMES);
            let owned: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
            let traced = variable_trace_write_indices(self.registry, head, &owned);
            traced.iter().any(|&index| args[index].contains('$'))
        })
    }

    /// Take every word of `text` as a name.
    fn text(&mut self, text: &str) {
        let words = text.split(|c: char| !(c.is_alphanumeric() || c == '_'));
        let words = words.filter(|word| !word.is_empty());
        self.names.extend(words.map(str::to_owned));
    }
}
