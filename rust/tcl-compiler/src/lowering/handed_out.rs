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

//! The names a procedure shares with other code. A trace that another
//! procedure sets on a computed name (`trace add variable $n write cb`) only
//! reaches a local whose name this one hands out (`watch i`), links or may
//! list (`info locals`) (#3780).

use std::collections::BTreeSet;

use tcl_lexer::{LexerConfig, TokenType};
use tcl_registry::prelude::Traits;
use tcl_registry::traits::FRAME_REACH_TRAITS;
use tcl_registry::{ArgRole, CommandRegistry};

use super::{MAX_LOWER_NEST_DEPTH, variable_trace_write_indices};
use crate::ir::{Module, Procedure};
use crate::segmenter::{SegmentedCommand, WordFragment, segment_commands_local};

/// The names `procedure` shares; `None` where it may share any.
pub(super) fn of(
    procedure: &Procedure,
    module: &Module,
    registry: &CommandRegistry,
) -> Option<BTreeSet<String>> {
    let mut scan = Scan {
        module,
        registry,
        config: crate::dynamic_names::lexer_config_for(registry),
        names: BTreeSet::new(),
    };
    scan.script(procedure.body_source.as_ref()?, 0)?;
    Some(scan.names)
}

struct Scan<'a> {
    module: &'a Module,
    registry: &'a CommandRegistry,
    config: LexerConfig,
    names: BTreeSet<String>,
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
        let mut named = Vec::new();
        let mut scripts = Vec::new();
        let mut expressions = Vec::new();
        if self.is_builtin(head) && command.expand_word.is_none() {
            let traits = registry.call_traits(head, &args);
            if traits.intersects(FRAME_REACH_TRAITS) {
                return None;
            }
            let owned: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
            let traced = variable_trace_write_indices(registry, head, &owned);
            if traced.iter().any(|&index| args[index].contains(['$', '['])) {
                return None;
            }
            if !traits.contains(Traits::CREATES_SCOPE_ALIAS) {
                named = roles(&[ArgRole::VarWrite, ArgRole::VarRead, ArgRole::LoopVarList]);
            }
            scripts = roles(&[ArgRole::Body]);
            expressions = roles(&[ArgRole::Expr]);
        }
        for (index, fragments) in command.word_fragments.iter().enumerate() {
            let at = index.checked_sub(1);
            let is_among = |positions: &[usize]| at.is_some_and(|at| positions.contains(&at));
            for fragment in fragments {
                match fragment.token.kind {
                    TokenType::Cmd => self.substitution(&fragment.text, depth)?,
                    TokenType::Var => {}
                    _ if is_among(&scripts) => self.script(&fragment.text, depth + 1)?,
                    _ if is_among(&expressions) => self.expression(&fragment.text, depth)?,
                    _ if at.is_none() || is_among(&named) => {}
                    _ => self.text(fragment),
                }
            }
        }
        Some(())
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

    /// Take every word of `fragment` as a name.
    fn text(&mut self, fragment: &WordFragment) {
        let words = fragment
            .text
            .split(|c: char| !(c.is_alphanumeric() || c == '_'));
        let words = words.filter(|word| !word.is_empty());
        self.names.extend(words.map(str::to_owned));
    }
}
