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

//! Names that the body of a command such as `time` or `dict with` sets.

use tcl_registry::value_transfer::Existence;
use tcl_registry::{ClauseTiming, CommandRegistry, InterpreterScope, ScriptTiming};

use crate::analyser::state::Analyser;
use crate::certain_writes::existence_after;
use crate::cfg::BlockId;
use crate::compilation_unit::FunctionUnit;
use crate::ir::Statement;
use crate::realm::HeadVerdict;
use crate::ssa::Version;
use crate::unseen_effects::site_precedes;

impl Analyser {
    /// Whether, before the read of `version` of `name` at `at`, a builtin on
    /// every path ran a body in this frame that sets the name wherever it
    /// completes (#3677).
    pub(super) fn body_sets(
        &self,
        fu: &FunctionUnit,
        (name, version): (&str, Version),
        at: (BlockId, i32),
        registry: &CommandRegistry,
    ) -> bool {
        let Some(symbol) = fu.ssa.var_symbol(name) else {
            return false;
        };
        let version = fu.ssa.binding_version(symbol, version);
        let statements = || {
            fu.ssa.blocks.iter().flat_map(|(&block, body)| {
                let entries = body.statements.iter().enumerate();
                entries.map(move |(index, entry)| ((block, index), entry))
            })
        };
        let maker = statements()
            .find(|(_, entry)| entry.defs.get(&symbol) == Some(&version))
            .map(|(site, _)| site);
        if maker.is_none() && version != 0 {
            return false;
        }
        let after_maker = |(block, index): (BlockId, usize)| {
            maker.is_none_or(|maker| {
                maker == (block, index)
                    || i32::try_from(index)
                        .is_ok_and(|index| site_precedes(&fu.ssa, maker, (block, index)))
            })
        };
        let running: Vec<_> = statements()
            .filter(|(site, _)| site_precedes(&fu.ssa, *site, at))
            .map(|(site, entry)| (site, self.running_bodies(&entry.statement, registry)))
            .filter(|(_, bodies)| !bodies.is_empty())
            .collect();
        let after = |script: &str| existence_after(script, name, (&fu.cfg, registry));
        let sets = |body: &&str| {
            !fu.cfg.rebound_builtins.may_be_named_in(body)
                && matches!(after(body), Existence::Bound(_))
        };
        let unsets = |body: &&str| {
            let set = format!("set {{{name}}} 1\n{body}");
            matches!(after(&set), Existence::Unbound | Existence::MayBound)
        };
        running.iter().any(|(setter, bodies)| {
            let later = |(block, index): (BlockId, usize)| {
                i32::try_from(index)
                    .is_ok_and(|index| site_precedes(&fu.ssa, *setter, (block, index)))
            };
            after_maker(*setter)
                && bodies.iter().any(sets)
                && !running
                    .iter()
                    .any(|(site, bodies)| later(*site) && bodies.iter().any(unsets))
        })
    }

    /// The braced bodies of `statement` that run in its frame whenever it does.
    fn running_bodies<'s>(
        &self,
        statement: &'s Statement,
        registry: &CommandRegistry,
    ) -> Vec<&'s str> {
        let (Statement::Call { args, tokens, .. } | Statement::Barrier { args, tokens, .. }) =
            statement
        else {
            return Vec::new();
        };
        let command = statement.canonical_command_or_source();
        let args: Vec<&'s str> = args.iter().map(String::as_str).collect();
        let builtin = matches!(
            self.head_identities
                .verdict_at(command, statement.span().start()),
            HeadVerdict::Builtin(_)
        );
        let braced = |index: usize| {
            tokens
                .as_ref()
                .is_some_and(|tokens| tokens.arg_is_braced_literal(index))
        };
        let interpreter = registry
            .body_interpreter(command, &args)
            .resolve_with(|index| args.get(index).copied());
        if !builtin || interpreter != InterpreterScope::Current {
            return Vec::new();
        }
        let plan = registry.clause_plan(command, &args);
        let runs = |index: usize| match &plan {
            Some(plan) => plan.clauses.iter().any(|clause| {
                clause.timing == ClauseTiming::Always
                    && clause.operand(tcl_registry::ArgRole::Body) == Some(index)
            }),
            None => {
                registry.script_timing_with_reachability(command, &args, index, None)
                    == Some(ScriptTiming::SameInvocation)
            }
        };
        registry
            .plain_body_arg_indices(command, &args)
            .into_iter()
            .filter(|&index| braced(index) && runs(index))
            .map(|index| args[index])
            .collect()
    }
}
