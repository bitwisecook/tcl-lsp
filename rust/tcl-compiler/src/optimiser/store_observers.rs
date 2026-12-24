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

//! Who observes a store beyond what SSA sees.
//!
//! The name-level SSA links a store to the reads it records. Other parties
//! may read the cell too: another frame through `global`, `variable` or
//! `upvar`; another name of the same cell (`upvar 0`, or `g` and `::g` in
//! the root frame); a procedure a call hands the name to; a trace; and code
//! the module cannot see. Every rewrite that deletes, folds or moves a store,
//! and every analysis that propagates a value through one, asks this module
//! rather than building its own set.
//!
//! [`ObservedNames`] answers per name and reads no unseen-code policy, so a
//! diagnostic may ask it too. [`StoreObservers`] adds what code the module
//! cannot see may do, from [`crate::unseen_effects::UnseenEffects`] under
//! [`Policy::Sound`], and answers per store. See
//! `docs/design/compiler/precision-limitations.md`.

use std::collections::{BTreeSet, HashSet};

use tcl_registry::CommandRegistry;

use crate::cfg::{BlockId, Function as CfgFunction, Terminator};
use crate::compilation_unit::FunctionUnit;
use crate::ir::{Statement, SyntheticMarker};
use crate::ssa::SsaFunction;
use crate::unseen_effects::{Policy, UnseenReach};

/// The relative names of `cfg`'s body that the same body also spells
/// absolutely or links another name to, with their array bases: in the root frame `g`, `::g` and
/// `::::g` name one variable, which SSA keys as different names (#2305).
/// Empty outside the root frame. Bases are compared, so an element write
/// through one spelling reaches the array through the other.
#[must_use]
pub(crate) fn root_frame_peers(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
) -> HashSet<String> {
    if !cfg.root_frame {
        return HashSet::new();
    }
    let names = ssa.var_names();
    let linked = crate::var_observability::root_link_targets(cfg, registry);
    let absolute: HashSet<String> = names
        .iter()
        .filter(|name| name.starts_with("::"))
        .chain(&linked)
        .map(|name| crate::naming::split_array_name_braced(name, true).0)
        .map(crate::naming::normalise_qualified_name)
        .collect();
    if absolute.is_empty() {
        return HashSet::new();
    }
    let mut peers = HashSet::new();
    for name in names.iter().filter(|name| !name.starts_with("::")) {
        let base = crate::naming::split_array_name_braced(name, true).0;
        if absolute.contains(&crate::naming::normalise_qualified_name(base)) {
            peers.insert(base.to_owned());
            peers.insert(name.clone());
        }
    }
    peers
}

/// The names of one function a party other than its own SSA reads may
/// observe, and the stores SSA records no use for. Element names are checked
/// with their array base.
pub(crate) struct ObservedNames<'a> {
    /// Names another frame or a trace reaches ([`crate::var_observability`]),
    /// root-frame peers included.
    escaping: HashSet<String>,
    /// Names a `global`, `variable`, `upvar` or literal `trace` statement
    /// of the body binds ([`super::elimination::scan_scope_aliases`]).
    scope_aliases: HashSet<String>,
    /// Names a callee may read through an alias, a same-frame alias target,
    /// and what a flattened `catch` stores last
    /// ([`crate::cfg::Function::alias_observations`]).
    alias_observed: &'a BTreeSet<String>,
    /// Names a computed alias operand may select.
    opaque_alias_vars: Option<&'a [String]>,
    /// Array bases some element of which the function stores.
    element_bases: HashSet<&'a str>,
}

impl<'a> ObservedNames<'a> {
    /// The names `fu` exposes, its aliases resolved under `registry`.
    #[must_use]
    pub(crate) fn of(fu: &'a FunctionUnit, registry: &CommandRegistry) -> Self {
        Self {
            escaping: crate::var_observability::analyse_var_observability(
                &fu.cfg, &fu.ssa, registry,
            )
            .escaping_var_names(),
            scope_aliases: super::elimination::scan_scope_aliases(&fu.cfg, registry),
            alias_observed: &fu.cfg.alias_observations.names,
            opaque_alias_vars: fu
                .cfg
                .alias_observations
                .has_opaque_scope_alias
                .then(|| fu.ssa.var_names()),
            element_bases: fu
                .def_use
                .chains
                .keys()
                .filter_map(|(name, _)| name.split_once('(').map(|(base, _)| base))
                .collect(),
        }
    }

    /// Whether another frame, another name of the same cell, a callee or a
    /// trace may reach `name`.
    #[must_use]
    pub(crate) fn reaches(&self, name: &str) -> bool {
        if self.opaque_alias_vars.is_some() {
            return true;
        }
        let base = crate::naming::normalise_var_name(name);
        [name, base].into_iter().any(|name| {
            self.escaping.contains(name)
                || self.scope_aliases.contains(name)
                || self.alias_observed.contains(name)
        })
    }

    /// Whether a store to `name` is observed though SSA records no read of
    /// it: the empty name's by-name reads (`[set {}]`, #2260), and a scalar a
    /// later element store of the same base observes, since that store
    /// raises while the name is a scalar (`set y 0; set y(c) 3`, #2350).
    #[must_use]
    pub(crate) fn read_outside_ssa(&self, name: &str) -> bool {
        crate::naming::normalise_var_name(name).is_empty()
            || (!name.contains('(') && self.element_bases.contains(name))
    }

    /// [`Self::reaches`] or [`Self::read_outside_ssa`].
    #[must_use]
    pub(crate) fn observes(&self, name: &str) -> bool {
        self.reaches(name) || self.read_outside_ssa(name)
    }

    /// The names a `global`, `variable`, `upvar` or literal `trace`
    /// statement of the body binds.
    #[must_use]
    pub(crate) const fn scope_aliases(&self) -> &HashSet<String> {
        &self.scope_aliases
    }

    /// Every name [`Self::reaches`], spelled as the function spells it.
    #[must_use]
    pub(crate) fn reached(&self) -> HashSet<String> {
        let mut names = self.escaping.clone();
        names.extend(self.scope_aliases.iter().cloned());
        names.extend(self.alias_observed.iter().cloned());
        if let Some(variables) = self.opaque_alias_vars {
            names.extend(variables.iter().cloned());
        }
        names
    }
}

/// What, besides a read the SSA records, may observe a store of one function:
/// the names it exposes ([`ObservedNames`]), and what code the module cannot
/// see may do. A rewrite reads that code under [`Policy::Sound`]: a file a
/// procedure sources runs in its frame, any other command reaches it through
/// `uplevel 1` or `upvar 1`, and at the top level any such code names a
/// global (#2142, #2881). Such code may read the value a store leaves, and a
/// write trace it added before a store fires on that store. One exception
/// keeps a fact the module has: a call the CFG cannot bind where the caller's
/// text sits, whose every command is a pure procedure of the module surely
/// defined before the caller may first run
/// ([`crate::interprocedural::ProcSummary::defined_callees`]), runs that
/// procedure's body, which reads and traces nothing of the caller's.
pub(crate) struct StoreObservers<'a> {
    fu: &'a FunctionUnit,
    names: ObservedNames<'a>,
    unseen: UnseenReach<'a>,
}

impl<'a> StoreObservers<'a> {
    /// The observers of `fu`'s stores.
    #[must_use]
    pub(crate) fn of(
        fu: &'a FunctionUnit,
        registry: &CommandRegistry,
        interproc: Option<&crate::interprocedural::InterproceduralAnalysis>,
    ) -> Self {
        let quiet = QuietCallees::of(fu, interproc);
        Self {
            fu,
            names: ObservedNames::of(fu, registry),
            unseen: fu
                .unseen_effects
                .view(Policy::Sound)
                .clearing(&fu.cfg, |site| {
                    quiet.marks_only_quiet_calls(fu, site.block, site.index, registry)
                }),
        }
    }

    /// The name-level half.
    #[must_use]
    pub(crate) const fn names(&self) -> &ObservedNames<'a> {
        &self.names
    }

    /// Whether the store `chain` defines is one the name-level SSA cannot
    /// call dead: a synthetic may-def (base refresh / element fan) is no write
    /// the user made; [`ObservedNames::observes`] the name; code the module
    /// cannot see may read the value the store leaves; or a write trace such
    /// code added before the store fires on it.
    #[must_use]
    pub(crate) fn observe(&self, chain: &crate::def_use::DefUseChain) -> bool {
        let (var, version) = &chain.key;
        self.fu.ssa.is_synthetic_def(
            &chain.definition.block,
            chain.definition.statement_index,
            var,
        ) || self.names.observes(var)
            || self.fu.ssa.name_is_observed_by_unseen_call(var, *version)
            || self
                .fu
                .cfg
                .block_id(&chain.definition.block)
                .zip(usize::try_from(chain.definition.statement_index).ok())
                .is_none_or(|(block, index)| self.traced_unseen_before(block, index))
    }

    /// Whether a write trace code the module cannot see added may fire on a
    /// store at statement `index` of `block`: such code ran before it on some
    /// path.
    #[must_use]
    pub(crate) fn traced_unseen_before(&self, block: BlockId, index: usize) -> bool {
        self.unseen.ran_before_may(block, index)
    }

    /// Whether code the module cannot see may run anywhere in the function,
    /// and so read, or trace, any of its stores.
    #[must_use]
    pub(crate) fn unseen_may_run(&self) -> bool {
        self.unseen.may_run()
    }

    /// Whether code the module cannot see may tell the store spanning `store`
    /// from the same store moved to just before each statement spanning one
    /// of `targets`: a write trace it added fires on the store, or it may run
    /// after the store on a path that reaches no target first. So may a callee
    /// whose summary writes a name it cannot state (`if {[w g]}` where `w` runs
    /// `set ::$nm 7`), which the CFG marks. In a procedure a callee that only
    /// reaches globals counts where a target may follow it: the caller asks
    /// for a store whose name nothing else reaches ([`ObservedNames::observes`]),
    /// so past the last target there is nothing for it to read. A span the CFG
    /// does not hold answers that it may.
    #[must_use]
    pub(crate) fn unseen_observes_move(
        &self,
        store: tcl_lexer::Span,
        targets: &[tcl_lexer::Span],
    ) -> bool {
        if !self.unseen.may_run() && !self.runs_an_opaque_callee() {
            return false;
        }
        if self.unseen.is_unknown() {
            return true;
        }
        let Some(from) = self.position(store, |indices| indices.max()) else {
            return true;
        };
        let Some(stops) = targets
            .iter()
            .map(|&span| self.position(span, |indices| indices.min()))
            .collect::<Option<Vec<_>>>()
        else {
            return true;
        };
        self.traced_unseen_before(from.0, from.1) || self.unseen_runs_from(from, &stops)
    }

    /// The block and index of the statement spanning `span`, the one `pick`
    /// chooses where a marker shares the host's span. A `return` is its block's
    /// terminator, which comes after every statement.
    fn position(
        &self,
        span: tcl_lexer::Span,
        pick: impl Fn(&mut dyn Iterator<Item = usize>) -> Option<usize>,
    ) -> Option<(BlockId, usize)> {
        self.fu.cfg.blocks.iter().find_map(|(&id, block)| {
            let mut indices = block
                .statements
                .iter()
                .enumerate()
                .filter(|(_, stmt)| stmt.span() == span)
                .map(|(index, _)| index);
            let returns = matches!(
                &block.terminator,
                Some(Terminator::Return { span: Some(at), .. }) if *at == span
            );
            pick(&mut indices)
                .or_else(|| returns.then_some(block.statements.len()))
                .map(|index| (id, index))
        })
    }

    fn runs_an_opaque_callee(&self) -> bool {
        self.fu
            .cfg
            .blocks
            .values()
            .any(|block| block.statements.iter().any(marks_an_opaque_callee))
    }

    /// Whether a site kept, or an opaque callee that matters, lies after
    /// statement `from` on a path that meets none of `stops` before it.
    fn unseen_runs_from(&self, from: (BlockId, usize), stops: &[(BlockId, usize)]) -> bool {
        let mut seen = HashSet::new();
        let mut work = vec![(from.0, from.1 + 1)];
        while let Some((block, start)) = work.pop() {
            let stop = stops
                .iter()
                .filter(|(at, index)| *at == block && *index >= start)
                .map(|&(_, index)| index)
                .min();
            let between = |index: usize| index >= start && stop.is_none_or(|stop| index < stop);
            let marked = self.fu.cfg.blocks.get(&block).is_some_and(|body| {
                body.statements.iter().enumerate().any(|(index, stmt)| {
                    between(index)
                        && marks_an_opaque_callee(stmt)
                        && (self.fu.cfg.top_level
                            || stmt.synthetic_marker() != Some(SyntheticMarker::GlobalFrameScript)
                            || stop.is_some()
                            || self.leads_to(block, stops))
                })
            });
            if marked
                || self
                    .unseen
                    .sites()
                    .iter()
                    .any(|site| site.block == block && between(site.index))
            {
                return true;
            }
            if stop.is_some() {
                continue;
            }
            for next in self.fu.cfg.block_successors(block) {
                if seen.insert(next) {
                    work.push((next, 0));
                }
            }
        }
        false
    }

    /// Whether a path leaves `block` for one of `stops`.
    fn leads_to(&self, block: BlockId, stops: &[(BlockId, usize)]) -> bool {
        let mut seen = HashSet::new();
        let mut work = vec![block];
        while let Some(block) = work.pop() {
            for next in self.fu.cfg.block_successors(block) {
                if stops.iter().any(|&(at, _)| at == next) {
                    return true;
                }
                if seen.insert(next) {
                    work.push(next);
                }
            }
        }
        false
    }
}

/// Whether `stmt` marks a callee that may read or write a name of this frame,
/// or a global, that its summary does not state.
fn marks_an_opaque_callee(stmt: &Statement) -> bool {
    matches!(
        stmt.synthetic_marker(),
        Some(SyntheticMarker::GlobalFrameScript | SyntheticMarker::CallerFrameOpaque)
    )
}

/// The procedures of the module a function may call that change nothing and
/// are surely defined before the function may first run: a call to one runs
/// its body, though the CFG, reading bindings in source order, could not bind
/// the call where the caller's text sits.
struct QuietCallees<'a> {
    caller: &'a str,
    names: HashSet<String>,
}

impl<'a> QuietCallees<'a> {
    fn of(
        fu: &'a FunctionUnit,
        interproc: Option<&crate::interprocedural::InterproceduralAnalysis>,
    ) -> Self {
        let names = interproc
            .and_then(|interproc| {
                let summary = interproc.procedures.get(&fu.name)?;
                Some(
                    summary
                        .defined_callees
                        .iter()
                        .filter(|callee| interproc.procedures.get(*callee).is_some_and(|s| s.pure))
                        .cloned()
                        .collect(),
                )
            })
            .unwrap_or_default();
        Self {
            caller: &fu.name,
            names,
        }
    }

    /// Whether the unseen-call marker at `index` of `block` stands for a
    /// statement whose every command, its own and those its words substitute,
    /// is a quiet procedure named literally.
    fn marks_only_quiet_calls(
        &self,
        fu: &FunctionUnit,
        block: BlockId,
        index: usize,
        registry: &CommandRegistry,
    ) -> bool {
        if self.names.is_empty() {
            return false;
        }
        let Some(block) = fu.cfg.blocks.get(&block) else {
            return false;
        };
        let Some(span) = block.statements.get(index).map(Statement::span) else {
            return false;
        };
        let quiet = |head: &str| {
            crate::interprocedural::resolve_internal_call(head, self.caller, &self.names).is_some()
        };
        let mut hosts = block
            .statements
            .iter()
            .filter(|stmt| stmt.span() == span && stmt.synthetic_marker().is_none())
            .peekable();
        hosts.peek().is_some()
            && hosts.all(|stmt| {
                let own = match stmt {
                    Statement::Call { command, .. } | Statement::Barrier { command, .. } => {
                        crate::cfg_builder::statement_has_literal_head(stmt) && quiet(command)
                    }
                    _ => true,
                };
                let nested = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
                own && !nested.opaque
                    && nested.all_commands().all(|words| {
                        words.first().is_some_and(|head| {
                            !head.substituted && !head.expanded && quiet(&head.text)
                        })
                    })
            })
    }
}
