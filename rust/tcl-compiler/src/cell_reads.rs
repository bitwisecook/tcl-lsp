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

//! Per-cell reaching writes for names one frame spells two ways.
//!
//! SSA versions each spelling of a variable on its own, but an `upvar 0`
//! alias, a `global` link and its `::` spelling, two links to one caller
//! cell, and the root-frame `x` and `::x` all name one Tcl cell. A write
//! through any spelling replaces the cell's value, which every other spelling
//! then reads. [`CellReads`] records, at each read of such a name that a write
//! through another spelling may reach, the writes that may supply the value
//! (#2823).
//!
//! A forward dataflow tracks, at each point, the cells each spelling may name
//! and the writes each cell may hold. A spelling starts on its own cell (the
//! root frame's `x` and `::x` share one); a link points its local at the cells
//! its target names then; a write goes to the cells its spelling names, and
//! replaces a cell's writes only when the spelling names that cell alone and
//! no link of the function is unresolved. The read's own SSA version joins the
//! view unless every link surely runs the builtin it is spelled as and a write
//! supplies the value on every path ([`CellRead::own`]).
//!
//! An array element with a literal key is a spelling of its own. A link of an
//! array ties each element the frame spells under both names.
//!
//! A link that only binds a name writes no value, but one that also
//! initialises the cell (`variable x v`, `VariableCellAliasTransition::writes_value`)
//! is a write. A function unit recomputes the reads over SCCP's executable
//! edges before taint runs ([`restrict_to_edges`]).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use rustc_hash::FxHashMap;
use tcl_registry::{
    CommandRegistry, StateTransitionDomain, VariableAliasTarget, VariableCellAliasTransition,
};

use crate::cfg::{BlockId, Function as CfgFunction};
use crate::command_binding::ModuleCommandMutations;
use crate::ir_helpers::CommandWord;
use crate::ssa::{SsaFunction, SsaStatement, Symbol, Version};

/// One read of a name whose cell another spelling may have written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellRead {
    /// The name read.
    pub symbol: Symbol,
    /// The version the statement's own SSA use names.
    pub version: Version,
    /// A version no definition holds, which stands for this read's value
    /// in [`SsaFunction::cell_view`].
    pub view: Version,
    /// The writes, through any spelling, that may supply the value.
    pub sources: Vec<(Symbol, Version)>,
    /// Whether [`Self::version`] may supply the value too: a consumer then
    /// joins both.
    pub own: bool,
}

/// [`CellRead`]s by block and statement index. A block's terminator reads at
/// the index after its last statement.
pub type CellReads = HashMap<BlockId, HashMap<usize, Vec<CellRead>>>;

type Cell = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Entry,
    Write(Symbol, Version),
}

/// The index of [`Source::Entry`].
const ENTRY: usize = 0;

/// At one point, the cells each spelling may name and the writes each cell
/// may hold, each with the spellings it is hidden from: a write through a
/// spelling supplies its later reads, whichever cell it names, until the
/// spelling is linked again. `same` holds, for each spelling, the others that
/// surely name the same variable, so such a write supplies their reads too.
///
/// Blocks share what they leave alone: most write few of a script's names.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    names: Vec<Rc<BTreeSet<Cell>>>,
    cells: Vec<Rc<Written>>,
    same: Vec<Rc<BTreeSet<usize>>>,
    /// The spellings linked to a variable of this frame whose name is computed:
    /// a read through one may see any cell's writes.
    any: BTreeSet<usize>,
}

/// A set of [`Model::sources`], by index.
type Sources = Vec<u64>;

fn holds(set: &[u64], source: usize) -> bool {
    set[source / 64] & (1 << (source % 64)) != 0
}

fn insert(set: &mut [u64], source: usize) {
    set[source / 64] |= 1 << (source % 64);
}

/// The sources in `set`, in order.
fn members(set: &[u64]) -> impl Iterator<Item = usize> + '_ {
    set.iter().enumerate().flat_map(|(at, &word)| {
        let rest = |&word: &u64| Some(word & word.wrapping_sub(1));
        std::iter::successors(Some(word), rest)
            .take_while(|&word| word != 0)
            .map(move |word| at * 64 + word.trailing_zeros() as usize)
    })
}

/// The writes a cell may hold.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Written {
    sources: Sources,
    /// For each spelling, those hidden from it, if any.
    hidden: BTreeMap<usize, Sources>,
}

impl Written {
    fn new(model: &Model) -> Self {
        Self {
            sources: model.no_sources(),
            hidden: BTreeMap::new(),
        }
    }

    /// Join what another edge brings: a write is hidden where it is hidden on
    /// each edge that brings it.
    fn join(&mut self, other: &Self) {
        let none = vec![0; self.sources.len()];
        let spellings: Vec<usize> = self
            .hidden
            .keys()
            .chain(other.hidden.keys())
            .copied()
            .collect();
        for spelling in spellings {
            let theirs = other.hidden.get(&spelling).unwrap_or(&none);
            let ours = self.hidden.entry(spelling).or_insert_with(|| none.clone());
            for (at, ours) in ours.iter_mut().enumerate() {
                *ours =
                    (*ours & (theirs[at] | !other.sources[at])) | (theirs[at] & !self.sources[at]);
            }
        }
        for (ours, theirs) in self.sources.iter_mut().zip(&other.sources) {
            *ours |= theirs;
        }
        self.hidden
            .retain(|_, hidden| hidden.iter().any(|&word| word != 0));
    }

    /// Hide each source bar those in `shown` from `spelling`.
    fn hide(&mut self, spelling: usize, shown: &[u64]) {
        let hidden = self.hidden.entry(spelling);
        let hidden = hidden.or_insert_with(|| vec![0; shown.len()]);
        for (hidden, (held, shown)) in hidden.iter_mut().zip(self.sources.iter().zip(shown)) {
            *hidden |= held & !shown;
        }
        if hidden.iter().all(|&word| word == 0) {
            self.hidden.remove(&spelling);
        }
    }

    /// Drop each source bar those in `kept`.
    fn keep(&mut self, kept: &[u64]) {
        for (held, kept) in self.sources.iter_mut().zip(kept) {
            *held &= kept;
        }
        self.hidden.retain(|_, hidden| {
            for (hidden, kept) in hidden.iter_mut().zip(kept) {
                *hidden &= kept;
            }
            hidden.iter().any(|&word| word != 0)
        });
    }

    /// Add `source`, which every spelling sees.
    fn add(&mut self, source: usize) {
        insert(&mut self.sources, source);
        self.hidden.retain(|_, hidden| {
            hidden[source / 64] &= !(1 << (source % 64));
            hidden.iter().any(|&word| word != 0)
        });
    }
}

/// Hide from `to`, in every cell, what is hidden from `from`.
fn copy_hidden(cells: &mut [Rc<Written>], from: Option<usize>, to: usize) {
    for cell in cells {
        let hidden = from.and_then(|from| cell.hidden.get(&from));
        if hidden == cell.hidden.get(&to) {
            continue;
        }
        let hidden = hidden.cloned();
        let cell = Rc::make_mut(cell);
        match hidden {
            Some(hidden) => cell.hidden.insert(to, hidden),
            None => cell.hidden.remove(&to),
        };
    }
}

impl State {
    /// The state of a block no taken edge reaches.
    fn empty(model: &Model) -> Self {
        let (cell, names, same) = (Rc::new(Written::new(model)), Rc::default(), Rc::default());
        Self {
            names: vec![names; model.home.len()],
            cells: vec![cell; model.cell_count],
            same: vec![same; model.home.len()],
            any: BTreeSet::new(),
        }
    }

    /// Join the state another edge brings.
    fn join(&mut self, other: &Self) {
        for (names, from) in self.names.iter_mut().zip(&other.names) {
            if !from.is_subset(names) {
                Rc::make_mut(names).extend(from.iter().copied());
            }
        }
        self.any.extend(&other.any);
        for (partners, from) in self.same.iter_mut().zip(&other.same) {
            if !partners.is_subset(from) {
                Rc::make_mut(partners).retain(|partner| from.contains(partner));
            }
        }
        for (cell, from) in self.cells.iter_mut().zip(&other.cells) {
            if cell == from {
                continue;
            }
            Rc::make_mut(cell).join(from);
        }
    }
}

/// What a link points its local at: the cells a spelling of this frame names
/// when the link runs, or a cell no spelling of this frame names.
#[derive(Clone, Copy)]
enum Target {
    Spelling(usize),
    Cell(Cell),
    /// A variable of this frame with a computed name.
    Any(Cell),
}

/// A link of `local` to `target`. One that `may_not_run` (it sits in an
/// expression or a protected script) adds the target's cells to the local's.
/// An `embedded` one runs in a substitution, as the statement's `command`th
/// substituted command, possibly before a word of the statement reads the local.
#[derive(Clone, Copy)]
struct Link {
    local: usize,
    target: Target,
    may_not_run: bool,
    embedded: bool,
    command: usize,
}

/// A write of `symbol` by a command the statement substitutes, made after the
/// statement's first `after` links. `last` when the statement's own command
/// may write it again once its substitutions have run.
#[derive(Clone, Copy)]
struct EmbeddedWrite {
    after: usize,
    symbol: Symbol,
    may_not_run: bool,
    last: bool,
}

struct Model {
    /// Each spelling a link or the root frame ties to another cell.
    index: HashMap<Symbol, usize>,
    /// The cell each spelling names at entry.
    home: Vec<Cell>,
    cell_count: usize,
    /// What a cell may hold, in order, and the index of each write.
    sources: Vec<Source>,
    source_index: FxHashMap<(Symbol, Version), usize>,
    /// The links each statement makes, in order.
    links_at: HashMap<(BlockId, usize), Vec<Link>>,
    /// The values the commands a statement substitutes write, each placed
    /// after the statement's links that run before it.
    embedded_writes: HashMap<(BlockId, usize), Vec<EmbeddedWrite>>,
    /// Link statements that write no value: their defs bind names, not values.
    binding_only: HashSet<(BlockId, usize)>,
    /// The locals a link statement that also writes a value (`variable x v`)
    /// only binds.
    bound: HashSet<(BlockId, usize, Symbol)>,
    /// Some link's local or target is not literal, so any name may be
    /// retargeted: no write replaces a cell.
    weak: bool,
    /// Every link surely runs the builtin it is spelled as.
    proven: bool,
    /// The cells a computed name may reach: the scalars' and the arrays'.
    any_cells: [Vec<Cell>; 2],
    /// The spellings used as arrays.
    arrays: BTreeSet<usize>,
    /// For a statement whose substitutions link, the points at which it reads
    /// each name, counted in substituted commands run before the read. A name
    /// without an entry may be read at any of them.
    read_points: HashMap<(BlockId, usize), HashMap<Symbol, BTreeSet<usize>>>,
}

/// The links the statements of `func` make to global and namespace variables.
#[must_use]
pub(crate) fn frame_links(
    func: &CfgFunction,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
) -> Vec<FrameLink> {
    link_sites(func, ssa, registry, (None, None), &[]).frame_links()
}

impl Model {
    fn no_sources(&self) -> Sources {
        vec![0; self.sources.len().div_ceil(64)]
    }

    /// Number the writes `ssa` makes through the spellings.
    fn number_sources(&mut self, ssa: &SsaFunction) {
        let defs = ssa.blocks.values().flat_map(|block| &block.statements);
        let defs = defs.flat_map(|statement| &statement.defs);
        let defs = defs.map(|(&symbol, &version)| (symbol, version));
        let markers = ssa.value_clobbers.values().flat_map(HashMap::values);
        let fresh = markers
            .flatten()
            .map(|(&symbol, &(_, fresh))| (symbol, fresh));
        let writes: BTreeSet<Source> = defs
            .chain(fresh)
            .filter(|(symbol, _)| self.index.contains_key(symbol))
            .map(|(symbol, version)| Source::Write(symbol, version))
            .collect();
        self.sources = std::iter::once(Source::Entry).chain(writes).collect();
        let numbered = self.sources.iter().enumerate();
        self.source_index = numbered
            .filter_map(|(at, &source)| match source {
                Source::Write(symbol, version) => Some(((symbol, version), at)),
                Source::Entry => None,
            })
            .collect();
    }
}

/// Compute the per-cell reads of `ssa`, built from `func`, over every edge.
pub(crate) fn compute(func: &CfgFunction, ssa: &mut SsaFunction, registry: &CommandRegistry) {
    (ssa.cell_reads, ssa.cell_ties) = compute_on((func, ssa), registry, None, None);
}

/// Compute `ssa`'s per-cell reads over the `executable` CFG edges only
/// (SCCP's), so a write on a bypass SCCP proves dead reaches no read, as
/// taint's φ join already does. `trust` says which links surely run the
/// builtin they are spelled as.
pub(crate) fn restrict_to_edges(
    func: &CfgFunction,
    ssa: &mut SsaFunction,
    registry: &CommandRegistry,
    executable: &HashSet<(BlockId, BlockId)>,
    trust: &ModuleCommandMutations,
) {
    (ssa.cell_reads, ssa.cell_ties) =
        compute_on((func, ssa), registry, Some(executable), Some(trust));
}

fn compute_on(
    (func, ssa): (&CfgFunction, &SsaFunction),
    registry: &CommandRegistry,
    executable: Option<&HashSet<(BlockId, BlockId)>>,
    trust: Option<&ModuleCommandMutations>,
) -> (CellReads, HashSet<(Symbol, Symbol)>) {
    let mut ties = HashSet::new();
    let Some(model) = model((func, ssa), registry, executable, trust) else {
        return (CellReads::new(), ties);
    };
    let preds = func.predecessors_fx();
    let blocks = rpo(func);
    let mut out: FxHashMap<BlockId, State> = FxHashMap::default();
    let mut waiting: HashSet<BlockId> = blocks.iter().copied().collect();
    while !waiting.is_empty() {
        for &block in &blocks {
            if !waiting.remove(&block) {
                continue;
            }
            let mut state = block_entry(&model, block, func.entry, &preds, &out, executable);
            transfer_block(ssa, &model, block, &mut state, None);
            if out.get(&block) != Some(&state) {
                out.insert(block, state);
                waiting.extend(func.block_successors(block));
            }
        }
        waiting.retain(|block| out.contains_key(block));
    }
    let mut next_view = max_version(ssa);
    let mut reads = CellReads::new();
    for &block in &blocks {
        let mut state = block_entry(&model, block, func.entry, &preds, &out, executable);
        let mut found = Vec::new();
        transfer_block(ssa, &model, block, &mut state, Some(&mut found));
        found.extend(terminator_reads(func, ssa, &model, block, &state));
        add_ties(func, &model, block, &state, &mut ties);
        found.sort_by_key(|(index, read)| (*index, read.symbol.0));
        for (index, mut read) in found {
            next_view += 1;
            read.view = next_view;
            reads
                .entry(block)
                .or_default()
                .entry(index)
                .or_default()
                .push(read);
        }
    }
    (reads, ties)
}

impl SsaFunction {
    /// `statement`, the one at `index` of `block`, with each read of a cell
    /// another spelling may have written naming its [`CellRead::view`].
    #[must_use]
    pub fn cell_view<'s>(
        &self,
        block: BlockId,
        index: usize,
        statement: &'s SsaStatement,
    ) -> Cow<'s, SsaStatement> {
        let Some(reads) = self
            .cell_reads
            .get(&block)
            .and_then(|reads| reads.get(&index))
        else {
            return Cow::Borrowed(statement);
        };
        let mut viewed = statement.clone();
        for read in reads {
            viewed.uses.insert(read.symbol, read.view);
        }
        Cow::Owned(viewed)
    }

    /// The version `symbol`'s own SSA use names where `version` is the
    /// [`CellRead::view`] of one of its reads, else `version`: the one a
    /// definition holds, for a consumer that resolves versions to their
    /// defining statements.
    #[must_use]
    pub fn defined_version(&self, symbol: Symbol, version: Version) -> Version {
        self.cell_reads
            .values()
            .flat_map(HashMap::values)
            .flatten()
            .find(|read| read.symbol == symbol && read.view == version)
            .map_or(version, |read| read.version)
    }

    /// The version of `symbol` the terminator of `block` reads: its
    /// [`CellRead::view`] where another spelling may have written the cell.
    #[must_use]
    pub fn exit_version(&self, block: BlockId, symbol: Symbol) -> Version {
        let Some(ssa_block) = self.blocks.get(&block) else {
            return 0;
        };
        self.cell_reads_at(block, ssa_block.statements.len())
            .iter()
            .find(|read| read.symbol == symbol)
            .map_or_else(
                || ssa_block.exit_versions.get(&symbol).copied().unwrap_or(0),
                |read| read.view,
            )
    }

    /// The [`CellRead`]s of the statement at `index` of `block`.
    #[must_use]
    pub fn cell_reads_at(&self, block: BlockId, index: usize) -> &[CellRead] {
        self.cell_reads
            .get(&block)
            .and_then(|reads| reads.get(&index))
            .map_or(&[], Vec::as_slice)
    }
}

fn block_entry(
    model: &Model,
    block: BlockId,
    entry: BlockId,
    preds: &FxHashMap<BlockId, rustc_hash::FxHashSet<BlockId>>,
    out: &FxHashMap<BlockId, State>,
    executable: Option<&HashSet<(BlockId, BlockId)>>,
) -> State {
    let mut taken = preds
        .get(&block)
        .into_iter()
        .flatten()
        .filter(|pred| executable.is_none_or(|edges| edges.contains(&(**pred, block))))
        .filter_map(|pred| out.get(pred));
    if block != entry {
        let Some(mut state) = taken.next().cloned() else {
            return State::empty(model);
        };
        for pred_out in taken {
            state.join(pred_out);
        }
        return state;
    }
    let mut state = State::empty(model);
    for (names, &home) in state.names.iter_mut().zip(&model.home) {
        Rc::make_mut(names).insert(home);
    }
    for cell in &mut state.cells {
        Rc::make_mut(cell).add(ENTRY);
    }
    for (spelling, (same, home)) in state.same.iter_mut().zip(&model.home).enumerate() {
        Rc::make_mut(same).extend(
            (0..model.home.len()).filter(|&other| other != spelling && model.home[other] == *home),
        );
    }
    for pred_out in taken {
        state.join(pred_out);
    }
    state
}

fn transfer_block(
    ssa: &SsaFunction,
    model: &Model,
    block: BlockId,
    state: &mut State,
    mut found: Option<&mut Vec<(usize, CellRead)>>,
) {
    let Some(ssa_block) = ssa.blocks.get(&block) else {
        return;
    };
    for (index, statement) in ssa_block.statements.iter().enumerate() {
        let links = model
            .links_at
            .get(&(block, index))
            .map_or(&[][..], Vec::as_slice);
        let points = model.read_points.get(&(block, index));
        let mut reads: BTreeMap<Symbol, Sources> = BTreeMap::new();
        let mut read = |state: &State, after: Option<usize>, before: Option<usize>| {
            for &symbol in statement.uses.keys() {
                let here = points
                    .and_then(|points| points.get(&symbol))
                    .is_none_or(|points| {
                        points.iter().any(|&point| {
                            after.is_none_or(|command| point > command)
                                && before.is_none_or(|command| point <= command)
                        })
                    });
                if here && let Some(sources) = sources_of(model, state, symbol) {
                    let read = reads.entry(symbol).or_insert_with(|| model.no_sources());
                    for (read, source) in read.iter_mut().zip(sources) {
                        *read |= source;
                    }
                }
            }
        };
        let next_link = |from: usize| {
            links[from..]
                .iter()
                .find(|link| link.embedded)
                .map(|link| link.command)
        };
        if found.is_some() {
            read(state, None, next_link(0));
        }
        let early = model
            .embedded_writes
            .get(&(block, index))
            .map_or(&[][..], Vec::as_slice);
        let mut pending = early.iter().peekable();
        let mut written_early: HashSet<Symbol> = HashSet::new();
        let mut write_early = |state: &mut State, upto: usize| {
            while let Some(early) = pending.next_if(|early| early.after <= upto) {
                if let Some(&version) = statement.defs.get(&early.symbol) {
                    let strong = !early.may_not_run && !statement.may_defs.contains(&early.symbol);
                    write(
                        model,
                        state,
                        (early.symbol, version),
                        &HashMap::new(),
                        strong,
                    );
                    if !early.last {
                        written_early.insert(early.symbol);
                    }
                }
            }
        };
        for (position, link) in links.iter().enumerate() {
            write_early(state, position);
            apply_link(model, state, link);
            if link.embedded && found.is_some() {
                read(state, Some(link.command), next_link(position + 1));
            }
        }
        write_early(state, links.len());
        if let Some(found) = found.as_deref_mut() {
            found.extend(reads.into_iter().filter_map(|(symbol, sources)| {
                let version = *statement.uses.get(&symbol)?;
                Some((index, read_of(model, symbol, version, &sources)?))
            }));
        }
        if !model.binding_only.contains(&(block, index)) {
            for (&symbol, &version) in &statement.defs {
                if model.bound.contains(&(block, index, symbol)) || written_early.contains(&symbol)
                {
                    continue;
                }
                let strong = !statement.may_defs.contains(&symbol);
                write(model, state, (symbol, version), &statement.defs, strong);
            }
        }
        if let Some(versions) = ssa
            .value_clobbers
            .get(&block)
            .and_then(|markers| markers.get(&index))
        {
            for (&symbol, &(_, fresh)) in versions {
                write(model, state, (symbol, fresh), &statement.defs, false);
            }
        }
    }
}

/// A write of `version` through `symbol` reaches every cell the spelling may
/// name; it replaces the cell's writes when the spelling names that cell alone,
/// and otherwise hides them from the spelling's own later reads.
/// Write `version` through `symbol`. The other spellings the same statement
/// writes (`others`) are not replaced: a call that writes `::x` states `x` too
/// where both name one variable.
fn write(
    model: &Model,
    state: &mut State,
    (symbol, version): (Symbol, Version),
    others: &HashMap<Symbol, Version>,
    strong: bool,
) {
    let Some(&spelling) = model.index.get(&symbol) else {
        return;
    };
    if strong && state.any.contains(&spelling) {
        for cell in &mut state.cells {
            if cell.hidden.get(&spelling) != Some(&cell.sources) {
                Rc::make_mut(cell).hide(spelling, &model.no_sources());
            }
        }
    }
    let mut beside = model.no_sources();
    if strong {
        for (&other, &version) in others.iter().filter(|&(&other, _)| other != symbol) {
            if let Some(&source) = model.source_index.get(&(other, version)) {
                insert(&mut beside, source);
            }
        }
    }
    let cells = Rc::clone(&state.names[spelling]);
    let replace = strong && !model.weak && cells.len() == 1;
    for &cell in cells.iter() {
        let written = Rc::make_mut(&mut state.cells[cell]);
        if replace {
            written.keep(&beside);
        } else if strong {
            for &hidden in std::iter::once(&spelling).chain(state.same[spelling].iter()) {
                written.hide(hidden, &beside);
            }
        }
        if let Some(&source) = model.source_index.get(&(symbol, version)) {
            written.add(source);
        }
    }
}

/// Point `link`'s local at its target's cells. A definite link to a spelling
/// also hides from the local whatever that spelling's own writes hide, and
/// joins the local to the spellings that surely name its variable. In the
/// root frame `x` and `::x` are one variable, so a link of either moves both. A
/// name linked to the local before follows it to the new target.
fn apply_link(model: &Model, state: &mut State, link: &Link) {
    let definite = match link.target {
        Target::Spelling(spelling) if !link.may_not_run => Some(spelling),
        _ => None,
    };
    let home = model.home[link.local];
    if definite.is_some_and(|spelling| model.home[spelling] == home) {
        return;
    }
    copy_hidden(&mut state.cells, definite, link.local);
    for partner in std::mem::take(&mut state.same[link.local]).iter() {
        Rc::make_mut(&mut state.same[*partner]).remove(&link.local);
    }
    if let Some(spelling) = definite {
        let mut group = BTreeSet::clone(&state.same[spelling]);
        group.insert(spelling);
        for &member in &group {
            Rc::make_mut(&mut state.same[member]).insert(link.local);
        }
        state.same[link.local] = Rc::new(group);
    }
    let cells = match link.target {
        Target::Spelling(spelling) => state.names[spelling].clone(),
        Target::Cell(cell) | Target::Any(cell) => Rc::new(BTreeSet::from([cell])),
    };
    let any = match link.target {
        Target::Spelling(spelling) => state.any.contains(&spelling),
        Target::Cell(_) => false,
        Target::Any(_) => true,
    } || (link.may_not_run && state.any.contains(&link.local));
    for (spelling, names) in state.names.iter_mut().enumerate() {
        if model.home[spelling] != home && names.contains(&home) {
            Rc::make_mut(names).extend(cells.iter());
        }
    }
    if link.may_not_run {
        Rc::make_mut(&mut state.names[link.local]).extend(cells.iter());
    } else {
        state.names[link.local] = cells;
    }
    set_any(state, link.local, any);
    for twin in (0..model.home.len()).filter(|&twin| twin != link.local && model.home[twin] == home)
    {
        let names = state.names[link.local].clone();
        state.names[twin] = names;
        set_any(state, twin, any);
        copy_hidden(&mut state.cells, Some(link.local), twin);
        for partner in std::mem::take(&mut state.same[twin]).iter() {
            Rc::make_mut(&mut state.same[*partner]).remove(&twin);
        }
        let mut group = BTreeSet::clone(&state.same[link.local]);
        group.insert(link.local);
        for &member in &group {
            Rc::make_mut(&mut state.same[member]).insert(twin);
        }
        state.same[twin] = Rc::new(group);
    }
}

/// What the terminator of `block` reads: the names that a returned word or the
/// condition of a branch spells.
fn terminator_reads(
    func: &CfgFunction,
    ssa: &SsaFunction,
    model: &Model,
    block: BlockId,
    state: &State,
) -> Vec<(usize, CellRead)> {
    use crate::cfg::Terminator;
    let text = match func.blocks.get(&block).map(|block| &block.terminator) {
        Some(Some(Terminator::Return {
            value: Some(value), ..
        })) => Cow::Borrowed(value.as_str()),
        Some(Some(Terminator::Branch { condition, .. })) => {
            Cow::Owned(crate::expr_ast::render_expr(condition))
        }
        _ => return Vec::new(),
    };
    let Some(ssa_block) = ssa.blocks.get(&block) else {
        return Vec::new();
    };
    model
        .index
        .keys()
        .filter(|symbol| spells(&text, ssa.var_name(**symbol)))
        .filter_map(|&symbol| {
            let version = ssa_block.exit_versions.get(&symbol).copied().unwrap_or(0);
            let sources = sources_of(model, state, symbol)?;
            Some((
                ssa_block.statements.len(),
                read_of(model, symbol, version, &sources)?,
            ))
        })
        .collect()
}

/// Add the spellings that may name one cell where `block` branches.
fn add_ties(
    func: &CfgFunction,
    model: &Model,
    block: BlockId,
    state: &State,
    ties: &mut HashSet<(Symbol, Symbol)>,
) {
    use crate::cfg::Terminator;
    let terminator = func.blocks.get(&block).map(|block| &block.terminator);
    if !matches!(terminator, Some(Some(Terminator::Branch { .. }))) {
        return;
    }
    for &symbol in model.index.keys() {
        let sources = sources_of(model, state, symbol).unwrap_or_default();
        let mut last = symbol;
        for source in members(&sources) {
            // They come in the order of their symbols.
            if let Source::Write(written, _) = model.sources[source]
                && written != last
            {
                ties.insert((symbol, written));
                last = written;
            }
        }
    }
}

fn set_any(state: &mut State, spelling: usize, any: bool) {
    if any {
        state.any.insert(spelling);
    } else {
        state.any.remove(&spelling);
    }
}

/// The writes a read of `symbol` may see in `state`, or `None` for a name no
/// link ties.
fn sources_of(model: &Model, state: &State, symbol: Symbol) -> Option<Sources> {
    let spelling = *model.index.get(&symbol)?;
    let any = state
        .any
        .contains(&spelling)
        .then(|| &model.any_cells[usize::from(model.arrays.contains(&spelling))]);
    let mut seen = model.no_sources();
    for &cell in state.names[spelling]
        .iter()
        .chain(any.into_iter().flatten())
    {
        let cell = &state.cells[cell];
        let hidden = cell.hidden.get(&spelling);
        for (at, (seen, held)) in seen.iter_mut().zip(&cell.sources).enumerate() {
            *seen |= held & !hidden.map_or(0, |hidden| hidden[at]);
        }
    }
    Some(seen)
}

/// The [`CellRead`] of a read that sees `sources`, or `None` when no write
/// through another spelling is among them.
fn read_of(model: &Model, symbol: Symbol, version: Version, sources: &[u64]) -> Option<CellRead> {
    let writes: Vec<(Symbol, Version)> = members(sources)
        .filter_map(|source| match model.sources[source] {
            Source::Write(symbol, version) => Some((symbol, version)),
            Source::Entry => None,
        })
        .collect();
    if writes.iter().all(|&(written, _)| written == symbol) {
        return None;
    }
    Some(CellRead {
        symbol,
        version,
        view: 0,
        sources: writes,
        own: !model.proven || model.weak || holds(sources, ENTRY),
    })
}

/// The spellings `ssa` ties to other cells, with the links each statement
/// makes, or `None` when no link or root-frame pair ties any.
fn model(
    (func, ssa): (&CfgFunction, &SsaFunction),
    registry: &CommandRegistry,
    executable: Option<&HashSet<(BlockId, BlockId)>>,
    trust: Option<&ModuleCommandMutations>,
) -> Option<Model> {
    let reached: Option<HashSet<BlockId>> = executable.map(|edges| {
        edges
            .iter()
            .map(|&(_, to)| to)
            .chain(std::iter::once(func.entry))
            .collect()
    });
    let spelled = |name: &str| ssa.var_symbol(name);
    let mut links = link_sites(func, ssa, registry, (reached.as_ref(), trust), &[]);
    // An element only a link spells (`upvar 0 a(k) b`) ties the same key of
    // the array's other names.
    let linked: Vec<String> = links
        .sites
        .iter()
        .filter(|site| !is_scalar(&site.key) && spelled(&site.key).is_none())
        .map(|site| site.key.clone())
        .collect();
    if !linked.is_empty() {
        links = link_sites(func, ssa, registry, (reached.as_ref(), trust), &linked);
    }
    let Links {
        mut sites,
        writes,
        unresolved: weak,
        proven,
        inert,
        ..
    } = links;
    let (pairs, absolute) = entry_pairs(func, ssa);
    respell_targets(&mut sites, &absolute, func, &spelled);
    let computed = sites.iter().any(|site| site.key == COMPUTED_KEY);
    let frame_names: &[String] = if computed { ssa.var_names() } else { &[] };
    let (index, home) = spellings(&sites, &pairs, frame_names, &spelled)?;
    let (arrays, any_cells) = frame_cells(ssa, frame_names, &index, &home);
    let mut cell_count = home.len();
    let mut key_cells: HashMap<&str, Cell> = HashMap::new();
    let mut writing: HashSet<(BlockId, usize)> = HashSet::new();
    for site in &sites {
        if site.writes_value {
            writing.insert((site.block, site.index));
        }
    }
    let mut model = Model {
        index,
        home,
        cell_count: 0,
        sources: Vec::new(),
        source_index: FxHashMap::default(),
        links_at: HashMap::new(),
        embedded_writes: HashMap::new(),
        binding_only: inert,
        bound: HashSet::new(),
        weak,
        proven,
        any_cells,
        arrays,
        read_points: HashMap::new(),
    };
    let mut writes = writes.iter().peekable();
    for (position, site) in sites.iter().enumerate() {
        place_writes(&mut model, &mut writes, position, &spelled);
        let Some(local_symbol) = spelled(&site.local) else {
            continue;
        };
        let local = model.index[&local_symbol];
        let mut key_cell = || {
            *key_cells.entry(site.key.as_str()).or_insert_with(|| {
                cell_count += 1;
                cell_count - 1
            })
        };
        let target = match spelled(&site.key) {
            _ if site.key == COMPUTED_KEY => Target::Any(key_cell()),
            Some(symbol) => Target::Spelling(model.index[&symbol]),
            None => Target::Cell(key_cell()),
        };
        let at = (site.block, site.index);
        model.links_at.entry(at).or_default().push(Link {
            local,
            target,
            may_not_run: site.may_not_run,
            embedded: site.embedded,
            command: site.command,
        });
        if site.embedded {
            let statement = &ssa.blocks[&site.block].statements[site.index];
            model
                .read_points
                .entry(at)
                .or_insert_with(|| read_points(statement, ssa, registry).unwrap_or_default());
        } else if !writing.contains(&at) {
            model.binding_only.insert(at);
        } else if !site.writes_value {
            model.bound.insert((site.block, site.index, local_symbol));
        }
    }
    place_writes(&mut model, &mut writes, sites.len(), &spelled);
    model.cell_count = cell_count;
    model.number_sources(ssa);
    Some(model)
}

/// Key each target by a spelling of its cell that the frame uses.
fn respell_targets(
    sites: &mut [LinkSite],
    absolute: &HashMap<String, &String>,
    func: &CfgFunction,
    spelled: &impl Fn(&str) -> Option<Symbol>,
) {
    for site in sites {
        if spelled(&site.key).is_some() {
            continue;
        }
        if let Some(spelling) = absolute.get(&site.key) {
            site.key = (*spelling).clone();
        } else if func.in_root_frame()
            && let Some(twin) = root_twin(&site.key)
            && spelled(&twin).is_some()
        {
            site.key = twin;
        }
    }
}

/// Each spelling the sites or root-frame pairs name, numbered, with the cell
/// it names at entry: paired names share one. `None` when the
/// frame spells none of them.
fn spellings(
    sites: &[LinkSite],
    pairs: &[(String, String)],
    frame_names: &[String],
    spelled: &impl Fn(&str) -> Option<Symbol>,
) -> Option<(HashMap<Symbol, usize>, Vec<Cell>)> {
    let mut index: HashMap<Symbol, usize> = HashMap::new();
    for name in sites
        .iter()
        .flat_map(|site| [site.local.as_str(), site.key.as_str()])
        .chain(
            pairs
                .iter()
                .flat_map(|(relative, global)| [relative.as_str(), global.as_str()]),
        )
        .chain(frame_names.iter().map(String::as_str))
    {
        if let Some(symbol) = spelled(name) {
            let next = index.len();
            index.entry(symbol).or_insert(next);
        }
    }
    if index.is_empty() {
        return None;
    }
    let mut home: Vec<Cell> = (0..index.len()).collect();
    for (relative, global) in pairs {
        if let (Some(relative), Some(global)) = (spelled(relative), spelled(global)) {
            home[index[&global]] = home[index[&relative]];
        }
    }
    Some((index, home))
}

/// Which spellings of `frame_names` the frame uses as arrays, and the cells a
/// computed name of the frame may reach through a scalar and through an array.
fn frame_cells(
    ssa: &SsaFunction,
    frame_names: &[String],
    index: &HashMap<Symbol, usize>,
    home: &[Cell],
) -> (BTreeSet<usize>, [Vec<Cell>; 2]) {
    let bases: HashSet<&str> = frame_names
        .iter()
        .filter_map(|name| Some(name.split_once('(')?.0))
        .collect();
    let mut arrays = BTreeSet::new();
    let mut cells = [Vec::new(), Vec::new()];
    for name in frame_names {
        let Some(&spelling) = ssa.var_symbol(name).and_then(|symbol| index.get(&symbol)) else {
            continue;
        };
        let array = bases.contains(name.as_str());
        if array {
            arrays.insert(spelling);
        }
        cells[usize::from(array)].push(home[spelling]);
    }
    (arrays, cells)
}

/// Place each embedded write made before the `position`th link site after
/// the links its statement has so far.
fn place_writes<'a>(
    model: &mut Model,
    writes: &mut std::iter::Peekable<impl Iterator<Item = &'a WriteSite>>,
    position: usize,
    spelled: &impl Fn(&str) -> Option<Symbol>,
) {
    while let Some(site) = writes.next_if(|site| site.before_site <= position) {
        let Some(symbol) = spelled(&site.name).filter(|symbol| model.index.contains_key(symbol))
        else {
            continue;
        };
        let at = (site.block, site.index);
        let after = model.links_at.get(&at).map_or(0, Vec::len);
        model
            .embedded_writes
            .entry(at)
            .or_default()
            .push(EmbeddedWrite {
                after,
                symbol,
                may_not_run: site.may_not_run,
                last: site.last,
            });
    }
}

/// The other spelling of a root-frame variable: `x` for `::x`, and back, and
/// `:x` for the key of the global `:x`.
pub(crate) fn root_twin(name: &str) -> Option<String> {
    if let Some(local) = name.strip_prefix("\0global ") {
        return Some(local.to_owned());
    }
    match name.strip_prefix("::") {
        Some(relative) => root_relative(relative).then(|| relative.to_owned()),
        None => root_relative(name).then(|| format!("::{name}")),
    }
}

/// Whether `::` + `relative` spells the root-frame variable `relative`: not
/// when it is qualified, or when a leading colon would merge into the `::`.
fn root_relative(relative: &str) -> bool {
    !relative.is_empty() && !relative.starts_with(':') && !relative.contains("::")
}

/// The names this frame spells differently for one variable from entry, each
/// with the first of its spellings, and the first spelling of each by its
/// absolute name: in a body that runs in the global
/// namespace `n::x` is `::n::x`, and in the root frame `x` is `::x`.
fn entry_pairs<'a>(
    func: &CfgFunction,
    ssa: &'a SsaFunction,
) -> (Vec<(String, String)>, HashMap<String, &'a String>) {
    let mut first: HashMap<String, &String> = HashMap::new();
    if !func.in_root_frame() && func.variable_namespace.as_deref() != Some("::") {
        return (Vec::new(), first);
    }
    let mut pairs = Vec::new();
    for name in ssa.var_names() {
        let (variable, element) = name
            .split_once('(')
            .map_or((name.as_str(), None), |(array, key)| (array, Some(key)));
        if !variable.contains("::") && (!func.in_root_frame() || variable.starts_with(':')) {
            continue;
        }
        let mut key = namespace_cell_key("::", variable);
        if key.starts_with('\0') {
            continue;
        }
        if let Some(element) = element {
            key.push('(');
            key.push_str(element);
        }
        match first.get(&key) {
            Some(spelling) => pairs.push(((*spelling).clone(), name.clone())),
            None => {
                first.insert(key, name);
            }
        }
    }
    (pairs, first)
}

/// The key of a variable of this frame whose name is computed.
const COMPUTED_KEY: &str = "\0computed";

/// A literal local a statement links.
struct LinkSite {
    local: String,
    /// The cell it links to, as `cell_key` names it, or [`COMPUTED_KEY`].
    key: String,
    block: BlockId,
    index: usize,
    /// The link also writes a value (`variable x v`).
    writes_value: bool,
    /// A command the statement substitutes makes the link, not the statement.
    embedded: bool,
    /// That command sits in an expression or a protected script, so the link
    /// may not run.
    may_not_run: bool,
    /// The substituted commands the statement runs before it.
    command: usize,
}

/// A name a command the statement substitutes writes, made before the
/// `before_site`th link site.
struct WriteSite {
    name: String,
    block: BlockId,
    index: usize,
    before_site: usize,
    may_not_run: bool,
    /// The statement's own command may write the name too.
    last: bool,
}

/// A local name tied to a variable that other functions may share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FrameLink {
    /// The statement that links it.
    pub(crate) at: (BlockId, usize),
    pub(crate) local: String,
    /// The variable's qualified name; `None` for one named at run time
    /// (`upvar #0 $token state`).
    pub(crate) key: Option<String>,
    /// The link also writes a value (`variable x v`).
    pub(crate) writes_value: bool,
}

/// The links a function makes, in statement order.
struct Links {
    sites: Vec<LinkSite>,
    /// The names the substituted commands write between them.
    writes: Vec<WriteSite>,
    /// Some link's local or target is not literal, or the registry widens the
    /// variable cells (an expanded word): such a link may retarget any name,
    /// so no write may replace a cell.
    unresolved: bool,
    /// Every link surely runs the builtin it is spelled as.
    proven: bool,
    /// Statements spelled as a link that link nothing.
    inert: HashSet<(BlockId, usize)>,
    /// The links to a global or namespace variable named at run time.
    dynamic: Vec<FrameLink>,
}

impl Links {
    fn frame_links(&self) -> Vec<FrameLink> {
        let known = self
            .sites
            .iter()
            .filter(|site| is_scalar(&site.local) && site.key.starts_with("::"));
        let known = known.map(|site| FrameLink {
            at: (site.block, site.index),
            local: site.local.clone(),
            key: Some(site.key.clone()),
            writes_value: site.writes_value,
        });
        known.chain(self.dynamic.iter().cloned()).collect()
    }

    /// Add a link whose target only the running program knows.
    fn add_dynamic(
        &mut self,
        alias: &VariableCellAliasTransition,
        registry: &CommandRegistry,
        at: (BlockId, usize),
    ) {
        if let Some(local) = alias.local.literal()
            && is_shared(&alias.target, registry)
        {
            self.dynamic.push(FrameLink {
                at,
                local: local.to_owned(),
                key: None,
                writes_value: false,
            });
        }
    }

    /// Add the links `alias` may make to a cell of a frame it computes.
    fn add_computed_level(
        &mut self,
        alias: &tcl_registry::VariableCellAliasTransition,
        step: &LinkStep,
        (block, index): (BlockId, usize),
        registry: &CommandRegistry,
    ) {
        let cells = computed_level_cells(alias, registry).into_iter();
        self.sites.extend(cells.map(|(key, may_not_run)| LinkSite {
            local: alias.local.literal().unwrap_or_default().to_owned(),
            key,
            block,
            index,
            writes_value: alias.writes_value,
            embedded: step.embedded,
            may_not_run: may_not_run || step.may_not_run,
            command: step.command,
        }));
    }

    /// Add the names the command of `step` writes. The statement's own command
    /// writes `own`, or any name.
    fn add_writes(
        &mut self,
        step: LinkStep,
        own: Option<&[String]>,
        (block, index): (BlockId, usize),
    ) {
        let before_site = self.sites.len();
        let writes = step.written.into_iter().map(|name| WriteSite {
            last: own.is_none_or(|own| own.contains(&name)),
            name,
            block,
            index,
            before_site,
            may_not_run: step.may_not_run,
        });
        self.writes.extend(writes);
    }
}

/// Whether `target` is a variable outside the frames of procedures.
fn is_shared(target: &VariableAliasTarget, registry: &CommandRegistry) -> bool {
    match target {
        VariableAliasTarget::CallerSelectedFrame { frame, .. } => frame
            .frame_level(registry)
            .is_some_and(|level| level.is_current_frame() || level.is_global_frame()),
        VariableAliasTarget::CurrentNamespace { .. } => false,
        _ => true,
    }
}

/// Whether `head` runs a procedure of the module in `func`.
fn runs_a_procedure(func: &CfgFunction, head: &str) -> bool {
    func.observed_procedure_calls
        .get(head)
        .is_some_and(Option::is_some)
}

/// The links of the statements in the `reached` blocks. A head that runs a
/// procedure of the module links nothing, nor does `global` in the frame of a
/// `namespace eval` from Tcl 9.0: 8.x reads the bare name from the global
/// namespace, 9.x does not. `linked` lists the elements that links name and
/// the function does not spell otherwise.
fn link_sites(
    func: &CfgFunction,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
    (reached, trust): (Option<&HashSet<BlockId>>, Option<&ModuleCommandMutations>),
    linked: &[String],
) -> Links {
    let namespace = func.variable_namespace.as_deref();
    let global_links = func.frame != crate::cfg::BodyFrame::Namespace
        || registry
            .runtime_version()
            .is_none_or(|version| version < tcl_dialect::TclVersion::V9_0);
    let elements = Elements::of(ssa, linked);
    let mut found = Links {
        sites: Vec::new(),
        writes: Vec::new(),
        unresolved: false,
        proven: trust.is_some(),
        inert: HashSet::new(),
        dynamic: Vec::new(),
    };
    for (&block, ssa_block) in &ssa.blocks {
        if reached.is_some_and(|reached| !reached.contains(&block)) {
            continue;
        }
        for (index, statement) in ssa_block.statements.iter().enumerate() {
            // The statement that makes a link stated ahead of it is read for it,
            // in its place among the statement's writes.
            if statement.statement.synthetic_marker() == Some(crate::ir::SyntheticMarker::FrameLink)
            {
                continue;
            }
            let steps = link_transitions(&statement.statement, registry, true);
            let own = if steps.iter().any(|step| step.embedded) {
                own_writes(&statement.statement, registry)
            } else {
                None
            };
            for step in steps {
                let widens = step
                    .transitions
                    .widens(StateTransitionDomain::VariableCells);
                let mut aliases = step.transitions.variable_aliases().peekable();
                if step
                    .behind
                    .as_ref()
                    .is_some_and(|exit| trust.is_some_and(|trust| is_builtin(func, trust, exit)))
                {
                    continue;
                }
                if aliases.peek().is_some() || widens {
                    if step
                        .head
                        .as_deref()
                        .is_some_and(|head| runs_a_procedure(func, head))
                    {
                        if !step.embedded {
                            found.inert.insert((block, index));
                        }
                        continue;
                    }
                    found.proven &= step.head.as_ref().is_some_and(|head| {
                        trust.is_some_and(|trust| is_builtin(func, trust, head))
                    });
                }
                found.unresolved |= widens;
                for alias in aliases {
                    if !global_links && matches!(alias.target, VariableAliasTarget::Global { .. }) {
                        if !step.embedded {
                            found.inert.insert((block, index));
                        }
                        continue;
                    }
                    let computed = names_this_frame(&alias.target, registry);
                    let key = if computed {
                        Some(COMPUTED_KEY.to_owned())
                    } else {
                        cell_key(&alias.target, registry, namespace)
                    };
                    let (Some(local), Some(key)) = (alias.local.literal(), key) else {
                        found.unresolved = true;
                        found.add_dynamic(alias, registry, (block, index));
                        found.add_computed_level(alias, &step, (block, index), registry);
                        continue;
                    };
                    if !is_scalar(local) {
                        continue;
                    }
                    let site = LinkSite {
                        local: local.to_owned(),
                        key,
                        block,
                        index,
                        writes_value: alias.writes_value,
                        embedded: step.embedded,
                        may_not_run: step.may_not_run,
                        command: step.command,
                    };
                    let tied = elements.tied(&site);
                    found.sites.push(site);
                    found.sites.extend(tied);
                }
                found.add_writes(step, own.as_deref(), (block, index));
            }
        }
    }
    found
}

/// Whether `head` surely runs the builtin of that name in `func`.
fn is_builtin(func: &CfgFunction, trust: &ModuleCommandMutations, head: &str) -> bool {
    !func.observed_procedure_calls.contains_key(head)
        && trust
            .builtin_verdict(head, crate::sccp::FoldTrust::ObservedBindings)
            .trusted()
}

/// Whether `target` is a variable of the linking frame with a computed name.
fn names_this_frame(target: &VariableAliasTarget, registry: &CommandRegistry) -> bool {
    matches!(target, VariableAliasTarget::CallerSelectedFrame { frame, variable }
        if variable.literal().is_none()
            && frame
                .frame_level(registry)
                .is_some_and(tcl_registry::FrameLevel::is_current_frame))
}

/// The array elements with literal keys a function spells, by array.
struct Elements<'a> {
    keys: HashMap<&'a str, Vec<&'a str>>,
    /// How many arrays the function spells each key of.
    arrays: HashMap<&'a str, usize>,
}

impl<'a> Elements<'a> {
    fn of(ssa: &'a SsaFunction, linked: &'a [String]) -> Self {
        let mut keys: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut arrays: HashMap<&str, usize> = HashMap::new();
        for name in ssa.var_names() {
            if let Some((array, key)) = name.split_once('(') {
                keys.entry(array).or_default().push(key);
                *arrays.entry(key).or_default() += 1;
            }
        }
        for (_, key) in linked.iter().filter_map(|name| name.split_once('(')) {
            *arrays.entry(key).or_default() += 1;
        }
        Self { keys, arrays }
    }

    /// The links `site` makes between elements of the arrays it ties, for the
    /// keys another array of the function is spelled with.
    fn tied(&self, site: &LinkSite) -> Vec<LinkSite> {
        if site.key == COMPUTED_KEY || !is_scalar(&site.key) {
            return Vec::new();
        }
        self.keys
            .get(site.local.as_str())
            .into_iter()
            .flatten()
            .filter(|key| self.arrays[*key] > 1)
            .map(|key| LinkSite {
                local: format!("{}({key}", site.local),
                key: format!("{}({key}", site.key),
                ..*site
            })
            .collect()
    }
}

/// Whether `text` holds `name` as a whole name.
fn spells(text: &str, name: &str) -> bool {
    let inside = |byte: Option<&u8>| byte.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
    text.match_indices(name).any(|(at, _)| {
        !(inside(
            at.checked_sub(1)
                .and_then(|before| text.as_bytes().get(before)),
        ) || inside(text.as_bytes().get(at + name.len())))
    })
}

/// Whether the command `words` declares a variable link.
fn is_link(words: &[crate::ir_helpers::CommandWord], registry: &CommandRegistry) -> bool {
    let Some((head, args)) = words.split_first() else {
        return false;
    };
    let args: Vec<String> = args.iter().map(|word| word.text.clone()).collect();
    crate::alias::command_table_transitions(registry, &head.text, &args)
        .variable_aliases()
        .next()
        .is_some()
}

/// How many substituted commands `statement` runs before each point at which
/// it reads a name, or `None` where a read cannot be placed.
fn read_points(
    statement: &SsaStatement,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
) -> Option<HashMap<Symbol, BTreeSet<usize>>> {
    use crate::ir::Statement;
    let words: Vec<(&str, bool)> = match &statement.statement {
        Statement::AssignValue { value, .. } => vec![(value, false)],
        Statement::Call { args, tokens, .. } | Statement::Barrier { args, tokens, .. } => {
            let tokens = tokens.as_ref()?;
            args.iter()
                .enumerate()
                .map(|(at, arg)| (arg.as_str(), tokens.arg_is_braced_literal(at)))
                .collect()
        }
        _ => return None,
    };
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let names: Vec<(Symbol, &str)> = statement
        .uses
        .keys()
        .map(|&symbol| {
            let name = ssa.var_name(symbol);
            (symbol, name.split_once('(').map_or(name, |(base, _)| base))
        })
        .collect();
    let mut points: HashMap<Symbol, BTreeSet<usize>> = HashMap::new();
    let mut read = |text: &str, from: usize, to: usize| {
        for &(symbol, name) in &names {
            if spells(text, name) {
                points.entry(symbol).or_default().extend(from..=to);
            }
        }
    };
    let mut ran = 0;
    let mut late = Vec::new();
    for (word, braced) in words {
        if braced {
            late.push(word);
            continue;
        }
        let map = tcl_lexer::SourceMap::new(word);
        for token in crate::word_subst::substituted_text_lexer(word, config)
            .tokenise_all()
            .ok()?
        {
            let text = map.token_text(token);
            match token.kind {
                tcl_lexer::TokenType::Var if text.contains('[') => return None,
                tcl_lexer::TokenType::Var => read(text, ran, ran),
                tcl_lexer::TokenType::Cmd => {
                    let script = format!("[{text}]");
                    let commands = crate::ir_helpers::text_command_substitutions(&script, registry);
                    let mut count = 0;
                    for (at, words) in commands.all_commands().enumerate() {
                        // A link names its local and its target; it reads neither.
                        let links = is_link(words, registry);
                        for word in words {
                            if !links || word.text.contains(['$', '[']) {
                                read(&word.text, ran, ran + at);
                            }
                        }
                        count = at + 1;
                    }
                    ran += count;
                }
                _ => late.push(word),
            }
        }
    }
    // The command itself reads a name its own words spell, once every
    // substitution has run.
    for word in late {
        read(word, ran, ran);
    }
    let all = crate::ir_helpers::evaluated_command_substitutions(&statement.statement, registry);
    (all.all_commands().count() == ran).then_some(points)
}

/// The cells `upvar $level x y` may link `y` to: one of another frame, or
/// this frame's own `x` where `$level` selects it, which is then a link that
/// may not run.
fn computed_level_cells(
    alias: &tcl_registry::VariableCellAliasTransition,
    registry: &CommandRegistry,
) -> Vec<(String, bool)> {
    match &alias.target {
        VariableAliasTarget::CallerSelectedFrame { frame, variable }
            if alias.local.literal().is_some()
                && frame.frame_level(registry) == Some(tcl_registry::FrameLevel::Dynamic) =>
        {
            variable
                .literal()
                .filter(|variable| !variable.contains("::"))
                .map_or_else(Vec::new, |variable| {
                    vec![
                        (format!("\0frame {variable}"), false),
                        (variable.to_owned(), true),
                    ]
                })
        }
        _ => Vec::new(),
    }
}

/// The names `statement`'s own command writes, apart from the commands it
/// substitutes; `None` when they cannot be named.
pub(crate) fn own_writes(
    statement: &crate::ir::Statement,
    registry: &CommandRegistry,
) -> Option<Vec<String>> {
    use crate::ir::{Statement, WordExpr};
    let (Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. }) = statement else {
        return Some(crate::ssa::defs_of_with_registry(statement, Some(registry)));
    };
    let words: Vec<CommandWord> = tokens
        .as_ref()?
        .word_exprs
        .iter()
        .map(|word| {
            let (text, braced_literal) = match word {
                WordExpr::Literal { text, .. } => (Some(text), false),
                WordExpr::BracedLiteral { text, .. } => (Some(text), true),
                _ => (None, false),
            };
            CommandWord {
                text: text.cloned().unwrap_or_default(),
                raw: text.cloned().unwrap_or_default(),
                substituted: text.is_none(),
                expanded: matches!(word, WordExpr::Expand { .. }),
                braced_literal,
            }
        })
        .collect();
    let effects = crate::ir_helpers::variable_write_effects_from_commands([&words], registry);
    (!effects.opaque).then_some(effects.names)
}

/// The names of this frame that `statement` ties to a cell another spelling
/// may write: each linked local, and its target where this frame spells it.
/// `None` when a link it may make names no literal local or target.
pub(crate) fn linked_names(
    statement: &crate::ir::Statement,
    registry: &CommandRegistry,
) -> Option<Vec<String>> {
    let mut names = Vec::new();
    for LinkStep { transitions, .. } in link_transitions(statement, registry, false) {
        if transitions.widens(StateTransitionDomain::VariableCells) {
            return None;
        }
        for alias in transitions.variable_aliases() {
            names.push(alias.local.literal()?.to_owned());
            names.push(cell_key(&alias.target, registry, None)?);
        }
    }
    Some(names)
}

/// One command of a statement with the variable links it declares.
pub(crate) struct LinkStep {
    head: Option<String>,
    pub(crate) transitions: tcl_registry::StateTransitions,
    /// The statement substitutes it, after `command` other commands.
    pub(crate) embedded: bool,
    command: usize,
    /// It sits in an expression or a protected script.
    may_not_run: bool,
    /// The head of a command that never completes normally, which the
    /// protected script runs before it.
    behind: Option<String>,
    /// The names it writes, where the caller asks for them.
    written: Vec<String>,
}

/// The declared state transitions of each command `statement` substitutes
/// (`set ignored [upvar 0 y a]` links `a` too), then of `statement` itself:
/// Tcl runs the substitutions before the command.
pub(crate) fn link_transitions(
    statement: &crate::ir::Statement,
    registry: &CommandRegistry,
    with_writes: bool,
) -> Vec<LinkStep> {
    let mut out = Vec::new();
    let embedded = crate::ir_helpers::evaluated_command_substitutions(statement, registry);
    for (command, (words, in_frame)) in embedded.all_commands_flagging_in_frame().enumerate() {
        let Some(head) = words.first() else {
            continue;
        };
        let args: Vec<_> = words[1..]
            .iter()
            .map(CommandWord::invocation_word)
            .collect();
        let written = if with_writes {
            crate::ir_helpers::variable_write_effects_from_commands([words], registry).names
        } else {
            Vec::new()
        };
        out.push(LinkStep {
            head: Some(head.text.clone()),
            transitions: crate::alias::invocation_transitions(registry, &head.text, &args),
            embedded: true,
            command,
            may_not_run: in_frame,
            behind: embedded.behind_exit.get(&command).cloned(),
            written,
        });
    }
    if let Some(facts) = crate::var_escape::helpers::invocation_facts(statement, registry)
        && let Some(transitions) = facts.state_transitions.declared()
    {
        out.push(LinkStep {
            head: match statement {
                crate::ir::Statement::Call { command, .. }
                | crate::ir::Statement::Barrier { command, .. } => Some(command.clone()),
                _ => None,
            },
            transitions: transitions.clone(),
            embedded: false,
            command: out.len(),
            may_not_run: false,
            behind: None,
            written: Vec::new(),
        });
    }
    out
}

/// The key of the cell `target` names: the local itself for the current
/// frame, and the qualified name for a global or namespace variable. A cell of
/// another frame, or one that cannot be resolved, gets a key no variable
/// spells. `namespace` is the body's execution namespace, which `variable x`
/// and a relative `namespace upvar` resolve against.
fn cell_key(
    target: &VariableAliasTarget,
    registry: &CommandRegistry,
    namespace: Option<&str>,
) -> Option<String> {
    match target {
        VariableAliasTarget::Global { variable } => Some(global_key(variable.literal()?)),
        VariableAliasTarget::CallerSelectedFrame { frame, variable } => {
            let variable = variable.literal()?;
            if variable.starts_with("::") {
                // An absolute name resolves the same from any frame.
                return Some(namespace_cell_key("::", variable));
            }
            let level = frame.frame_level(registry)?;
            if level.is_current_frame() {
                // A qualified name is a namespace variable, never a local.
                Some(if variable.contains("::") {
                    current_namespace_key(namespace, variable)
                } else {
                    variable.to_owned()
                })
            } else if level.is_global_frame() {
                Some(global_key(variable))
            } else if matches!(level, tcl_registry::FrameLevel::Dynamic) {
                None
            } else {
                Some(format!("\0frame {level:?} {variable}"))
            }
        }
        VariableAliasTarget::CurrentNamespace { variable } => {
            Some(current_namespace_key(namespace, variable.literal()?))
        }
        VariableAliasTarget::Namespace {
            namespace: target,
            variable,
        } => Some(namespace_cell_key(
            &target_namespace(namespace, target.literal()?),
            variable.literal()?,
        )),
    }
}

/// The namespace `namespace upvar` names: a relative one resolves under the
/// body's namespace only (Tcl has no global fallback here), and stays
/// relative, so opaque, while that namespace is unknown.
fn target_namespace(namespace: Option<&str>, target: &str) -> String {
    match namespace {
        Some(namespace) if !target.starts_with("::") && namespace.starts_with("::") => {
            format!("{}::{target}", namespace.trim_end_matches(':'))
        }
        _ => target.to_owned(),
    }
}

/// The key of `variable` resolved in the body's namespace. An absolute name
/// keys itself even when that namespace is chosen at runtime (a `TclOO`
/// method); a relative one then gets a cell no spelling of the frame names.
fn current_namespace_key(namespace: Option<&str>, variable: &str) -> String {
    match namespace {
        Some(namespace) => namespace_cell_key(namespace, variable),
        None if variable.starts_with("::") => namespace_cell_key("::", variable),
        None => format!("\0namespace {variable}"),
    }
}

/// The key of `variable` resolved in `namespace`, as `variable` and
/// `namespace upvar` resolve it: an absolute name stands alone, a relative
/// one resolves under an absolute `namespace` only (no global fallback).
/// Anything else, or a name whose parts hold a colon run, gets a cell no
/// spelling of the frame names.
pub(crate) fn namespace_cell_key(namespace: &str, variable: &str) -> String {
    use tcl_cmd_core::namespace::{Qualifier, qualifier, tail};
    let opaque = || format!("\0namespace {namespace} {variable}");
    let simple = std::str::from_utf8(tail(variable.as_bytes())).unwrap_or_default();
    let within = |outer: &str, inner: &str| match (outer, inner) {
        ("::", inner) => format!("::{inner}"),
        (outer, "") => outer.to_owned(),
        (outer, inner) => format!("{outer}::{inner}"),
    };
    let prefix = match qualifier(variable.as_bytes()) {
        Qualifier::Absolute(prefix) => std::str::from_utf8(prefix).unwrap_or_default().to_owned(),
        Qualifier::Relative(prefix) if namespace.starts_with("::") => {
            within(namespace, std::str::from_utf8(prefix).unwrap_or_default())
        }
        Qualifier::Unqualified if namespace.starts_with("::") => namespace.to_owned(),
        _ => return opaque(),
    };
    let key = within(&prefix, simple);
    if simple.is_empty() || key.contains(":::") || key[2..].split("::").any(str::is_empty) {
        return opaque();
    }
    key
}

/// The key of the global `variable` names. A name that starts with a lone
/// colon (`global :x`) is a global of its own, which no `::` spelling names
/// (`:::x` is `::x`); in the root frame it is the local `:x`.
pub(crate) fn global_key(variable: &str) -> String {
    if variable.starts_with(':')
        && matches!(
            tcl_cmd_core::namespace::qualifier(variable.as_bytes()),
            tcl_cmd_core::namespace::Qualifier::Unqualified
        )
    {
        format!("\0global {variable}")
    } else {
        namespace_cell_key("::", variable)
    }
}

fn is_scalar(name: &str) -> bool {
    !name.contains('(')
}

pub(crate) fn rpo(func: &CfgFunction) -> Vec<BlockId> {
    let mut order = Vec::new();
    let mut seen = HashSet::new();
    let mut stack = vec![(func.entry, false)];
    while let Some((block, done)) = stack.pop() {
        if done {
            order.push(block);
            continue;
        }
        if !func.blocks.contains_key(&block) || !seen.insert(block) {
            continue;
        }
        stack.push((block, true));
        for successor in func.block_successors(block) {
            stack.push((successor, false));
        }
    }
    order.reverse();
    order
}

fn max_version(ssa: &SsaFunction) -> Version {
    let mut max = 0;
    for block in ssa.blocks.values() {
        for phi in &block.phis {
            max = max.max(phi.version);
        }
        for statement in &block.statements {
            max = max
                .max(statement.defs.values().copied().max().unwrap_or(0))
                .max(statement.uses.values().copied().max().unwrap_or(0));
        }
        max = max
            .max(block.entry_versions.values().copied().max().unwrap_or(0))
            .max(block.exit_versions.values().copied().max().unwrap_or(0));
    }
    for markers in ssa.value_clobbers.values() {
        for versions in markers.values() {
            for &(prior, fresh) in versions.values() {
                max = max.max(prior).max(fresh);
            }
        }
    }
    max
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{Written, current_namespace_key, insert, members};

    /// [`Written`] as the sets it stands for: each source with the spellings it
    /// is hidden from.
    type Plain = BTreeMap<usize, BTreeSet<usize>>;

    const WORDS: usize = 3;

    fn plain(written: &Written) -> Plain {
        members(&written.sources)
            .map(|source| {
                let hidden = written.hidden.iter();
                let hidden = hidden.filter(|(_, set)| super::holds(set, source));
                (source, hidden.map(|(&spelling, _)| spelling).collect())
            })
            .collect()
    }

    #[test]
    fn the_writes_of_a_cell_follow_the_sets_they_stand_for() {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut pick = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % bound as u64).unwrap()
        };
        let none = Written {
            sources: vec![0; WORDS],
            hidden: BTreeMap::new(),
        };
        let mut cells = vec![(none, Plain::new()); 4];
        for _ in 0..20_000 {
            let at = pick(cells.len());
            let other = cells[pick(cells.len())].clone();
            let source = pick(WORDS * 64);
            let spelling = pick(5);
            let chosen: BTreeSet<usize> = other.1.keys().copied().filter(|_| pick(3) > 0).collect();
            let mut set = vec![0; WORDS];
            for &source in &chosen {
                insert(&mut set, source);
            }
            let (written, sets) = &mut cells[at];
            match pick(8) {
                0..4 => {
                    written.add(source);
                    sets.insert(source, BTreeSet::new());
                }
                4 | 5 => {
                    written.hide(spelling, &set);
                    for (_, hidden) in sets.iter_mut().filter(|(at, _)| !chosen.contains(at)) {
                        hidden.insert(spelling);
                    }
                }
                6 => {
                    written.keep(&set);
                    sets.retain(|source, _| chosen.contains(source));
                }
                _ => {
                    written.join(&other.0);
                    for (source, theirs) in other.1 {
                        sets.entry(source)
                            .and_modify(|ours| ours.retain(|spelling| theirs.contains(spelling)))
                            .or_insert(theirs);
                    }
                }
            }
            assert_eq!(plain(written), *sets);
            let shown = |(_, set): (_, &Vec<u64>)| set.iter().any(|&word| word != 0);
            assert!(written.hidden.iter().all(shown), "an empty set is dropped");
        }
    }

    #[test]
    fn an_absolute_variable_keys_its_cell_in_an_unknown_namespace() {
        assert_eq!(current_namespace_key(None, "::x"), "::x");
        assert_eq!(current_namespace_key(None, "::n::x"), "::n::x");
        assert_eq!(current_namespace_key(Some("::m"), "::n::x"), "::n::x");
        assert_eq!(current_namespace_key(Some("::m"), "x"), "::m::x");
        assert!(current_namespace_key(None, "x").starts_with('\0'));
        assert!(current_namespace_key(None, "n::x").starts_with('\0'));
    }
}
