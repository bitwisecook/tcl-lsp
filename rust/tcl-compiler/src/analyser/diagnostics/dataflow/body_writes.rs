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

use super::read_verdict::ReadFrame;
use crate::analyser::state::Analyser;
use crate::certain_writes::existence_after;
use crate::cfg::{BlockId, Function};
use crate::compilation_unit::FunctionUnit;
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::ir::Statement;
use crate::realm::HeadVerdict;
use crate::ssa::Version;
use crate::unseen_effects::site_precedes;

/// The braced bodies of one statement that run in its frame whenever it does.
pub(in crate::analyser::diagnostics) struct RunningBodies {
    site: (BlockId, usize),
    /// Where the statement starts.
    at: u32,
    scripts: Vec<String>,
}

impl Analyser {
    /// The statements of `fu` that run a body in its frame.
    fn statements_with_bodies(
        &self,
        fu: &FunctionUnit,
        registry: &CommandRegistry,
    ) -> Vec<RunningBodies> {
        let blocks = fu.ssa.blocks.iter();
        let statements = blocks.flat_map(|(&block, body)| {
            let entries = body.statements.iter().enumerate();
            entries.map(move |(index, entry)| ((block, index), &entry.statement))
        });
        statements
            .filter_map(|(site, statement)| {
                let at = statement.span().start();
                let bodies = self.running_bodies(statement, at, registry);
                let scripts: Vec<String> = bodies.into_iter().map(str::to_owned).collect();
                (!scripts.is_empty()).then_some(RunningBodies { site, at, scripts })
            })
            .collect()
    }

    /// Whether, before the read of `version` of `name` at `at`, a builtin on
    /// every path ran a body in this frame that sets the name wherever it
    /// completes (#3677).
    pub(super) fn body_sets(
        &self,
        fu: &FunctionUnit,
        (name, version): (&str, Version),
        at: (BlockId, i32),
        (frame, registry): (&ReadFrame<'_>, &CommandRegistry),
    ) -> bool {
        let running: Vec<_> = (frame.running_bodies)
            .get_or_init(|| self.statements_with_bodies(fu, registry))
            .iter()
            .filter(|bodies| site_precedes(&fu.ssa, bodies.site, at))
            .collect();
        if running.is_empty() {
            return false;
        }
        let Some(symbol) = fu.ssa.var_symbol(name) else {
            return false;
        };
        let version = fu.ssa.binding_version(symbol, version);
        let maker = fu.ssa.blocks.iter().find_map(|(&block, body)| {
            let mut entries = body.statements.iter();
            let index = entries.position(|entry| entry.defs.get(&symbol) == Some(&version))?;
            Some((block, index))
        });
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
        let sets = |bodies: &RunningBodies| {
            bodies.scripts.iter().any(|body| {
                !fu.cfg.rebound_builtins.may_be_named_in(body)
                    && self.script_sets((body, name), bodies.at, (&fu.cfg, registry), 0)
            })
        };
        let unsets = |bodies: &RunningBodies| {
            let mut scripts = bodies.scripts.iter();
            scripts.any(|body| may_unset((body, name), (&fu.cfg, registry)))
        };
        running.iter().any(|setter| {
            let later = |(block, index): (BlockId, usize)| {
                i32::try_from(index)
                    .is_ok_and(|index| site_precedes(&fu.ssa, setter.site, (block, index)))
            };
            after_maker(setter.site)
                && sets(setter)
                && !running
                    .iter()
                    .any(|bodies| later(bodies.site) && unsets(bodies))
        })
    }

    /// Whether `script`, in the statement at `at`, sets `name` wherever it
    /// completes, in the body of a command of its own or not.
    fn script_sets(
        &self,
        (script, name): (&str, &str),
        at: u32,
        caller: (&Function, &CommandRegistry),
        depth: u32,
    ) -> bool {
        if matches!(existence_after(script, name, caller), Existence::Bound(_)) {
            return true;
        }
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return false;
        }
        let dialect = caller.1.profile();
        let config = tcl_lexer::LexerConfig::for_profile(dialect);
        let module = crate::lowering::lower_to_ir_with_dialect(script, caller.1, config, dialect);
        module.top_level.statements.iter().any(|statement| {
            let rest = script.get(statement.span().end() as usize..);
            self.running_bodies(statement, at, caller.1)
                .into_iter()
                .any(|body| self.script_sets((body, name), at, caller, depth + 1))
                && rest.is_some_and(|rest| !may_unset((rest, name), caller))
        })
    }

    /// The braced bodies of `statement` that run in its frame whenever it does,
    /// with the heads that the document has at `at`.
    fn running_bodies<'s>(
        &self,
        statement: &'s Statement,
        at: u32,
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
            self.head_identities.verdict_at(command, at),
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

/// Whether `name`, set before `script`, may be unset after it.
fn may_unset((script, name): (&str, &str), caller: (&Function, &CommandRegistry)) -> bool {
    let set = format!("set {{{name}}} 1\n{script}");
    matches!(
        existence_after(&set, name, caller),
        Existence::Unbound | Existence::MayBound
    )
}
