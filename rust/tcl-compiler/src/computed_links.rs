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

//! What a function writes through a link to a computed name.
//!
//! `upvar 0 $k w` makes `w` stand for any variable of the frame. The rewrites
//! count the link alone as a write of any name
//! ([`crate::dynamic_names::DynamicNameBarrier`]). A diagnostic does not: the
//! link sets nothing, and what may set another name is a later write to `w`.

use std::collections::BTreeSet;

use tcl_lexer::LexerConfig;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use crate::cfg::{BlockId, Function as CfgFunction, Terminator};
use crate::ir::Statement;
use crate::ir_helpers::{EvaluatedCommandSubstitutions, evaluated_command_substitutions};
use crate::naming::split_element_ref;
use crate::ssa::SsaFunction;

/// The computed names a function writes, its links to one apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkedWrites {
    /// Each statement of a block, its terminator being `usize::MAX`, that
    /// writes one other than through a link.
    pub directly: Vec<(BlockId, usize)>,
    /// Each that may write through a link.
    pub sites: Vec<(BlockId, usize)>,
}

impl LinkedWrites {
    /// The writes of `cfg`'s own commands, `ssa` built from it.
    #[must_use]
    pub fn of(
        cfg: &CfgFunction,
        ssa: &SsaFunction,
        registry: &CommandRegistry,
        config: LexerConfig,
    ) -> Self {
        let (directly, links) = crate::dynamic_names::writes_beside_links(cfg, registry, config);
        if links.is_empty() {
            return Self {
                directly,
                sites: Vec::new(),
            };
        }
        let through = Through {
            links: &links,
            cfg,
            registry,
        };
        let mut sites = Vec::new();
        for (&id, block) in &ssa.blocks {
            for (index, statement) in block.statements.iter().enumerate() {
                let defines = !through.stores_nothing(&statement.statement)
                    && statement
                        .defs
                        .keys()
                        .any(|&symbol| through.names(ssa.var_name(symbol)));
                if defines || through.statement(&statement.statement) {
                    sites.push((id, index));
                }
            }
        }
        for (&id, block) in &cfg.blocks {
            if block
                .terminator
                .as_ref()
                .is_some_and(|end| through.terminator(end))
            {
                sites.push((id, usize::MAX));
            }
        }
        sites.sort_unstable();
        Self { directly, sites }
    }
}

struct Through<'a> {
    links: &'a BTreeSet<String>,
    cfg: &'a CfgFunction,
    registry: &'a CommandRegistry,
}

impl Through<'_> {
    fn names(&self, word: &str) -> bool {
        self.links
            .contains(split_element_ref(word).map_or(word, |(base, _)| base))
    }

    /// Whether `stmt` is itself a command that links or unsets locals.
    fn stores_nothing(&self, stmt: &Statement) -> bool {
        matches!(stmt, Statement::Call { command, args, .. }
            if self.traits(command, args).intersects(Traits::CREATES_SCOPE_ALIAS | Traits::DESTROYS_VARIABLE))
    }

    fn traits(&self, command: &str, args: &[String]) -> Traits {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.registry.call_traits(command, &args)
    }

    fn statement(&self, stmt: &Statement) -> bool {
        let own = matches!(stmt, Statement::Call { command, args, .. }
            | Statement::Barrier { command, args, .. }
            if self.command(command, args));
        own || self.any_of(&evaluated_command_substitutions(stmt, self.registry))
            || self.any_of(&crate::ir_helpers::own_script_commands(
                stmt,
                self.registry,
                None,
            ))
    }

    fn terminator(&self, end: &Terminator) -> bool {
        let (value, expr) = match end {
            Terminator::Branch { condition, .. } => (None, Some(condition)),
            Terminator::Return { value, expr, .. } => (value.as_ref(), expr.as_ref()),
            Terminator::Goto { .. } => (None, None),
        };
        value.is_some_and(|value| {
            self.any_of(&crate::ir_helpers::text_command_substitutions(
                value,
                self.registry,
            ))
        }) || expr.is_some_and(|expr| {
            self.any_of(&crate::ir_helpers::expression_command_substitutions(
                expr,
                self.registry,
                None,
            ))
        })
    }

    fn any_of(&self, run: &EvaluatedCommandSubstitutions) -> bool {
        run.all_commands().any(|words| {
            words.split_first().is_some_and(|(head, args)| {
                let args: Vec<String> = args.iter().map(|word| word.text.clone()).collect();
                self.command(&head.text, &args)
            })
        })
    }

    /// Whether `command` writes a link its words name, hands one to code
    /// that may, or links another local to it.
    fn command(&self, command: &str, args: &[String]) -> bool {
        if !args.iter().any(|word| self.mentions(word)) {
            return false;
        }
        let known = self
            .cfg
            .procedure_calls
            .get(command)
            .is_some_and(Option::is_some);
        if self.registry.get(command).is_none() {
            return !known;
        }
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let traits = self.registry.call_traits(command, &words);
        let role = if traits.contains(Traits::CREATES_SCOPE_ALIAS) {
            &[ArgRole::VarCell][..]
        } else if traits.contains(Traits::DESTROYS_VARIABLE) {
            &[][..]
        } else {
            &[ArgRole::VarWrite, ArgRole::LoopVarList]
        };
        role.iter().any(|&role| {
            self.registry
                .arg_indices_for_role(command, &words, role)
                .into_iter()
                .any(|index| words.get(index).is_some_and(|word| self.mentions(word)))
        })
    }

    /// Whether `word` names a link, alone or in a list of names.
    fn mentions(&self, word: &str) -> bool {
        word.split_ascii_whitespace().any(|name| self.names(name))
    }
}
