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

//! What the scripts inside a statement's substitutions leave in the names they
//! write (`puts [if $c {set l 4}]`).
//!
//! Each script is solved as the plain statements it holds: lowered, given its
//! own SSA form and constants, and run through the same transfer, so a write
//! inside a substitution is judged as the same write outside one.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::Span;
use tcl_registry::value_transfer::{Existence, HandlerMatch};
use tcl_registry::{ArgRole, CommandRegistry};

use super::{
    NestedWrites, TaintCtx, TaintIndex, TaintLattice, Traits, call_result_taint, code_words,
    expr_taint, expr_yields_boolean, is_sanitiser, solve_taints, var_taint,
};
use crate::analyses::LatticeValue;
use crate::cell_reads::CellRead;
use crate::cfg::{BlockId, BodyFrame, Function as CfgFunction, Terminator};
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::ir::{Script, Statement, TryHandler};
use crate::ir_helpers::{WordStep, script_word_steps, statement_word_steps};
use crate::naming::normalise_var_name;
use crate::rendered_properties::RenderedValueProps;
use crate::sccp::SccpResult;
use crate::script_mentions::ScriptMentions;
use crate::ssa::{
    SsaBlock, SsaFunction, SsaStatement, Symbol, ValueKey, Version, arm_writes_host,
    is_synthetic_statement, word_effects_host,
};

/// The [`NestedScripts`] and [`NestedWrites`] of each statement of a function
/// that an analysis has asked for, kept with the function: they follow from it
/// alone, so a copy starts empty and equality ignores them.
#[derive(Default)]
pub(crate) struct NestedCache {
    scripts: Mutex<KnownScripts>,
    writes: Mutex<FxHashMap<(BlockId, usize), Arc<NestedWrites>>>,
    /// The names that share a place with another spelling (`upvar 0 a b`).
    shared: OnceLock<FxHashSet<Symbol>>,
    /// Where the definition point of each condition or dispatch is.
    markers: OnceLock<FxHashMap<Span, (BlockId, usize)>>,
    /// The scripts already solved for the function around them all.
    built: BuiltScripts,
}

/// The scripts built for one function and for the scripts inside it, by text.
/// A script inside another is met once for each way into the one around it, so
/// without this a text at depth `n` is built about 2ⁿ times.
type ScriptTable = Mutex<FxHashMap<ScriptKey, BuiltScript>>;

/// What one text was built into.
struct BuiltScript {
    /// The names of its function.
    names: Vec<String>,
    /// The solved scripts, by what was known where each starts.
    by_entry: Vec<(EntryFacts, Arc<NestedScript>)>,
}

/// The function owns the table, and the scripts in it only refer to it.
enum BuiltScripts {
    Owned(Arc<ScriptTable>),
    Shared(Weak<ScriptTable>),
}

impl Default for BuiltScripts {
    fn default() -> Self {
        Self::Owned(Arc::default())
    }
}

impl BuiltScripts {
    fn table(&self) -> Option<Arc<ScriptTable>> {
        match self {
            Self::Owned(table) => Some(Arc::clone(table)),
            Self::Shared(table) => table.upgrade(),
        }
    }

    /// The script `key` names, where it was built with the same facts `known`.
    fn get(&self, key: &ScriptKey, known: &Known<'_>) -> Option<Arc<NestedScript>> {
        let table = self.table()?;
        let table = table.lock().unwrap_or_else(PoisonError::into_inner);
        let built = table.get(key)?;
        let facts = known.on_entry(&built.names);
        let mut scripts = built.by_entry.iter();
        scripts
            .find(|(entered, _)| *entered == facts)
            .map(|(_, script)| Arc::clone(script))
    }

    fn insert(&self, key: ScriptKey, entered: EntryFacts, script: &Arc<NestedScript>) {
        let Some(table) = self.table() else {
            return;
        };
        let mut table = table.lock().unwrap_or_else(PoisonError::into_inner);
        let built = table.entry(key).or_insert_with(|| BuiltScript {
            names: script.ssa.var_names().to_vec(),
            by_entry: Vec::new(),
        });
        built.by_entry.push((entered, Arc::clone(script)));
    }

    fn share(&self) -> Self {
        Self::Shared(match self {
            Self::Owned(table) => Arc::downgrade(table),
            Self::Shared(table) => Weak::clone(table),
        })
    }
}

/// What a script is built from, bar what is known where it starts.
#[derive(Clone, PartialEq, Eq, Hash)]
struct ScriptKey {
    /// The script, then the command that reads the names.
    source: String,
    /// How much of `source` is the script.
    len: usize,
    may_skip: bool,
    tested: bool,
    caught: bool,
    top_level: bool,
    frame: BodyFrame,
    namespace: Option<String>,
}

impl NestedCache {
    fn marker(&self, ssa: &SsaFunction, span: Span) -> Option<(BlockId, usize)> {
        let markers = self.markers.get_or_init(|| {
            let mut markers = FxHashMap::default();
            for (&id, block) in &ssa.blocks {
                for (index, stmt) in block.statements.iter().enumerate() {
                    if stmt.statement.synthetic_marker().is_some()
                        && word_effects_host(&block.statements, index).is_none()
                    {
                        markers.insert(stmt.statement.span(), (id, index));
                    }
                }
            }
            markers
        });
        markers.get(&span).copied()
    }

    /// What the commands in the words of the statement `at` write.
    pub(super) fn writes(
        &self,
        at: (BlockId, usize),
        read: impl FnOnce() -> NestedWrites,
    ) -> Arc<NestedWrites> {
        let known = || self.writes.lock().unwrap_or_else(PoisonError::into_inner);
        let held = known().get(&at).cloned();
        held.unwrap_or_else(|| {
            let writes = Arc::new(read());
            known().insert(at, Arc::clone(&writes));
            writes
        })
    }

    /// Whether another spelling writes to `var` too.
    pub(super) fn shares_a_place(&self, ssa: &SsaFunction, var: Symbol) -> bool {
        self.shared_names(ssa).contains(&var)
    }

    fn shared_names(&self, ssa: &SsaFunction) -> &FxHashSet<Symbol> {
        let array = |var| ssa.var_name(var).split('(').next();
        self.shared.get_or_init(|| {
            ssa.cell_reads
                .values()
                .flat_map(HashMap::values)
                .flatten()
                .flat_map(|read| {
                    let other = |source: &ValueKey| (read.symbol, source.0);
                    read.sources.iter().map(other)
                })
                .chain(ssa.cell_ties.iter().copied())
                .filter(|&(read, source)| array(read) != array(source))
                .flat_map(|(read, source)| [read, source])
                .collect()
        })
    }
}

type KnownScripts = FxHashMap<(BlockId, usize), Option<Arc<NestedScripts>>>;

impl Clone for NestedCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for NestedCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for NestedCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NestedCache")
    }
}

/// The scripts inside one statement's substitutions, in evaluation order.
pub(super) struct NestedScripts {
    scripts: Vec<Arc<NestedScript>>,
    /// The names the scripts may write where they cannot be solved, which
    /// leaves `scripts` empty: each keeps the taint it had.
    kept: BTreeSet<String>,
    /// Those of [`Self::kept`] that such a script substitutes.
    kept_reads: BTreeSet<String>,
    /// The variables the statement's own words read, and those the words of
    /// a script's commands do.
    reads: Vec<OwnRead>,
    /// The names the statement also writes, or passes by name, itself.
    own: BTreeSet<String>,
    /// Whether the statement's own write replaces what a script stored.
    own_replaces: bool,
}

struct OwnRead {
    name: String,
    /// How many of the scripts ran before the read.
    after: usize,
    /// The read is in a word of the script that runs next.
    in_script: bool,
}

/// One bracketed script, solved as a function whose last statement reads each
/// name the script may write.
struct NestedScript {
    cfg: CfgFunction,
    ssa: SsaFunction,
    sccp: SccpResult,
    rendered: HashMap<ValueKey, RenderedValueProps>,
    index: TaintIndex,
    /// The names it may write.
    written: Vec<String>,
    /// The version each written name has at the end; `None` where the script
    /// never gets there.
    left: Option<Vec<(String, Symbol, Version)>>,
    /// The commands that may run last, and so give its result.
    last: Vec<(BlockId, usize)>,
    /// The names whose value from before the script it may read.
    entered: BTreeSet<String>,
    /// Whether the expression around the script may skip it.
    may_skip: bool,
    /// The names it writes in a way its own function does not show, as in
    /// `time {set a 1}`, and that a condition takes as written.
    unseen: BTreeSet<String>,
    /// The loop variables it leaves as they were where a loop runs no step.
    unbound: BTreeSet<String>,
    solved: Mutex<(u64, Vec<Solved>)>,
}

/// A solution of a script in one solve of the function, with the entry and the
/// statement of the function it is for.
struct Solved {
    entry: Vec<TaintLattice>,
    position: Option<u32>,
    left: Vec<(String, TaintLattice)>,
    result: bool,
}

/// A number for one solve of a function, whose inputs another may not share.
pub(super) fn next_pass() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The function the statements stand in, with its constants where a solve
/// asks.
#[derive(Clone, Copy)]
pub(super) struct Host<'a> {
    pub(super) cfg: &'a CfgFunction,
    pub(super) ssa: &'a SsaFunction,
    pub(super) sccp: Option<&'a SccpResult>,
}

/// What a statement has to do with the scripts it holds or states the effects
/// of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// It runs them and its own command.
    Whole,
    /// It is the definition point for their effects.
    Effects,
    /// It runs its own command after them, the definition point being the
    /// statement before it.
    Command,
}

/// The scripts of a statement, and how the statement relates to them.
pub(super) struct Placed<'a> {
    pub(super) scripts: Arc<NestedScripts>,
    pub(super) part: Part,
    /// The statements that record the versions the names have where the scripts
    /// start.
    before: Vec<&'a SsaStatement>,
    /// The block and the place in it where the scripts start.
    start: (&'a SsaBlock, usize),
    /// The writes through another spelling that may reach them there.
    cells: Vec<&'a CellRead>,
    /// No script runs around these.
    outermost: bool,
}

/// What a run of the scripts does.
pub(super) struct Run {
    /// What the names it writes hold after each script that writes one, by the
    /// number of scripts run.
    held: FxHashMap<String, Vec<(usize, TaintLattice)>>,
    /// Whether each script returns a tainted value.
    results: Vec<bool>,
}

impl Run {
    /// What `name` holds once `after` scripts have run, where one of them
    /// wrote it.
    fn held(&self, name: &str, after: usize) -> Option<TaintLattice> {
        let steps = self.held.get(name)?;
        let last = steps.iter().rev().find(|(run, _)| *run <= after)?;
        Some(last.1)
    }

    /// What `name` holds after every script, where one wrote it.
    fn left(&self, name: &str) -> Option<TaintLattice> {
        self.held(name, usize::MAX)
    }
}

/// What is known of the names where a script starts.
struct Known<'a> {
    host: Host<'a>,
    /// Where the scripts' effects are stated, and the versions there.
    at: (BlockId, usize),
    before: &'a [&'a SsaStatement],
    /// The names an earlier script of the statement wrote, with the constant
    /// and the binding it left, where it certainly ran.
    moved: HashMap<String, (Option<LatticeValue>, Option<Existence>)>,
}

impl Known<'_> {
    fn constant(&self, name: &str) -> Option<LatticeValue> {
        if let Some((value, _)) = self.moved.get(name) {
            return value.clone();
        }
        let var = self.host.ssa.var_symbol(name)?;
        let version = version_of(var, self.before)?;
        let value = self.host.sccp?.values.get(&(var, version))?;
        matches!(value, LatticeValue::Const(_)).then(|| value.clone())
    }

    fn binding(&self, name: &str) -> Option<Existence> {
        if let Some((_, fact)) = self.moved.get(name) {
            return *fact;
        }
        let var = self.host.ssa.var_symbol(name)?;
        let sccp = self.host.sccp?;
        let (block, index) = self.at;
        sccp.existence_before(block, index, var)
            .or_else(|| sccp.existence_before(block, index + 1, var))
    }

    /// The constants and the set or unset places among `names`.
    fn on_entry(&self, names: &[String]) -> EntryFacts {
        let names = names.iter();
        (
            names
                .clone()
                .filter_map(|name| Some(((name.clone(), 0), self.constant(name)?)))
                .collect(),
            names
                .filter_map(|name| Some((name.clone(), self.binding(name)?)))
                .collect(),
        )
    }

    /// Take what `script` leaves as known to the next one.
    fn advance(&mut self, script: &NestedScript) {
        for (name, var, version) in script.left.iter().flatten() {
            if *version == 0 {
                continue;
            }
            let key = (*var, *version);
            let value = script.sccp.values.get(&key).filter(|_| !script.may_skip);
            let value = value.filter(|value| matches!(value, LatticeValue::Const(_)));
            let fact = script.sccp.existence.get(&key).filter(|_| !script.may_skip);
            self.moved
                .insert(name.clone(), (value.cloned(), fact.copied()));
        }
    }
}

/// The version of `var` in the first of `places` that has one.
fn version_of(var: Symbol, places: &[&SsaStatement]) -> Option<Version> {
    places
        .iter()
        .find_map(|place| place.uses.get(&var).copied())
}

impl<'a> Placed<'a> {
    /// The scripts statement `index` of `block` runs, or states the effects
    /// of; `None` where none writes.
    pub(super) fn of(
        host: Host<'a>,
        (id, block): (BlockId, &'a SsaBlock),
        index: usize,
        ctx: TaintCtx<'_>,
    ) -> Option<Self> {
        let statements = &block.statements;
        if let Some(caught) = arm_writes_host(statements, index) {
            return Self::of_caught(host, (id, block), (index, caught), ctx);
        }
        let stmt = &statements[index].statement;
        let paired = word_effects_host(statements, index);
        let marker = stmt.synthetic_marker().is_some() && paired.is_none();
        let steps = host.cfg.script_words.get(&stmt.span());
        if let Some(steps) = steps.filter(|_| !marker) {
            return Self::of_dispatch(host, steps, (id, block), index, ctx);
        }
        let effects = index
            .checked_sub(1)
            .filter(|&at| word_effects_host(statements, at) == Some(index));
        let (part, at, before) = match (paired, effects) {
            (Some(command), _) => (Part::Effects, command, vec![index, command]),
            (None, Some(effects)) => (Part::Command, index, vec![effects, index]),
            (None, None) => (Part::Whole, index, vec![index]),
        };
        let cells = before
            .iter()
            .flat_map(|&at| host.ssa.cell_reads_at(id, at))
            .collect();
        let before: Vec<&'a SsaStatement> = before.into_iter().map(|at| &statements[at]).collect();
        let start = effects.unwrap_or(index);
        let known = Known {
            host,
            at: (id, start),
            before: &before,
            moved: HashMap::new(),
        };
        let scripts = if let Some(steps) = steps {
            NestedScripts::of((id, at), known, ctx, || {
                NestedScripts::from_steps(steps.clone(), true)
            })
        } else if marker {
            return None;
        } else {
            NestedScripts::of((id, at), known, ctx, || {
                NestedScripts::from_statement(&statements[at].statement, ctx.registry)
            })
        }?;
        Some(Self {
            scripts,
            part: if marker { Part::Effects } else { part },
            before,
            start: (block, start),
            cells,
            outermost: ctx.depth == 0,
        })
    }

    /// The body of the opaque `catch` at `catch`, whose writes the marker at
    /// `marker` states.
    fn of_caught(
        host: Host<'a>,
        (id, block): (BlockId, &'a SsaBlock),
        (marker, catch): (usize, usize),
        ctx: TaintCtx<'_>,
    ) -> Option<Self> {
        let Statement::Call {
            span, args, tokens, ..
        } = &block.statements[catch].statement
        else {
            return None;
        };
        let kinds = &tokens.as_ref()?.argv_kinds;
        let is_braced = kinds.get(1) == Some(&tcl_lexer::TokenType::Str);
        if !is_braced || !host.cfg.opaque_catch_bodies.contains_key(span) {
            return None;
        }
        let before = vec![&block.statements[marker], &block.statements[catch]];
        let known = Known {
            host,
            at: (id, marker),
            before: &before,
            moved: HashMap::new(),
        };
        let scripts = NestedScripts::of((id, marker), known, ctx, || {
            Some(Words {
                steps: vec![WordStep::Script {
                    text: args.first()?.clone(),
                    may_skip: false,
                }],
                own: BTreeSet::new(),
                own_replaces: false,
                branches: false,
                caught: true,
            })
        })?;
        Some(Self {
            scripts,
            part: Part::Effects,
            before,
            start: (block, marker),
            cells: [marker, catch]
                .into_iter()
                .flat_map(|at| host.ssa.cell_reads_at(id, at))
                .collect(),
            outermost: ctx.depth == 0,
        })
    }

    /// The scripts a loop's header or a `switch` ran before the block it is in,
    /// whose words the statement still reads.
    fn of_dispatch(
        host: Host<'a>,
        steps: &[WordStep],
        (id, block): (BlockId, &'a SsaBlock),
        index: usize,
        ctx: TaintCtx<'_>,
    ) -> Option<Self> {
        let statement = &block.statements[index];
        let at = host
            .ssa
            .nested
            .marker(host.ssa, statement.statement.span())?;
        let dispatch = host.ssa.blocks.get(&at.0)?;
        let marker = &dispatch.statements[at.1];
        let before = vec![marker];
        let known = Known {
            host,
            at,
            before: &before,
            moved: HashMap::new(),
        };
        let scripts = NestedScripts::of(at, known, ctx, || {
            NestedScripts::from_steps(steps.to_vec(), true)
        })?;
        Some(Self {
            scripts,
            part: Part::Command,
            before: vec![marker, statement],
            start: (dispatch, at.1),
            cells: host
                .ssa
                .cell_reads_at(at.0, at.1)
                .iter()
                .chain(host.ssa.cell_reads_at(id, index))
                .collect(),
            outermost: ctx.depth == 0,
        })
    }

    /// Whether what the scripts leave in `var` is stated here, and not at a
    /// definition point ahead of the statement.
    pub(super) fn states(&self, var: Symbol) -> bool {
        self.part != Part::Command || !self.before[0].defs.contains_key(&var)
    }

    /// Whether the scripts ran at a definition point in another block, whose
    /// values the statement records no use of.
    pub(super) fn is_apart(&self, index: usize, block: &SsaBlock) -> bool {
        self.part == Part::Command
            && index
                .checked_sub(1)
                .is_none_or(|at| word_effects_host(&block.statements, at) != Some(index))
    }

    /// What the scripts leave in each name they write, run in order from the
    /// values in `taints`.
    pub(super) fn run<S: std::hash::BuildHasher>(
        &self,
        ssa: &SsaFunction,
        taints: &HashMap<ValueKey, TaintLattice, S>,
        ctx: TaintCtx<'_>,
    ) -> Run {
        let kept = self.scripts.kept.iter();
        let kept = kept.map(|name| (name.clone(), vec![(0, self.before(name, ssa, taints))]));
        let mut run = Run {
            held: kept.collect(),
            results: Vec::new(),
        };
        for (index, script) in self.scripts.scripts.iter().enumerate() {
            let held = |name: &str| {
                run.left(name)
                    .unwrap_or_else(|| self.before(name, ssa, taints))
            };
            let entry: Vec<TaintLattice> = script
                .ssa
                .var_names()
                .iter()
                .map(|name| held(name))
                .collect();
            // A name the script reads whose version here nothing records may
            // be tainted, so what the script leaves is no better than what
            // was there.
            let unsure = script
                .entered
                .iter()
                .any(|name| run.left(name).is_none() && self.may_be_missed(name, ssa, taints));
            let (left, result) = script.solve(&entry, ctx);
            let left: Vec<(String, TaintLattice)> = left
                .into_iter()
                .map(|(name, taint)| {
                    let keeps = script.may_skip || unsure || script.unbound.contains(&name);
                    let taint = if keeps {
                        taint.join(held(&name))
                    } else {
                        taint
                    };
                    (name, taint)
                })
                .collect();
            for (name, taint) in left {
                run.held.entry(name).or_default().push((index + 1, taint));
            }
            run.results.push(result);
        }
        run
    }

    /// What the scripts leave in `name`, where they may write it. An element
    /// that only a write of its array may reach keeps what it held.
    pub(super) fn left<S: std::hash::BuildHasher>(
        &self,
        run: &Run,
        name: &str,
        (ssa, taints): (&SsaFunction, &HashMap<ValueKey, TaintLattice, S>),
    ) -> Option<TaintLattice> {
        let kept = || {
            let (array, _) = name.split_once('(')?;
            let kept = run.held.contains_key(array) && !self.scripts.own.contains(name);
            kept.then(|| self.before(name, ssa, taints))
        };
        run.left(name).or_else(kept)
    }

    /// The taint of `name` where the scripts start.
    fn before<S: std::hash::BuildHasher>(
        &self,
        name: &str,
        ssa: &SsaFunction,
        taints: &HashMap<ValueKey, TaintLattice, S>,
    ) -> TaintLattice {
        let var = ssa.var_symbol(name);
        let version = var
            .and_then(|var| version_of(var, &self.before).or_else(|| self.reaching(var)))
            .unwrap_or(0);
        // An element nothing here wrote has the taint its array came with
        // (`$env(HOME)`).
        let array = name
            .split_once('(')
            .filter(|_| self.outermost && version == 0)
            .and_then(|(array, _)| taints.get(&(ssa.var_symbol(array)?, 0)))
            .copied();
        var.and_then(|var| {
            let own = taints.get(&(var, version)).copied();
            let Some(cell) = self.cells.iter().find(|read| read.symbol == var) else {
                return own;
            };
            // The writes that reach the place, its own among them.
            let written = cell.sources.iter().filter_map(|key| taints.get(key));
            let entry = own.filter(|_| version == 0);
            written.copied().chain(entry).reduce(TaintLattice::join)
        })
        .into_iter()
        .chain(array)
        .reduce(TaintLattice::join)
        .unwrap_or(TaintLattice::clean())
    }

    /// The version of `var` that the block leaves where the scripts start.
    fn reaching(&self, var: Symbol) -> Option<Version> {
        let (block, start) = self.start;
        let mut earlier = block.statements[..start].iter().rev();
        earlier
            .find_map(|stmt| stmt.defs.get(&var))
            .or_else(|| block.entry_versions.get(&var))
            .copied()
    }

    /// Whether a value of `name` is tainted and its version here is not known.
    fn may_be_missed<S: std::hash::BuildHasher>(
        &self,
        name: &str,
        ssa: &SsaFunction,
        taints: &HashMap<ValueKey, TaintLattice, S>,
    ) -> bool {
        ssa.var_symbol(name).is_some_and(|var| {
            version_of(var, &self.before).is_none()
                && taints
                    .iter()
                    .any(|(&(other, _), taint)| other == var && taint.is_tainted())
        })
    }

    /// Whether the scripts read a name whose version here is not recorded, so
    /// that a change of its value does not mark the statement.
    pub(super) fn reads_unrecorded(&self, ssa: &SsaFunction) -> bool {
        self.scripts.scripts.iter().any(|script| {
            script.entered.iter().any(|name| {
                ssa.var_symbol(name)
                    .is_some_and(|var| version_of(var, &self.before).is_none())
            })
        })
    }

    /// The taints the statement's own words see: for a name a script writes,
    /// what it holds at each point the words read it, and clean where they
    /// never do. A read inside a script's braces counts where the script
    /// returns a tainted value, or for every script `in_scripts`.
    pub(super) fn view<S: std::hash::BuildHasher>(
        &self,
        run: &Run,
        uses: &HashMap<Symbol, Version>,
        (ssa, taints): (&SsaFunction, &HashMap<ValueKey, TaintLattice, S>),
        in_scripts: bool,
    ) -> HashMap<ValueKey, TaintLattice> {
        let held = |name: &str, after: usize| {
            run.held(name, after)
                .unwrap_or_else(|| self.before(name, ssa, taints))
        };
        let mut view = HashMap::new();
        for (&var, &version) in uses {
            let name = ssa.var_name(var);
            let mut seen = Vec::new();
            let unsolved = in_scripts && !self.scripts.kept.is_empty();
            if !unsolved && run.held.contains_key(name) {
                for read in &self.scripts.reads {
                    if !read.names(name, |other| {
                        ssa.var_symbol(other)
                            .is_some_and(|other| uses.contains_key(&other))
                    }) {
                        continue;
                    }
                    let own = read.in_script && !self.scripts.enters(read.after, name);
                    seen.push(held(name, read.after + usize::from(own)));
                }
                let entered = (0..self.scripts.scripts.len())
                    .filter(|&at| in_scripts || run.results[at])
                    .filter(|&at| self.scripts.enters(at, name))
                    .map(|at| held(name, at));
                seen.extend(entered);
                if self.scripts.kept_reads.contains(name) {
                    seen.push(held(name, 0));
                }
            } else {
                seen.extend(taints.get(&(var, version)).copied());
            }
            if let Some(taint) = seen.into_iter().reduce(TaintLattice::join) {
                view.insert((var, version), taint);
            }
        }
        // A name read here that the statement records no use of is read at
        // version 0.
        for read in &self.scripts.reads {
            if let Some(var) = ssa.var_symbol(&read.name)
                && !uses.contains_key(&var)
                && let Some(taint) = taints.get(&(var, 0))
            {
                view.insert((var, 0), *taint);
            }
        }
        view
    }
}

impl OwnRead {
    /// Whether this reads the place `name`, given which names the statement
    /// records a use of. A key computed at run time may name any element.
    fn names(&self, name: &str, used: impl Fn(&str) -> bool) -> bool {
        if self.name == name {
            return true;
        }
        let Some((base, key)) = self.name.split_once('(') else {
            return false;
        };
        let array = name.split_once('(').map_or(name, |(array, _)| array);
        base == array && (key.contains(['$', '[']) || (array == name && !used(&self.name)))
    }
}

impl NestedScripts {
    fn of(
        at: (BlockId, usize),
        known: Known<'_>,
        ctx: TaintCtx<'_>,
        words: impl FnOnce() -> Option<Words>,
    ) -> Option<Arc<Self>> {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(ctx.depth) {
            return None;
        }
        let cache = &known.host.ssa.nested.scripts;
        let solved = cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&at)
            .cloned();
        solved.unwrap_or_else(|| {
            let scripts = words()
                .map(|words| Self::build(words, known, ctx))
                .map(Arc::new);
            cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(at, scripts.clone());
            scripts
        })
    }

    fn from_statement(stmt: &Statement, registry: &CommandRegistry) -> Option<Words> {
        let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
        if !embedded.writes(registry) {
            return None;
        }
        let (own, own_replaces) = own_writes(stmt, registry);
        Some(Words {
            own,
            own_replaces,
            ..Self::from_steps(statement_word_steps(stmt, registry), false)?
        })
    }

    /// `branches` for the words of a branch, which its arms read once each
    /// operand it needed has run.
    fn from_steps(steps: Vec<WordStep>, branches: bool) -> Option<Words> {
        let steps: Vec<WordStep> = steps
            .into_iter()
            .map(|step| match step {
                WordStep::Script { text, may_skip } => WordStep::Script {
                    text,
                    may_skip: may_skip && !branches,
                },
                read @ WordStep::Read(_) => read,
            })
            .collect();
        steps
            .iter()
            .any(|step| matches!(step, WordStep::Script { .. }))
            .then(|| Words {
                steps,
                own: BTreeSet::new(),
                own_replaces: false,
                branches,
                caught: false,
            })
    }

    fn build(words: Words, mut known: Known<'_>, ctx: TaintCtx<'_>) -> Self {
        let mut scripts = Vec::new();
        let mut reads = Vec::new();
        let mut names = BTreeSet::new();
        let mut solved = true;
        let mut texts = String::new();
        // A `foreach` list and the like have a definition point of their own.
        let stated = known
            .before
            .first()
            .is_some_and(|marker| marker.statement.word_effects_host().is_some());
        let tested = words.branches && !stated;
        for step in words.steps {
            match step {
                WordStep::Read(name) => reads.push(OwnRead {
                    name,
                    after: scripts.len(),
                    in_script: false,
                }),
                WordStep::Script { text, may_skip } => {
                    script_reads(&text, scripts.len(), ctx.registry, 0, &mut reads);
                    names.extend(written_names(&text, ctx.registry));
                    texts.push_str(&text);
                    texts.push('\n');
                    // The script is solved with the registry's commands.
                    solved &= !known.host.cfg.rebound_builtins.may_be_named_in(&text);
                    if !solved {
                        continue;
                    }
                    let Some(script) =
                        NestedScript::new(&text, (may_skip, tested, words.caught), &known, ctx)
                    else {
                        solved = false;
                        continue;
                    };
                    known.advance(&script);
                    scripts.push(script);
                }
            }
        }
        let own = words.own;
        let mut kept_reads = BTreeSet::new();
        if solved && !names_a_place_twice((&scripts, &names), &reads, &own, known.host.ssa) {
            names.clear();
        } else {
            scripts.clear();
            let arrays = names.iter().filter_map(|name| name.split_once('('));
            let arrays: Vec<String> = arrays.map(|(array, _)| array.to_owned()).collect();
            names.extend(arrays);
            let read = names.iter().filter(|name| substitutes(&texts, name));
            kept_reads = read.cloned().collect();
        }
        Self {
            scripts,
            kept: names,
            kept_reads,
            reads,
            own,
            own_replaces: words.own_replaces,
        }
    }

    /// Whether the statement also writes `name`, or an element of it, itself:
    /// an array has the taint of the element written last.
    fn owns(&self, name: &str) -> bool {
        let element = format!("{name}(");
        let next = self.own.range(element.clone()..).next();
        self.own.contains(name) || next.is_some_and(|own| own.starts_with(&element))
    }

    fn enters(&self, script: usize, name: &str) -> bool {
        self.scripts
            .get(script)
            .is_some_and(|script| script.entered.contains(name))
    }

    /// The taint of `name` after the statement, given what the scripts leave
    /// in it and what the statement's own words say.
    pub(super) fn after(
        &self,
        name: &str,
        left: TaintLattice,
        own: impl FnOnce() -> TaintLattice,
    ) -> TaintLattice {
        if self.kept.contains(name) {
            // The words tell what a script that is not solved may store.
            left.join(own())
        } else if !self.owns(name) {
            left
        } else if self.own_replaces || !self.own.contains(name) {
            own()
        } else {
            left.join(own())
        }
    }
}

/// Whether the scripts write a place that they or the statement also name
/// another way (`upvar 0 a b`): a script's own function knows of no such link.
fn names_a_place_twice(
    (scripts, written): (&[Arc<NestedScript>], &BTreeSet<String>),
    reads: &[OwnRead],
    own: &BTreeSet<String>,
    ssa: &SsaFunction,
) -> bool {
    let shared = ssa.nested.shared_names(ssa);
    let is_shared = |name: &&str| {
        !shared.is_empty()
            && ssa
                .var_symbol(name)
                .is_some_and(|var| shared.contains(&var))
    };
    let array = |name: &'_ str| name.split('(').next().unwrap_or_default().to_owned();
    let written: BTreeSet<String> = written
        .iter()
        .map(String::as_str)
        .filter(is_shared)
        .map(array)
        .collect();
    if written.is_empty() {
        return false;
    }
    let named: BTreeSet<String> = scripts
        .iter()
        .flat_map(|script| script.ssa.var_names())
        .chain(reads.iter().map(|read| &read.name))
        .chain(own)
        .map(String::as_str)
        .filter(is_shared)
        .map(array)
        .collect();
    named.union(&written).count() > 1
}

/// What a statement's scripts are built from.
struct Words {
    steps: Vec<WordStep>,
    own: BTreeSet<String>,
    own_replaces: bool,
    /// The words are those of a branch.
    branches: bool,
    /// The script is the body of a `catch`.
    caught: bool,
}

/// The names `stmt` writes itself, or passes by name to a command nothing
/// describes, and whether the write replaces what the name held.
pub(super) fn own_writes(stmt: &Statement, registry: &CommandRegistry) -> (BTreeSet<String>, bool) {
    let (command, args) = match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::Incr { name, .. } => {
            let names = [name.as_str(), normalise_var_name(name)];
            return (names.map(str::to_owned).into(), true);
        }
        Statement::Call { command, args, .. } | Statement::Barrier { command, args, .. } => {
            (command, args)
        }
        _ => return (BTreeSet::new(), false),
    };
    if registry.get(command).is_none() {
        return (args.iter().cloned().collect(), false);
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let positions = |role| registry.arg_indices_for_role(command, &refs, role);
    if super::is_of_a_package(registry, command) {
        let written = positions(ArgRole::VarWrite);
        let leaves =
            |&index: &usize| super::leaves_old_value(registry, (command, &refs), index, true);
        let replaces = !written.iter().any(leaves);
        let names = written.iter().filter_map(|&index| args.get(index).cloned());
        return (names.collect(), replaces);
    }
    let mut own: BTreeSet<String> = positions(ArgRole::VarWrite)
        .into_iter()
        .filter_map(|index| args.get(index).cloned())
        .collect();
    for index in positions(ArgRole::LoopVarList) {
        let list = args.get(index).map_or("", String::as_str);
        own.extend(list.split_whitespace().map(str::to_owned));
    }
    let keeps = Traits::READS_BEFORE_WRITE | Traits::CONDITIONAL_VARIABLE_WRITE;
    (own, !registry.call_traits(command, &refs).intersects(keeps))
}

/// Add the variables that the words of the commands of `script` read, bar
/// those in braces.
fn script_reads(
    script: &str,
    after: usize,
    registry: &CommandRegistry,
    depth: u32,
    out: &mut Vec<OwnRead>,
) {
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return;
    }
    for step in script_word_steps(script, registry) {
        match step {
            WordStep::Read(name) => out.push(OwnRead {
                name,
                after,
                in_script: true,
            }),
            WordStep::Script { text, .. } => script_reads(&text, after, registry, depth + 1, out),
        }
    }
}

/// Whether `text` holds a `$name` or `${name}`.
fn substitutes(text: &str, name: &str) -> bool {
    text.split('$').skip(1).any(|rest| {
        let rest = rest.strip_prefix('{').unwrap_or(rest);
        rest.strip_prefix(name).is_some_and(|rest| {
            !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == ':')
        })
    })
}

/// Whether a command of `text` unsets `name`.
fn destroys(text: &str, name: &str, registry: &CommandRegistry) -> bool {
    let embedded = crate::ir_helpers::text_command_substitutions(&format!("[{text}]"), registry);
    embedded.all_commands().any(|words| {
        let mut words = words.iter().filter_map(|word| word.literal());
        words.next().is_some_and(|command| {
            registry
                .call_traits(command, &[])
                .contains(Traits::DESTROYS_VARIABLE)
        }) && words.any(|word| word == name)
    })
}

/// The names the commands of `text` write.
pub(super) fn written_names(text: &str, registry: &CommandRegistry) -> Vec<String> {
    let embedded = script_commands(text, registry);
    crate::ir_helpers::variable_write_effects_from_commands(embedded.all_commands(), registry).names
}

fn script_commands(
    text: &str,
    registry: &CommandRegistry,
) -> std::rc::Rc<crate::ir_helpers::EvaluatedCommandSubstitutions> {
    crate::ir_helpers::text_command_substitutions(&format!("[{text}]"), registry)
}

/// The commands that may be the last to run ahead of the statement `at`. A
/// branch that reaches the statement by itself, as at the end of a loop, leaves
/// an empty result.
fn last_commands(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    at: (BlockId, usize),
) -> Vec<(BlockId, usize)> {
    let predecessors = cfg.predecessors_fx();
    let mut last = Vec::new();
    let mut seen = FxHashSet::default();
    let mut ends = vec![at];
    while let Some((id, end)) = ends.pop() {
        let Some(block) = ssa.blocks.get(&id) else {
            continue;
        };
        let command = block.statements[..end]
            .iter()
            .rposition(|stmt| !is_synthetic_statement(&stmt.statement));
        if let Some(index) = command {
            last.push((id, index));
            continue;
        }
        for &before in predecessors.get(&id).into_iter().flatten() {
            let goes_on = cfg
                .blocks
                .get(&before)
                .is_some_and(|block| matches!(block.terminator, Some(Terminator::Goto { .. })));
            if goes_on && seen.insert(before) {
                let len = ssa.blocks.get(&before).map_or(0, |b| b.statements.len());
                ends.push((before, len));
            }
        }
    }
    last
}

/// `args` with each braced script `stmt` runs replaced by its last command, as
/// a substitution: that is what gives its result. The whole script stays where
/// that command names something written earlier in it.
fn with_last_commands<'a>(
    stmt: &Statement,
    args: &'a [String],
    ctx: TaintCtx<'_>,
) -> Cow<'a, [String]> {
    let (Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. }) = stmt else {
        return Cow::Borrowed(args);
    };
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let command = stmt.canonical_command_or_source();
    let mut args = Cow::Borrowed(args);
    for index in ctx.registry.plain_body_arg_indices(command, &refs) {
        let braced = tokens
            .as_ref()
            .and_then(|tokens| tokens.argv_kinds.get(index + 1))
            == Some(&tcl_lexer::TokenType::Str);
        let Some(&text) = refs.get(index).filter(|_| braced) else {
            continue;
        };
        let commands =
            crate::segmenter::segment_commands_with_offset_and_config(text, 0, ctx.lexer_config());
        let span = commands.last().map(|last| last.execution_span(text));
        let parts = span.and_then(|span| {
            let (start, end) = (span.start() as usize, span.end() as usize);
            Some((text.get(..start)?, text.get(start..end)?))
        });
        let Some((earlier, last)) = parts else {
            continue;
        };
        let written = written_names(earlier, ctx.registry);
        let mut words = last.split(|c: char| c.is_whitespace() || "{}[]$\"\\;".contains(c));
        if !words.any(|word| written.iter().any(|name| name == word)) {
            args.to_mut()[index] = format!("[{last}]");
        }
    }
    args
}

/// Whether the command `args` belong to gives a report on the script it runs
/// (`time`), and not the script's own result.
fn reports_on_script(registry: &CommandRegistry, command: &str, args: &[&str]) -> bool {
    let traits = registry.call_traits(command, args);
    traits.contains(Traits::DYNAMIC_EVAL_BODY) && !traits.contains(Traits::EVALUATES_CODE)
}

/// The names `text` writes, or none where one has a brace or a backslash.
/// `unbound` are the loop variables it may leave as they were.
fn written_with_arrays(
    text: &str,
    unbound: &BTreeSet<String>,
    registry: &CommandRegistry,
) -> Option<Vec<String>> {
    let mut names = written_names(text, registry);
    if names.iter().any(|name| name.contains(['{', '}', '\\'])) {
        return None;
    }
    // A write of an element is one of its array too, unless it may not happen.
    let arrays = names.iter().filter(|name| !unbound.contains(*name));
    let arrays = arrays.filter_map(|name| name.split_once('('));
    let arrays: BTreeSet<String> = arrays.map(|(array, _)| array.to_owned()).collect();
    names.extend(arrays);
    names.sort_unstable();
    names.dedup();
    Some(names)
}

/// The `names` that `text` writes in a way no statement of `ssa` shows.
fn unshown_writes(
    names: &[String],
    text: &str,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let defined: HashSet<Symbol> = ssa
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .flat_map(|stmt| stmt.defs.keys().copied())
        .collect();
    names
        .iter()
        .filter(|name| {
            ssa.var_symbol(name)
                .is_none_or(|var| !defined.contains(&var))
        })
        .filter(|name| !destroys(text, name, registry))
        .cloned()
        .collect()
}

impl NestedScript {
    /// `tested` for a script in a branch's condition, `caught` for the body of
    /// a `catch`.
    fn new(
        text: &str,
        (may_skip, tested, caught): (bool, bool, bool),
        known: &Known<'_>,
        ctx: TaintCtx<'_>,
    ) -> Option<Arc<Self>> {
        let registry = ctx.registry;
        let dialect = registry.profile();
        let config = tcl_lexer::LexerConfig::for_profile(dialect);
        let embedded = script_commands(text, registry);
        let unbound = crate::ir_helpers::variables_a_loop_may_leave(&embedded, registry);
        let names = written_with_arrays(text, &unbound, registry)?;
        // The function has a version for each name some statement of it reads,
        // so the last one reads the names of the scripts inside this one too.
        let mut read: BTreeSet<&str> = names.iter().map(String::as_str).collect();
        read.extend(
            text.split(|c: char| c.is_whitespace() || "{}[]$\"\\;".contains(c))
                .flat_map(|word| [Some(word), word.split_once('(').map(|(array, _)| array)])
                .flatten()
                .filter(|word| known.host.ssa.var_symbol(word).is_some()),
        );
        let mut source = format!("{text}\n\nlist");
        for name in read {
            source.push_str(" ${");
            source.push_str(name);
            source.push('}');
        }
        let key = ScriptKey {
            len: text.len(),
            source,
            may_skip,
            tested,
            caught,
            top_level: known.host.cfg.top_level,
            frame: known.host.cfg.frame,
            namespace: known.host.cfg.variable_namespace.clone(),
        };
        let built = &known.host.ssa.nested.built;
        if let Some(script) = built.get(&key, known) {
            return Some(script);
        }
        let mut module =
            crate::lowering::lower_to_ir_with_dialect(&key.source, registry, config, dialect);
        if caught {
            catch_before_last(&mut module.top_level);
        }
        let mut cfg = crate::cfg_builder::build_cfg_with_registry_and_config(
            &module, false, registry, config,
        )
        .top_level;
        run_in_frame_of(&mut cfg, known.host.cfg);
        if crate::ssa::is_complexity_guarded(&cfg) {
            return None;
        }
        let mut ssa = crate::ssa::build_ssa_for_entry(&cfg, registry, config, None);
        ssa.nested.built = built.share();
        let facts = known.on_entry(ssa.var_names());
        let mutations = crate::command_binding::scan_module_command_mutations(&module, registry);
        let sccp = solve_constants(
            (&module, &mutations),
            (&cfg, &ssa),
            &facts,
            registry,
            config,
        );
        let (_, taken) = sccp.taken_edges(cfg.entry);
        crate::cell_reads::restrict_to_edges(&cfg, &mut ssa, registry, &taken, &mutations);
        let rendered =
            crate::rendered_properties::propagate_rendered_props(&cfg, &ssa, &sccp, registry);
        let end = u32::try_from(text.len() + 2).unwrap_or(u32::MAX);
        let mut left = None;
        let mut last = Vec::new();
        let mut entered = BTreeSet::new();
        for (id, block) in &ssa.blocks {
            if !sccp.executable_blocks.contains(id) {
                continue;
            }
            for (index, stmt) in block.statements.iter().enumerate() {
                if stmt.statement.span().start() == end {
                    last = last_commands(&cfg, &ssa, (*id, index));
                    let version = |name: &String| {
                        let var = ssa.var_symbol(name)?;
                        Some((name.clone(), var, *stmt.uses.get(&var)?))
                    };
                    left = Some(names.iter().filter_map(version).collect());
                } else {
                    let first = stmt.uses.iter().filter(|&(_, &version)| version == 0);
                    entered.extend(first.map(|(&var, _)| ssa.var_name(var).to_owned()));
                    // A name with no version yet is not in the uses.
                    let inside =
                        ScriptMentions::of_statement(&stmt.statement, registry, cfg.top_level)
                            .among(ssa.var_names().iter().map(String::as_str))
                            .into_iter()
                            .filter(|name| {
                                ssa.var_symbol(name)
                                    .is_some_and(|var| !stmt.uses.contains_key(&var))
                            });
                    entered.extend(inside);
                }
            }
        }
        let unseen = if tested {
            unshown_writes(&names, text, &ssa, registry)
        } else {
            BTreeSet::new()
        };
        let index = TaintIndex::new(&cfg, &ssa);
        entered.extend(unbound.iter().cloned());
        let script = Arc::new(Self {
            cfg,
            ssa,
            sccp,
            rendered,
            index,
            written: names,
            left,
            last,
            entered,
            may_skip,
            unseen,
            unbound,
            solved: Mutex::default(),
        });
        built.insert(key, facts, &script);
        Some(script)
    }

    /// What the script leaves in the names it writes, entered with `entry`,
    /// the taint of each of its names.
    fn solve(
        &self,
        entry: &[TaintLattice],
        ctx: TaintCtx<'_>,
    ) -> (Vec<(String, TaintLattice)>, bool) {
        {
            let known = self.solved.lock().unwrap_or_else(PoisonError::into_inner);
            let mut solved = known.1.iter().filter(|_| known.0 == ctx.pass);
            if let Some(solved) = solved
                .find(|solved| solved.position == ctx.source_position && solved.entry == entry)
            {
                return (solved.left.clone(), solved.result);
            }
        }
        let Some(left) = &self.left else {
            // Nothing reads what the script stored.
            let clean = |name: &String| (name.clone(), TaintLattice::clean());
            return (self.written.iter().map(clean).collect(), false);
        };
        let mut taints: HashMap<ValueKey, TaintLattice> = self
            .ssa
            .var_names()
            .iter()
            .zip(entry)
            .filter(|(_, taint)| taint.is_tainted())
            .filter_map(|(name, taint)| Some(((self.ssa.var_symbol(name)?, 0), *taint)))
            .collect();
        solve_taints(
            (&self.cfg, &self.ssa, &self.sccp),
            &self.index,
            TaintCtx {
                ssa: &self.ssa,
                depth: ctx.depth + 1,
                shared: None,
                ..ctx
            },
            Some(&self.rendered),
            &mut taints,
        );
        let left: Vec<(String, TaintLattice)> = left
            .iter()
            .map(|(name, var, version)| {
                let taint = taints.get(&(*var, *version)).copied();
                let taint = taint.filter(|_| !self.unseen.contains(name));
                (name.clone(), taint.unwrap_or(TaintLattice::clean()))
            })
            .collect();
        let ctx = TaintCtx {
            ssa: &self.ssa,
            depth: ctx.depth + 1,
            shared: None,
            ..ctx
        };
        let result = self.last.iter().any(|&at| self.gives(at, &taints, ctx));
        let mut known = self.solved.lock().unwrap_or_else(PoisonError::into_inner);
        if known.0 != ctx.pass {
            *known = (ctx.pass, Vec::new());
        }
        known.1.push(Solved {
            entry: entry.to_vec(),
            position: ctx.source_position,
            left: left.clone(),
            result,
        });
        (left, result)
    }

    /// Whether the command at `(id, index)` gives a tainted result.
    fn gives(
        &self,
        (id, index): (BlockId, usize),
        taints: &HashMap<ValueKey, TaintLattice>,
        ctx: TaintCtx<'_>,
    ) -> bool {
        let ssa = &self.ssa;
        let Some(block) = ssa.blocks.get(&id) else {
            return false;
        };
        let cell_view = ssa.cell_view(id, index, &block.statements[index]);
        let (stmt, uses) = (&cell_view.statement, &cell_view.uses);
        let stored = || {
            let stored = cell_view.defs.iter();
            let stored = stored.filter_map(|(&var, &version)| taints.get(&(var, version)));
            stored.copied().any(TaintLattice::is_tainted)
        };
        let host = Host {
            cfg: &self.cfg,
            ssa,
            sccp: Some(&self.sccp),
        };
        let view = Placed::of(host, (id, block), index, ctx).map(|placed| {
            let run = placed.run(ssa, taints, ctx);
            placed.view(&run, uses, (ssa, taints), false)
        });
        let seen = view.as_ref().unwrap_or(taints);
        match stmt {
            Statement::Call { args, .. } | Statement::Barrier { args, .. } => {
                let command = stmt.canonical_command_or_source();
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                if reports_on_script(ctx.registry, command, &refs)
                    || is_sanitiser(ctx.registry, command, &refs)
                    || tcl_registry::taint::gives_a_count(ctx.registry, command, &refs)
                {
                    return false;
                }
                // `set a` and `append a x` give what the name holds.
                let read = ctx
                    .registry
                    .arg_indices_for_role(command, &refs, ArgRole::VarRead);
                let mut read = read.into_iter().filter_map(|index| args.get(index));
                let stored = cell_view.defs.iter().any(|(&var, &version)| {
                    args.iter().any(|arg| arg == ssa.var_name(var))
                        && taints
                            .get(&(var, version))
                            .is_some_and(|taint| taint.is_tainted())
                });
                let args = code_words::evaluated_statement_args(stmt, args, ctx);
                let args = with_last_commands(stmt, &args, ctx);
                read.any(|name| var_taint(name, uses, seen, ssa).is_tainted())
                    || stored
                    || call_result_taint((command, &args, &refs), uses, seen, ctx).is_tainted()
            }
            Statement::ExprEval { expr, .. } => {
                !expr_yields_boolean(expr) && expr_taint(expr, uses, seen, ctx).is_tainted()
            }
            _ => stored(),
        }
    }
}

/// Put every statement of `script` but the last in a `try` that catches what a
/// `catch` does, so that any of them may be the one that ends the body.
fn catch_before_last(script: &mut Script) {
    let Some(last) = script.statements.pop() else {
        return;
    };
    let body = std::mem::take(script);
    let start = body.statements.first().map_or(last.span(), Statement::span);
    let span = Span::new(start.start(), last.span().start());
    let handler = |code: &str| TryHandler {
        kind: HandlerMatch::CompletionCode,
        match_arg: code.to_owned(),
        trap_pattern: None,
        var_name: None,
        vars_word: None,
        options_var: None,
        body: Script::default(),
        body_span: span,
        fallthrough: false,
    };
    script.statements = vec![
        Statement::Try {
            span,
            body,
            body_span: span,
            handlers: ["error", "return", "break", "continue"].map(handler).into(),
            finally_body: None,
            finally_span: None,
            raw_args: Vec::new(),
        },
        last,
    ];
}

/// Give the script of `cfg` the frame and the namespace of `function`.
pub(crate) fn run_in_frame_of(cfg: &mut CfgFunction, function: &CfgFunction) {
    cfg.top_level = function.top_level;
    cfg.frame = function.frame;
    cfg.variable_namespace
        .clone_from(&function.variable_namespace);
}

/// The constants, and the set or unset places, known where a script starts.
pub(crate) type EntryFacts = (
    HashMap<(String, Version), LatticeValue>,
    HashMap<String, Existence>,
);

/// The constants and reachable code of a nested script, entered with the
/// `constants` and the set or unset `places` known where it starts.
pub(crate) fn solve_constants(
    (module, mutations): (
        &crate::ir::Module,
        &crate::command_binding::ModuleCommandMutations,
    ),
    (cfg, ssa): (&CfgFunction, &SsaFunction),
    (constants, places): &EntryFacts,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> SccpResult {
    let computed = crate::dynamic_names::dynamic_name_barrier_from(
        cfg,
        crate::dynamic_names::DynamicNameBarrier::default(),
        registry,
        config,
    );
    crate::sccp::sccp_with_builtin_folds(
        cfg,
        ssa,
        Some(constants),
        crate::tcl_expr_eval::FoldPolicy::from_registry(registry),
        &HashSet::new(),
        crate::sccp::TraceInputs {
            registry,
            traced_variables: &module.traced_variables,
            has_dynamic_variable_trace: module.has_dynamic_variable_trace
                || computed.writes
                || computed.destroys,
            deferred_writes: &module.deferred_writes,
            analysis_context: None,
            existence: Some(crate::sccp::ExistenceEntry {
                params: &[],
                object_state: None,
                initial_global: false,
                connection_scoped: None,
                dynamic_trace: module.has_dynamic_variable_trace || module.deferred_writes.any,
                config,
                caller_places: None,
                host_places: Some(places),
            }),
        },
        Some(crate::sccp::BuiltinFoldInputs {
            registry,
            mutations,
            dialect: None,
            defining_class: None,
            registry_engine: false,
            trust: crate::sccp::FoldTrust::ObservedBindings,
            proven_pure_parameters: false,
        }),
    )
}
