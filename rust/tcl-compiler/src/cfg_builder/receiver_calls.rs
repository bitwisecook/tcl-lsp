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

//! Calls through a variable that holds a widget path (#2324).
//!
//! `$e cget -text` may run any command by its text, so the builder marks it as
//! code the module cannot see ([`Statement::unseen_call_marker`]). Where every
//! path to the call last set `e` to `[ttk::entry .e …]`, the head is that
//! widget, and a method the registry states is pure (or the query form of
//! `configure`) writes no variable and runs no script: the marker comes out.
//!
//! The proof runs over the finished CFG. It assumes every candidate call is
//! such a call, checks each under that assumption and gives up the ones that
//! fail, until the rest hold together. The first call of a run to reach other
//! code would be one that does not hold, so none does.

use std::cell::RefCell;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::Span;
use tcl_registry::{CommandRegistry, Traits};

use super::upvar_info::ComputedCommand;
use super::{CfgBuilder, statement_has_literal_head};
use crate::cfg::{Block, BlockId, Function};
use crate::ir::{Script, Statement, SyntheticMarker, WordExpr};
use crate::ir_helpers::{CommandWord, tokenise_command_words};
use crate::sccp::place_base;

/// The variables that code outside the function's own text may write, as the
/// module states them: a callback script it stores, a variable trace.
#[derive(Debug, Clone, Default)]
pub(super) struct UnseenWriters {
    names: std::collections::BTreeSet<String>,
}

impl UnseenWriters {
    /// `None` when any variable may be written so.
    pub(super) fn of(module: &crate::ir::Module) -> Option<Self> {
        let writes = &module.deferred_writes;
        (!writes.any && !module.has_dynamic_variable_trace && module.traced_variables.is_empty())
            .then(|| Self {
                names: writes.names.clone(),
            })
    }
}

/// One call whose head is `$name`, by what the registry must know of the class
/// the variable holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ReceiverCall {
    name: String,
    method: String,
    /// At most one word follows the method: `configure` then reads.
    queries: bool,
}

impl ReceiverCall {
    /// `words` as such a call: a plain scalar head, a literal method and no
    /// word whose expansion could change which word is which.
    pub(super) fn of(words: &[CommandWord], config: tcl_lexer::LexerConfig) -> Option<Self> {
        let [head, method, operands @ ..] = words else {
            return None;
        };
        if words.iter().any(|word| word.expanded) || head.braced_literal {
            return None;
        }
        let name = crate::value_provenance::pure_copy_source(&head.text, config)?;
        (!name.contains("::")).then(|| Self {
            name: name.to_owned(),
            method: method.literal().unwrap_or_default().to_owned(),
            queries: operands.len() < 2,
        })
    }

    /// Whether an instance of `class` answers this call without writing a
    /// variable or running a script.
    fn is_quiet(&self, class: &str, registry: &CommandRegistry) -> bool {
        (self.queries && crate::analyser::diagnostics::is_universal_widget_method(&self.method))
            || registry
                .instance_method(class, &self.method)
                .is_some_and(|method| {
                    method.pure && !method.traits.intersects(super::CODE_RUNNING_TRAITS)
                })
    }
}

/// The receiver calls of one function, and what of its caller-frame barrier
/// they answer for.
#[derive(Debug, Default)]
pub(super) struct ReceiverCalls {
    /// By the statement whose marker and barrier stand for them alone.
    calls: RefCell<FxHashMap<Span, Vec<ReceiverCall>>>,
    /// The statements that raise the function's dynamic writes only because
    /// an embedded head is computed.
    pub(super) frame_writers: FxHashSet<Span>,
    /// [`crate::cfg::CalleeNames::unspelled_writes`] without those.
    pub(super) unspelled_writes_beside: bool,
}

impl ReceiverCalls {
    pub(super) fn record(&self, span: Span, calls: Vec<ReceiverCall>) {
        if !calls.is_empty() {
            self.calls.borrow_mut().insert(span, calls);
        }
    }
}

/// The variable each statement sets to a new widget, with the widget's class.
type Made = FxHashMap<(BlockId, usize), (String, &'static str)>;

/// The class each variable holds, on every path to a point.
type Held = FxHashMap<String, &'static str>;

impl CfgBuilder<'_> {
    /// Take the marker of each receiver call out of `func` where the variable
    /// is proved to hold a widget the call only reads.
    pub(super) fn settle_receiver_calls(&mut self, func: &mut Function, script: &Script) {
        let recorded = std::mem::take(&mut self.receiver_calls);
        let mut calls = recorded.calls.into_inner();
        if calls.is_empty() {
            return;
        }
        let made: Made = func
            .blocks
            .iter()
            .flat_map(|(&block, body)| {
                let statements = body.statements.iter().enumerate();
                statements.map(move |(index, statement)| ((block, index), statement))
            })
            .filter_map(|(at, statement)| Some((at, self.widget_assignment(statement)?)))
            .collect();
        // A call inside a script the statement keeps has no place in a block,
        // so nothing here checks it.
        let placed: FxHashSet<Span> = (func.blocks.values())
            .flat_map(|block| block.statements.iter().map(Statement::span))
            .collect();
        let held: FxHashSet<&str> = made.values().map(|(name, _)| name.as_str()).collect();
        calls.retain(|span, calls| {
            placed.contains(span) && calls.iter().all(|call| held.contains(call.name.as_str()))
        });
        if calls.is_empty() || !self.only_seen_writers(func, script, &held) {
            return;
        }
        loop {
            let failed = self.failed_receiver_calls(func, &calls, &made);
            if failed.is_empty() {
                break;
            }
            calls.retain(|span, _| !failed.contains(span));
            if calls.is_empty() {
                return;
            }
        }
        for block in func.blocks.values_mut() {
            block
                .statements
                .retain(|statement| !is_effect_of(statement, &calls));
        }
        if (recorded.frame_writers.iter()).all(|span| calls.contains_key(span)) {
            func.caller_frame_barrier = func.caller_frame_barrier_except_computed_heads;
            func.callee_names.unspelled_writes = recorded.unspelled_writes_beside;
        }
    }

    /// The variable a statement sets to a new widget, with the widget's class.
    fn widget_assignment(&self, statement: &Statement) -> Option<(String, &'static str)> {
        let Statement::AssignValue {
            name,
            tokens: Some(tokens),
            span,
            ..
        } = statement
        else {
            return None;
        };
        let WordExpr::CommandSubstitution { spelling, .. } = tokens.words().last()? else {
            return None;
        };
        let inner = spelling.strip_prefix('[')?;
        let commands =
            tokenise_command_words(inner.strip_suffix(']').unwrap_or(inner), self.config);
        let [words] = commands.as_slice() else {
            return None;
        };
        let head = words.first()?.literal()?;
        let path = words.get(1)?.literal()?;
        let spec = self.registry.get(head)?;
        let class = spec.object_class?;
        if spec.creates_instance_at != Some(0)
            || !path.starts_with('.')
            || name.contains(['(', ':'])
        {
            return None;
        }
        let bindings = self.bindings_before_call(*span);
        let namespace = self.invocation_namespace.for_head(head)?;
        let own_builtin = |name: &str| {
            let own = tcl_syntax::naming::normalise_qualified_name(name);
            bindings.targets(name, namespace).iter().all(|target| {
                target.registry_backed
                    && target.prepended.is_empty()
                    && tcl_syntax::naming::normalise_qualified_name(&target.command) == own
            })
        };
        // The module's own `unknown` answers for a widget that is gone.
        let builtin = !self.head_is_unseen(bindings, head, &[path], ComputedCommand::Runs)
            && own_builtin(head)
            && own_builtin("unknown");
        // The module binds no command of its own to the path, by any name.
        let path_is_the_widget = self.command_bindings.resolve_head(
            crate::realm::HeadSpelling::Literal(path),
            &self.invocation_namespace,
            self.registry,
        ) == crate::realm::HeadVerdict::Unknown;
        (builtin && path_is_the_widget).then(|| (name.clone(), class.class_name))
    }

    /// Whether only the function's own statements write the variables `held`:
    /// unlinked locals no callee aliases, or global ones no callback writes.
    fn only_seen_writers(&self, func: &Function, script: &Script, held: &FxHashSet<&str>) -> bool {
        let traces = func.blocks.values().any(|block| {
            block.statements.iter().any(|statement| {
                let Some(words) = crate::ir_helpers::statement_command_words(statement) else {
                    return false;
                };
                let spellings: Vec<&str> = words
                    .iter()
                    .skip(1)
                    .map(|word| word.literal().unwrap_or_default())
                    .collect();
                words[0].literal().is_some_and(|head| {
                    self.registry
                        .call_traits(head, &spellings)
                        .contains(Traits::ESTABLISHES_VARIABLE_TRACE)
                })
            })
        });
        let aliased = func.alias_observations.has_opaque_scope_alias
            || (held.iter()).any(|&name| func.alias_observations.names.contains(name));
        if traces || aliased {
            return false;
        }
        if self.is_proc_body {
            return self.owns_locals
                && super::global_write_info::linked_locals(
                    script,
                    self.registry,
                    &self.command_bindings,
                    &self.invocation_namespace,
                )
                .is_some_and(|linked| held.iter().all(|&name| !linked.contains(name)));
        }
        self.unseen_writers
            .as_ref()
            .is_some_and(|writers| held.iter().all(|&name| !writers.names.contains(name)))
    }

    /// The spans among `calls` that the assumption does not hold for.
    fn failed_receiver_calls(
        &self,
        func: &Function,
        calls: &FxHashMap<Span, Vec<ReceiverCall>>,
        made: &Made,
    ) -> FxHashSet<Span> {
        // A handler is entered from the middle of what it protects.
        let mut entry: FxHashMap<BlockId, Held> = (func.exception_edges.iter())
            .map(|&(_, handler)| handler)
            .chain(func.region_entries.iter().map(|region| region.handler))
            .chain(func.catch_ends.iter().map(|end| end.end))
            .chain([func.entry])
            .map(|block| (block, Held::default()))
            .collect();
        let mut failed = FxHashSet::default();
        let mut work: Vec<BlockId> = entry.keys().copied().collect();
        while let Some(id) = work.pop() {
            let Some(block) = func.blocks.get(&id) else {
                continue;
            };
            let mut held = entry[&id].clone();
            self.run_block(func, (id, block), (calls, made), &mut held, &mut failed);
            for next in block.successors() {
                let changed = match entry.entry(next) {
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        slot.insert(held.clone());
                        true
                    }
                    std::collections::hash_map::Entry::Occupied(mut slot) => {
                        let before = slot.get().len();
                        slot.get_mut()
                            .retain(|name, class| held.get(name) == Some(class));
                        slot.get().len() != before
                    }
                };
                if changed {
                    work.push(next);
                }
            }
        }
        failed
    }

    /// Carry `held` over one block, noting each call it fails.
    fn run_block(
        &self,
        func: &Function,
        (id, block): (BlockId, &Block),
        (calls, made): (&FxHashMap<Span, Vec<ReceiverCall>>, &Made),
        held: &mut Held,
        failed: &mut FxHashSet<Span>,
    ) {
        for (index, statement) in block.statements.iter().enumerate() {
            let span = statement.span();
            let mut written = crate::ssa::defs_of_with_registry(statement, Some(self.registry));
            written.extend(crate::ssa::switch_may_defs(statement, self.registry));
            if let Some(calls) = calls.get(&span)
                && !calls.iter().all(|call| {
                    held.get(&call.name)
                        .is_some_and(|class| call.is_quiet(class, self.registry))
                        && !written.iter().any(|name| place_base(name) == call.name)
                })
            {
                failed.insert(span);
            }
            if !is_effect_of(statement, calls) && self.may_write_any(func, statement, calls) {
                held.clear();
            }
            for name in &written {
                held.remove(place_base(name).trim_start_matches(':'));
            }
            if let Some((name, class)) = made.get(&(id, index)) {
                held.insert(name.clone(), class);
            }
        }
    }

    /// Whether `statement` may write a variable its definitions do not name.
    fn may_write_any(
        &self,
        func: &Function,
        statement: &Statement,
        calls: &FxHashMap<Span, Vec<ReceiverCall>>,
    ) -> bool {
        if matches!(
            statement,
            Statement::Barrier { .. } | Statement::UpFrame { .. }
        ) || crate::ssa::is_unseen_call_marker(statement)
            || !crate::ir_helpers::nested_bodies(statement).is_empty()
        {
            return true;
        }
        // The recorded calls are the only computed writers of their statement.
        !calls.contains_key(&statement.span())
            && crate::dynamic_names::statement_barrier_in_cfg(
                statement,
                func,
                self.registry,
                self.config,
            )
            .writes
    }

    /// The direct call `stmt` as a receiver call; `None` for a literal head.
    pub(super) fn direct_receiver_call(&self, stmt: &Statement) -> Option<ReceiverCall> {
        if statement_has_literal_head(stmt) {
            return None;
        }
        ReceiverCall::of(
            &crate::ir_helpers::statement_command_words(stmt)?,
            self.config,
        )
    }
}

/// Whether `statement` is the marker or the barrier of one of `calls`.
fn is_effect_of(statement: &Statement, calls: &FxHashMap<Span, Vec<ReceiverCall>>) -> bool {
    matches!(
        statement.synthetic_marker(),
        Some(SyntheticMarker::UnseenCall | SyntheticMarker::GlobalFrameScript)
    ) && calls.contains_key(&statement.span())
}
