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

//! Two variables of which one exists only with the other (#3814).

use std::cell::Cell;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_registry::value_transfer::{DomainFact, Existence, FactView};
use tcl_registry::{CommandRegistry, Traits};

use super::super::helpers::linked_names;
use super::read_verdict::{Read, ReadFrame};
use crate::cfg::{Block, BlockId};
use crate::compilation_unit::{ExistencePoint, FunctionUnit};
use crate::ir::Statement;
use crate::naming::split_element_ref;
use crate::shimmer::graph::cycle_block_ids;
use crate::ssa::SsaStatement;
use crate::unseen_effects::FunctionCode;

/// Which of two variables exist: the set of the cases that may hold, a bit
/// for each. The guard's variable is the low bit of a case, and the one that
/// is read the high bit.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Cases(u8);

impl Cases {
    const NONE: Self = Self(0);
    const NEITHER: Self = Self(1);
    const ANY: Self = Self(0b1111);
    const GUARD: u8 = 1;
    const READ: u8 = 2;

    const fn join(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The cases after something leaves `variable` bound or unbound, or
    /// either.
    fn after(self, variable: u8, fact: Existence) -> Self {
        let mut cases = Self::NONE;
        for case in (0..4).filter(|case| self.0 & 1 << case != 0) {
            if fact != Existence::Unbound {
                cases.0 |= 1 << (case | variable);
            }
            if !matches!(fact, Existence::Bound(_)) {
                cases.0 |= 1 << (case & !variable);
            }
        }
        cases
    }

    /// The cases in which `variable` exists.
    fn with(self, variable: u8) -> Self {
        let held = (0..4).filter(|case| case & variable != 0);
        Self(self.0 & held.fold(0, |mask, case| mask | 1 << case))
    }
}

/// What the check needs to know about a function, worked out once for it.
#[derive(Default)]
pub(in crate::analyser::diagnostics) struct JointPaths {
    /// The place of each block in `after`.
    places: FxHashMap<BlockId, usize>,
    /// The blocks that follow each one, and whether by an exception. `None`
    /// where one of them is not known.
    after: Vec<Option<Vec<(usize, bool)>>>,
    /// The blocks before each one.
    before: Vec<Vec<usize>>,
    /// The immediate dominator of each block, and how many it has.
    above: Vec<(Option<usize>, usize)>,
    /// Where each name is bound or unbound: the block, the statement in it,
    /// and what that leaves.
    writes: FxHashMap<String, Vec<(usize, usize, Existence)>>,
    /// The blocks that can run again after they have run.
    repeated: FxHashSet<usize>,
    /// The names that `info exists` tests at the end of a block.
    tested: FxHashMap<BlockId, Vec<String>>,
    /// The edge on which a test proves a name to exist.
    proven: FxHashMap<String, FxHashSet<(usize, usize)>>,
    linked: FxHashSet<String>,
    /// Names in scripts whose effect on them is not known.
    spelled: FxHashSet<String>,
    unsets_computed: bool,
    /// The steps taken so far, for all reads of the function.
    steps: Cell<usize>,
}

impl JointPaths {
    /// The guards tried for one read, from the nearest outwards.
    const GUARDS: usize = 4;
    /// The steps after which the other reads of the function stay unproven.
    const STEPS: usize = 1_000_000;

    fn new(fu: &FunctionUnit, registry: &CommandRegistry) -> Self {
        let places: FxHashMap<BlockId, usize> = (fu.ssa.blocks.keys().copied()).zip(0..).collect();
        let mut paths = Self {
            after: vec![None; places.len()],
            before: vec![Vec::new(); places.len()],
            above: vec![(None, 0); places.len()],
            linked: linked_names(fu, registry),
            ..Self::default()
        };
        let exceptions: FxHashSet<_> = fu.cfg.exception_edges.iter().copied().collect();
        let mut raised: FxHashMap<BlockId, Vec<BlockId>> = FxHashMap::default();
        for &(from, to) in &exceptions {
            raised.entry(from).or_default().push(to);
        }
        let mut follow: FxHashMap<BlockId, Vec<BlockId>> = FxHashMap::default();
        for (id, block) in &fu.ssa.blocks {
            let place = places[id];
            let plain = fu.cfg.blocks.get(id).map_or_default(Block::successors);
            let plain = plain
                .into_iter()
                .filter(|&to| !exceptions.contains(&(*id, to)));
            let raised = raised.get(id).into_iter().flatten();
            let edges: Vec<_> = (plain.map(|to| (to, false)))
                .chain(raised.map(|&to| (to, true)))
                .collect();
            paths.after[place] = (edges.iter())
                .map(|&(to, raised)| Some((*places.get(&to)?, raised)))
                .collect();
            follow.insert(*id, edges.into_iter().map(|(to, _)| to).collect());
            for (at, statement) in block.statements.iter().enumerate() {
                for (&symbol, &version) in &statement.defs {
                    let fact = match fu.existence(symbol, ExistencePoint::Version(version)) {
                        FactView::Domain(DomainFact::Existence(fact)) => fact,
                        _ => Existence::MayBound,
                    };
                    let name = fu.ssa.var_name(symbol).to_owned();
                    let writes = paths.writes.entry(name).or_default();
                    writes.push((place, at, fact));
                }
                paths.note_unseen(fu, statement, registry);
            }
        }
        let repeated = cycle_block_ids(&follow);
        paths.repeated = repeated
            .iter()
            .filter_map(|id| places.get(id).copied())
            .collect();
        for (from, after) in paths.after.iter().enumerate() {
            for &(to, _) in after.iter().flatten() {
                paths.before[to].push(from);
            }
        }
        let mut pending = vec![(fu.cfg.entry, None, 0)];
        while let Some((id, parent, depth)) = pending.pop() {
            if let Some(&place) = places.get(&id) {
                paths.above[place] = (parent, depth);
                let below = fu.ssa.dominator_tree.get(&id).into_iter().flatten();
                pending.extend(below.map(|&below| (below, Some(place), depth + 1)));
            }
        }
        for (name, test, entered) in &fu.sccp.existence_guards {
            let tested = paths.tested.entry(*test).or_default();
            tested.push(name.clone());
            if let (Some(&test), Some(&entered)) = (places.get(test), places.get(entered)) {
                let edges = paths.proven.entry(name.clone()).or_default();
                edges.insert((test, entered));
            }
        }
        paths.places = places;
        paths
    }

    /// Note whether `statement` unsets a name it computes, and the names that
    /// a script in it spells.
    fn note_unseen(
        &mut self,
        fu: &FunctionUnit,
        statement: &SsaStatement,
        registry: &CommandRegistry,
    ) {
        let (Statement::Call { args, .. } | Statement::Barrier { args, .. }) = &statement.statement
        else {
            return;
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let head = statement.statement.canonical_command_or_source();
        let traits = registry.invocation_traits(head, &words, registry.own_surface_query());
        let computed = |word: &&str| word.contains(['$', '[']);
        self.unsets_computed |=
            traits.contains(Traits::DESTROYS_VARIABLE) && words.iter().any(computed);
        let scripts = words
            .iter()
            .filter(|word| word.contains(char::is_whitespace));
        let parts = scripts.flat_map(|word| word.split(|c: char| !c.is_alphanumeric() && c != '_'));
        let written: FxHashSet<&str> = (statement.defs.keys())
            .map(|&symbol| fu.ssa.var_name(symbol))
            .collect();
        let unknown = parts.filter(|part| !part.is_empty() && !written.contains(part));
        self.spelled.extend(unknown.map(str::to_owned));
    }

    fn step(&self) -> bool {
        self.steps.set(self.steps.get() + 1);
        self.steps.get() <= Self::STEPS
    }

    /// The names tested where the paths to `block` all pass, from the nearest
    /// outwards: the tests that decide whether it is reached.
    fn guards_before<'p>(
        &'p self,
        fu: &'p FunctionUnit,
        block: BlockId,
    ) -> impl Iterator<Item = &'p str> {
        let parent = |id: &BlockId| fu.ssa.idom.get(id).copied().flatten();
        std::iter::successors(parent(&block), parent)
            .take_while(|_| self.step())
            .filter_map(|id| self.tested.get(&id))
            .flatten()
            .map(String::as_str)
    }

    /// The nearest block that the paths to both `a` and `b` all pass.
    fn common(&self, mut a: usize, mut b: usize) -> Option<usize> {
        while a != b && self.step() {
            let deeper = if self.above[a].1 < self.above[b].1 {
                &mut b
            } else {
                &mut a
            };
            *deeper = self.above[*deeper].0?;
        }
        Some(a)
    }

    /// The blocks on the paths from `start` to `end`.
    fn between(&self, start: usize, end: usize) -> FxHashSet<usize> {
        let mut found = FxHashSet::from_iter([start, end]);
        let mut pending = vec![end];
        while let Some(block) = pending.pop().filter(|_| self.step()) {
            if block != start {
                let before = self.before[block].iter().copied();
                pending.extend(before.filter(|&before| found.insert(before)));
            }
        }
        found
    }

    /// Whether the variable of `read` exists in each case that may hold there.
    fn exists_with(&self, guard: &str, read: &Read<'_>) -> bool {
        let mut writes: FxHashMap<usize, Vec<(usize, u8, Existence)>> = FxHashMap::default();
        for (name, variable) in [(guard, Cases::GUARD), (read.name, Cases::READ)] {
            for &(block, at, fact) in self.writes.get(name).into_iter().flatten() {
                writes.entry(block).or_default().push((at, variable, fact));
            }
        }
        for writes in writes.values_mut() {
            writes.sort_by_key(|&(at, ..)| at);
        }
        let through = |block: usize, cases: Cases, before: usize| {
            let writes = writes.get(&block).into_iter().flatten();
            (writes.take_while(|(at, ..)| *at < before))
                .fold(cases, |cases, &(_, variable, fact)| {
                    cases.after(variable, fact)
                })
        };
        let proven = self.proven.get(guard);
        let Some(&end) = self.places.get(&read.block) else {
            return false;
        };
        // Nothing is bound when the block that all writes pass runs, if it runs
        // once.
        let mut blocks = writes.keys().copied();
        let Some(start) = blocks.try_fold(end, |start, block| self.common(start, block)) else {
            return false;
        };
        let mut outwards = std::iter::successors(Some(start), |&block| self.above[block].0)
            .take_while(|_| self.step());
        let Some(start) = outwards.find(|block| !self.repeated.contains(block)) else {
            return false;
        };
        let between = self.between(start, end);
        let mut entries = FxHashMap::from_iter([(start, Cases::NEITHER)]);
        let mut pending = vec![start];
        while let Some(block) = pending.pop() {
            let Some(after) = self.after[block].as_ref().filter(|_| self.step()) else {
                return false;
            };
            let cases = through(block, entries[&block], usize::MAX);
            for &(next, raised) in after.iter().filter(|(next, _)| between.contains(next)) {
                // What a failing or jumping command leaves is not followed.
                let entering = if raised {
                    Cases::ANY
                } else if proven.is_some_and(|edges| edges.contains(&(block, next))) {
                    cases.with(Cases::GUARD)
                } else {
                    cases
                };
                let known = entries.entry(next).or_insert(Cases::NONE);
                let joined = known.join(entering);
                if joined != *known {
                    *known = joined;
                    pending.push(next);
                }
            }
        }
        let before = usize::try_from(read.index).unwrap_or(usize::MAX);
        let entry = entries.get(&end).copied().unwrap_or(Cases::NONE);
        let cases = through(end, entry, before);
        // No case: what set the guard's variable was not seen.
        cases != Cases::NONE && cases == cases.with(Cases::READ)
    }
}

/// Whether the variable of `read` exists there, as following it together with
/// one that an `info exists` guard tests shows.
pub(super) fn exists_beside_a_guarded_name(
    fu: &FunctionUnit,
    frame: &ReadFrame<'_>,
    read: &Read<'_>,
    code: &FunctionCode<'_>,
) -> bool {
    if !frame.in_procedure || fu.sccp.existence_guards.is_empty() {
        return false;
    }
    let paths = (frame.joint_paths).get_or_init(|| JointPaths::new(fu, code.registry));
    // `frame.supp` and the rest say what else may write a name.
    let is_own = |name: &str| {
        split_element_ref(name).is_none()
            && !frame.params.contains(name)
            && !frame.scope_aliases.contains(name)
            && !paths.linked.contains(name)
            && !frame.extra_known_defined.contains(name)
            && !frame.supp.suppresses(name)
            && !(frame.unseen).may_supply_by_name(name, (read.block, read.index), code)
    };
    if paths.unsets_computed || paths.spelled.contains(read.name) || !is_own(read.name) {
        return false;
    }
    let mut tried: Vec<&str> = Vec::new();
    for guard in paths.guards_before(fu, read.block) {
        if guard == read.name || !paths.writes.contains_key(guard) || tried.contains(&guard) {
            continue;
        }
        if is_own(guard) && paths.exists_with(guard, read) {
            return true;
        }
        tried.push(guard);
        if tried.len() == JointPaths::GUARDS {
            break;
        }
    }
    false
}
