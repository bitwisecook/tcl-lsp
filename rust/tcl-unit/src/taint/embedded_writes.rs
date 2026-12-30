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
//! The value a variable holds after the commands that `[…]` ran in a word or a
//! condition.
//!
//! SSA keeps one marker for all those commands, so each script is lowered here
//! and followed in order.

use super::substitution_taint::expr_yields_boolean;
use super::withdrawn_writes::{ANY_VERSION, MAX_SCRIPT_DEPTH, Write, write_targets};
use super::{TaintCtx, TaintLattice};
use std::collections::HashMap;
use tcl_binding::command_binding::cfg::BlockId;
use tcl_binding::command_binding::ir::{IfClause, Script, Statement};
use tcl_binding::ir_helpers::{evaluated_command_substitution_surfaces, expr_has_command};
use tcl_binding::var_refs::command_subst_texts_with_config;
use tcl_lowering::ssa::{SsaFunction, Symbol, ValueKey, Version};
use tcl_registry::traits::FRAME_REACH_TRAITS;
use tcl_registry::{ArgRole, Traits};
use tcl_source::words::WordExpr;

/// The value of each variable written so far. A missing one is unchanged.
type State = HashMap<String, TaintLattice>;

struct Walk<'a> {
    ctx: TaintCtx<'a>,
    /// What each variable held before the first command.
    before: HashMap<Symbol, TaintLattice>,
    /// The join of every state in which a loop or a `catch` may end early, or
    /// `None` when neither can.
    early: Option<State>,
    /// The join of every value stored since the current statement's first
    /// substitution.
    stored: State,
    catching: bool,
}

/// What `name` holds after the commands `texts` run in order, or `None` when
/// some command cannot be followed. `conditional` means each may be skipped.
pub(super) fn embedded_write_taint<S: std::hash::BuildHasher>(
    texts: &[&str],
    conditional: bool,
    name: &str,
    point: (&SsaFunction, BlockId, usize),
    taints: &HashMap<ValueKey, TaintLattice, S>,
    ctx: TaintCtx<'_>,
) -> Option<TaintLattice> {
    let mut walk = Walk::start(point, taints, ctx)?;
    let mut state = State::new();
    walk.substitutions(texts, conditional, &mut state, 0)?;
    state.get(name).copied()
}

/// What `name` holds after `statement`, whose scripts SSA keeps inside it, or
/// `None` when some command cannot be followed.
pub(super) fn held_script_write_taint<S: std::hash::BuildHasher>(
    statement: &Statement,
    name: &str,
    point: (&SsaFunction, BlockId, usize),
    taints: &HashMap<ValueKey, TaintLattice, S>,
    ctx: TaintCtx<'_>,
) -> Option<TaintLattice> {
    let mut walk = Walk::start(point, taints, ctx)?;
    let mut state = State::new();
    walk.statement(statement, &mut state, 0)?;
    walk.join_early(&mut state);
    state.get(name).copied()
}

/// The version of each variable just before a statement.
fn versions_before(
    ssa: &SsaFunction,
    block: BlockId,
    index: usize,
) -> Option<HashMap<Symbol, Version>> {
    let data = ssa.blocks.get(&block)?;
    let clobbers = ssa.value_clobbers.get(&block);
    let mut versions: HashMap<_, _> = data
        .entry_versions
        .iter()
        .map(|(&symbol, &version)| (symbol, version))
        .collect();
    for (at, statement) in data.statements.get(..index)?.iter().enumerate() {
        versions.extend(
            statement
                .defs
                .iter()
                .map(|(&symbol, &version)| (symbol, version)),
        );
        let clobbered = clobbers.and_then(|markers| markers.get(&at));
        versions.extend(
            clobbered
                .into_iter()
                .flatten()
                .map(|(&symbol, &(_, fresh))| (symbol, fresh)),
        );
    }
    Some(versions)
}

impl<'a> Walk<'a> {
    fn start<S: std::hash::BuildHasher>(
        (ssa, block, index): (&SsaFunction, BlockId, usize),
        taints: &HashMap<ValueKey, TaintLattice, S>,
        ctx: TaintCtx<'a>,
    ) -> Option<Self> {
        let before = versions_before(ssa, block, index)?
            .into_iter()
            .filter_map(|(symbol, version)| Some((symbol, *taints.get(&(symbol, version))?)))
            .collect();
        Some(Self {
            ctx,
            before,
            early: None,
            stored: State::new(),
            catching: false,
        })
    }

    fn held(&self, state: &State, name: &str) -> TaintLattice {
        state.get(name).copied().unwrap_or_else(|| {
            self.ctx
                .ssa
                .var_symbol(name)
                .and_then(|symbol| self.before.get(&symbol).copied())
                .unwrap_or_else(TaintLattice::clean)
        })
    }

    fn join(&self, state: &mut State, other: &State) {
        let mut names: Vec<_> = state.keys().chain(other.keys()).cloned().collect();
        names.sort_unstable();
        names.dedup();
        for name in names {
            let value = self.held(state, &name).join(self.held(other, &name));
            state.insert(name, value);
        }
    }

    fn may_end_here(&mut self, state: &State) {
        let early = match self.early.take() {
            Some(mut early) => {
                self.join(&mut early, state);
                early
            }
            None => state.clone(),
        };
        self.early = Some(early);
    }

    fn join_early(&self, state: &mut State) {
        if let Some(early) = &self.early {
            self.join(state, early);
        }
    }

    fn substitutions(
        &mut self,
        texts: &[&str],
        conditional: bool,
        state: &mut State,
        depth: u32,
    ) -> Option<()> {
        let config = self.ctx.lexer_config();
        for text in texts {
            for script in command_subst_texts_with_config(text, config) {
                let skipped = conditional.then(|| state.clone());
                self.source(&script, state, depth)?;
                if self.catching {
                    self.may_end_here(state);
                }
                if let Some(skipped) = skipped {
                    self.join(state, &skipped);
                }
            }
        }
        Some(())
    }

    fn source(&mut self, script: &str, state: &mut State, depth: u32) -> Option<()> {
        if depth > MAX_SCRIPT_DEPTH {
            return None;
        }
        let module = tcl_lowering::lowering::lower_to_ir_with_dialect(
            script,
            self.ctx.registry,
            self.ctx.lexer_config(),
            self.ctx.dialect,
        );
        self.script(&module.top_level, state, depth + 1)
    }

    fn script(&mut self, script: &Script, state: &mut State, depth: u32) -> Option<()> {
        script
            .statements
            .iter()
            .try_for_each(|statement| self.statement(statement, state, depth))
    }

    fn statement(&mut self, statement: &Statement, state: &mut State, depth: u32) -> Option<()> {
        let is_constant = matches!(statement, Statement::AssignConst { .. });
        if self.catching && !is_constant {
            self.may_end_here(state);
        }
        let read = match statement {
            Statement::While { body, .. } => {
                return self.repeat(statement, &[body], None, state, depth);
            }
            Statement::For {
                init, body, next, ..
            } => {
                self.script(init, state, depth)?;
                return self.repeat(statement, &[body, next], None, state, depth);
            }
            Statement::Foreach { body, .. } => {
                let read = self.own_substitutions(statement, state, depth)?;
                return self.repeat(statement, &[body], Some(&read), state, depth);
            }
            _ => self.own_substitutions(statement, state, depth)?,
        };
        match statement {
            Statement::If {
                clauses, else_body, ..
            } => {
                let bodies = clauses.iter().map(|IfClause { body, .. }| body);
                let whole = else_body.is_some();
                self.one_of(bodies.chain(else_body), whole, state, depth)
            }
            Statement::Switch {
                arms, default_body, ..
            } => {
                let bodies = arms.iter().filter_map(|arm| arm.body.as_ref());
                let whole = default_body.is_some();
                self.one_of(bodies.chain(default_body), whole, state, depth)
            }
            Statement::Catch { body, .. } => {
                let outer = std::mem::replace(&mut self.catching, true);
                self.script(body, state, depth)?;
                self.catching = outer;
                self.join_early(state);
                self.store(statement, &read, state)
            }
            _ => self.store(statement, &read, state),
        }
    }

    /// Run the substitutions in the words of `statement`. The words may read a
    /// variable before, between and after them, so the answer has every value
    /// that each variable they store held.
    fn own_substitutions(
        &mut self,
        statement: &Statement,
        state: &mut State,
        depth: u32,
    ) -> Option<State> {
        let surfaces = evaluated_command_substitution_surfaces(statement, self.ctx.registry);
        if surfaces.opaque {
            return None;
        }
        let start = state.clone();
        let outer = std::mem::take(&mut self.stored);
        self.substitutions(&surfaces.texts, surfaces.conditional, state, depth)?;
        let mut read = std::mem::replace(&mut self.stored, outer);
        for (name, value) in &mut read {
            self.record(name, *value);
            *value = value.join(self.held(&start, name));
        }
        Some(read)
    }

    fn record(&mut self, name: &str, value: TaintLattice) {
        self.stored
            .entry(name.to_owned())
            .and_modify(|stored| *stored = stored.join(value))
            .or_insert(value);
    }

    fn one_of<'s>(
        &mut self,
        bodies: impl Iterator<Item = &'s Script>,
        one_runs: bool,
        state: &mut State,
        depth: u32,
    ) -> Option<()> {
        let start = state.clone();
        let mut end = (!one_runs).then(|| start.clone());
        for body in bodies {
            let mut branch = start.clone();
            self.script(body, &mut branch, depth)?;
            match &mut end {
                Some(end) => self.join(end, &branch),
                None => end = Some(branch),
            }
        }
        *state = end?;
        Some(())
    }

    fn repeat(
        &mut self,
        statement: &Statement,
        bodies: &[&Script],
        foreach_read: Option<&State>,
        state: &mut State,
        depth: u32,
    ) -> Option<()> {
        if foreach_read.is_none() {
            self.own_substitutions(statement, state, depth)?;
        }
        loop {
            let start = state.clone();
            let mut pass = start.clone();
            if let Some(read) = foreach_read {
                self.store(statement, read, &mut pass)?;
            }
            for body in bodies {
                self.script(body, &mut pass, depth)?;
            }
            if foreach_read.is_none() {
                self.own_substitutions(statement, &mut pass, depth)?;
            }
            self.join(state, &pass);
            self.join_early(state);
            if *state == start {
                return Some(());
            }
        }
    }

    /// Apply what `statement` stores itself. `read` has the values that its
    /// words may have read instead of the ones in `state`.
    fn store(&mut self, statement: &Statement, read: &State, state: &mut State) -> Option<()> {
        let replaces = match statement {
            Statement::AssignConst { name, .. } => {
                return self.put(state, name, TaintLattice::clean());
            }
            Statement::AssignExpr { expr, name, .. } => {
                if expr_yields_boolean(expr) {
                    return self.put(state, name, TaintLattice::clean());
                }
                if expr_has_command(expr) {
                    return None;
                }
                true
            }
            Statement::AssignValue { .. } => true,
            Statement::Incr { name, .. } => {
                let value = self.held(state, name);
                return self.put(state, name, value);
            }
            Statement::ExprEval { .. } | Statement::Return { .. } => return Some(()),
            Statement::Foreach { .. } | Statement::Catch { .. } => false,
            Statement::Call { .. } => {
                self.check_call(statement, state)?;
                false
            }
            _ => return None,
        };
        for write in Write::statement(statement, None, self.ctx) {
            let value = self.value(&write, read, state);
            for name in &write.names {
                let value = if replaces {
                    value
                } else {
                    value.join(self.held(state, name))
                };
                self.put(state, name, value)?;
            }
        }
        Some(())
    }

    /// Refuse a call that may store where its words do not say.
    fn check_call(&mut self, statement: &Statement, state: &State) -> Option<()> {
        let Statement::Call {
            command,
            args,
            tokens: Some(tokens),
            ..
        } = statement
        else {
            return None;
        };
        let head = tcl_syntax::naming::without_leading_colons(command);
        let traits = self.ctx.registry.get(head)?.traits;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let has_role = |role| {
            !self
                .ctx
                .registry
                .arg_indices_for_role(head, &words, role)
                .is_empty()
        };
        if traits.intersects(FRAME_REACH_TRAITS)
            || self.ctx.source.defines_command(head)
            || has_role(ArgRole::Body)
            || has_role(ArgRole::VarCell)
            || tokens
                .word_exprs
                .iter()
                .any(|word| matches!(word, WordExpr::Expand { .. }))
        {
            return None;
        }
        let named: usize = Write::statement(statement, None, self.ctx)
            .iter()
            .map(|write| write.names.len())
            .sum();
        if named != write_targets(head, &words, self.ctx)?.len() {
            return None;
        }
        if traits.intersects(Traits::BREAKS_LOOP | Traits::CONTINUES_LOOP) {
            self.may_end_here(state);
        }
        Some(())
    }

    fn put(&mut self, state: &mut State, name: &str, value: TaintLattice) -> Option<()> {
        if name.contains(['$', '[', '(']) {
            return None;
        }
        self.record(name, value);
        state.insert(name.to_owned(), value);
        Some(())
    }

    fn value(&self, write: &Write<'_>, read: &State, state: &State) -> TaintLattice {
        let mut state = state.clone();
        state.extend(read.iter().map(|(name, &taint)| (name.clone(), taint)));
        let mut held: HashMap<ValueKey, TaintLattice> = self
            .before
            .iter()
            .map(|(&symbol, &taint)| ((symbol, ANY_VERSION), taint))
            .collect();
        for (name, &taint) in &state {
            if let Some(symbol) = self.ctx.ssa.var_symbol(name) {
                held.insert((symbol, ANY_VERSION), taint);
            }
        }
        for symbol in self.ctx.ssa.variable_symbols() {
            held.entry((symbol, ANY_VERSION))
                .or_insert_with(TaintLattice::clean);
        }
        let versions = held
            .keys()
            .map(|&(symbol, _)| (symbol, ANY_VERSION))
            .collect();
        write.value_taint(&versions, &held, &state, self.ctx)
    }
}
