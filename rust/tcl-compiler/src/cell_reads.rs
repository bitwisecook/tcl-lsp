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
//! no link of the function is unresolved. A kill only drops writes through
//! other spellings: the read's own SSA version always joins the view, so the
//! answer never drops a value SSA's own chain carries.
//!
//! A link that only binds a name writes no value, but one that also
//! initialises the cell (`variable x v`, `VariableCellAliasTransition::writes_value`)
//! is a write. A function unit recomputes the reads over SCCP's executable
//! edges before taint runs ([`restrict_to_edges`]).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rustc_hash::FxHashMap;
use tcl_registry::{CommandRegistry, StateTransitionDomain, VariableAliasTarget};

use crate::cfg::{BlockId, Function as CfgFunction};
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
    /// The writes, through any spelling, that may supply the value. The
    /// read's own [`Self::version`] supplies it too: a consumer joins both.
    pub sources: Vec<(Symbol, Version)>,
}

/// [`CellRead`]s by block and statement index.
pub type CellReads = HashMap<BlockId, HashMap<usize, Vec<CellRead>>>;

type Cell = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Entry,
    Write(Symbol, Version),
}

/// At one point, the cells each spelling may name and the writes each cell
/// may hold, each with the spellings it is hidden from: a write through a
/// spelling supplies its later reads, whichever cell it names, until the
/// spelling is linked again. `same` holds, for each spelling, the others that
/// surely name the same variable, so such a write supplies their reads too.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    names: Vec<BTreeSet<Cell>>,
    cells: Vec<BTreeMap<Source, BTreeSet<usize>>>,
    same: Vec<BTreeSet<usize>>,
}

/// What a link points its local at: the cells a spelling of this frame names
/// when the link runs, or a cell no spelling of this frame names.
#[derive(Clone, Copy)]
enum Target {
    Spelling(usize),
    Cell(Cell),
}

/// A link of `local` to `target`. One that `may_not_run` (it sits in an
/// expression or a protected script) adds the target's cells to the local's.
/// An `embedded` one runs in a substitution, possibly before a word of the
/// same statement reads the local.
#[derive(Clone, Copy)]
struct Link {
    local: usize,
    target: Target,
    may_not_run: bool,
    embedded: bool,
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
}

/// Compute the per-cell reads of `ssa`, built from `func`.
#[must_use]
pub(crate) fn compute(
    func: &CfgFunction,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
) -> (CellReads, Vec<FrameLink>) {
    let sites = link_sites(ssa, registry, None, func.variable_namespace.as_deref());
    let links = sites.frame_links();
    (compute_on(func, ssa, None, sites), links)
}

/// Recompute `ssa`'s per-cell reads over the `executable` CFG edges only
/// (SCCP's), so a write on a bypass SCCP proves dead reaches no read, as
/// taint's φ join already does.
pub(crate) fn restrict_to_edges(
    func: &CfgFunction,
    ssa: &mut SsaFunction,
    registry: &CommandRegistry,
    executable: &HashSet<(BlockId, BlockId)>,
) {
    if ssa.cell_reads.is_empty() {
        return;
    }
    let reached: HashSet<BlockId> = executable
        .iter()
        .map(|&(_, to)| to)
        .chain(std::iter::once(func.entry))
        .collect();
    let namespace = func.variable_namespace.as_deref();
    let sites = link_sites(ssa, registry, Some(&reached), namespace);
    ssa.cell_reads = compute_on(func, ssa, Some(executable), sites);
}

fn compute_on(
    func: &CfgFunction,
    ssa: &SsaFunction,
    executable: Option<&HashSet<(BlockId, BlockId)>>,
    sites: LinkSites,
) -> CellReads {
    let Some(model) = model(func, ssa, sites) else {
        return CellReads::new();
    };
    let preds = func.predecessors_fx();
    let blocks = rpo(func);
    let mut out: FxHashMap<BlockId, State> = FxHashMap::default();
    let mut changed = true;
    while changed {
        changed = false;
        for &block in &blocks {
            let mut state = block_entry(&model, block, func.entry, &preds, &out, executable);
            transfer_block(ssa, &model, block, &mut state, None);
            if out.get(&block) != Some(&state) {
                out.insert(block, state);
                changed = true;
            }
        }
    }
    let mut next_view = max_version(ssa);
    let mut reads = CellReads::new();
    for &block in &blocks {
        let mut state = block_entry(&model, block, func.entry, &preds, &out, executable);
        let mut found = Vec::new();
        transfer_block(ssa, &model, block, &mut state, Some(&mut found));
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
    reads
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
    let mut state = State {
        names: vec![BTreeSet::new(); model.home.len()],
        cells: vec![BTreeMap::new(); model.cell_count],
        same: vec![BTreeSet::new(); model.home.len()],
    };
    let mut same: Option<Vec<BTreeSet<usize>>> = None;
    if block == entry {
        for (names, &home) in state.names.iter_mut().zip(&model.home) {
            names.insert(home);
        }
        for cell in &mut state.cells {
            cell.insert(Source::Entry, BTreeSet::new());
        }
        same = Some(
            model
                .home
                .iter()
                .enumerate()
                .map(|(spelling, home)| {
                    (0..model.home.len())
                        .filter(|&other| other != spelling && model.home[other] == *home)
                        .collect()
                })
                .collect(),
        );
    }
    for pred in preds.get(&block).into_iter().flatten() {
        if executable.is_some_and(|edges| !edges.contains(&(*pred, block))) {
            continue;
        }
        if let Some(pred_out) = out.get(pred) {
            for (names, from) in state.names.iter_mut().zip(&pred_out.names) {
                names.extend(from);
            }
            match &mut same {
                Some(same) => {
                    for (partners, from) in same.iter_mut().zip(&pred_out.same) {
                        partners.retain(|partner| from.contains(partner));
                    }
                }
                None => same = Some(pred_out.same.clone()),
            }
            for (cell, from) in state.cells.iter_mut().zip(&pred_out.cells) {
                for (source, hidden) in from {
                    match cell.get_mut(source) {
                        Some(joined) => joined.retain(|spelling| hidden.contains(spelling)),
                        None => {
                            cell.insert(*source, hidden.clone());
                        }
                    }
                }
            }
        }
    }
    if let Some(same) = same {
        state.same = same;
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
        let mut reads: Vec<CellRead> = statement
            .uses
            .iter()
            .filter_map(|(&symbol, &version)| read_of(model, state, symbol, version))
            .collect();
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
                    write(model, state, early.symbol, version, strong);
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
                reads = join_reads(reads, statement, model, state);
            }
        }
        write_early(state, links.len());
        if let Some(found) = found.as_deref_mut() {
            found.extend(reads.into_iter().map(|read| (index, read)));
        }
        if !model.binding_only.contains(&(block, index)) {
            for (&symbol, &version) in &statement.defs {
                if model.bound.contains(&(block, index, symbol)) || written_early.contains(&symbol)
                {
                    continue;
                }
                let strong = !statement.may_defs.contains(&symbol);
                write(model, state, symbol, version, strong);
            }
        }
        if let Some(versions) = ssa
            .value_clobbers
            .get(&block)
            .and_then(|markers| markers.get(&index))
        {
            for (&symbol, &(_, fresh)) in versions {
                write(model, state, symbol, fresh, false);
            }
        }
    }
}

/// A write of `version` through `symbol` reaches every cell the spelling may
/// name; it replaces the cell's writes when the spelling names that cell alone,
/// and otherwise hides them from the spelling's own later reads.
fn write(model: &Model, state: &mut State, symbol: Symbol, version: Version, strong: bool) {
    let Some(&spelling) = model.index.get(&symbol) else {
        return;
    };
    let cells = &state.names[spelling];
    let replace = strong && !model.weak && cells.len() == 1;
    for &cell in cells {
        if replace {
            state.cells[cell].clear();
        } else if strong {
            for hidden in state.cells[cell].values_mut() {
                hidden.insert(spelling);
                hidden.extend(&state.same[spelling]);
            }
        }
        state.cells[cell].insert(Source::Write(symbol, version), BTreeSet::new());
    }
}

/// Point `link`'s local at its target's cells. A definite link to a spelling
/// also hides from the local whatever that spelling's own writes hide, and
/// joins the local to the spellings that surely name its variable. In the
/// root frame `x` and `::x` are one variable, so a link of either moves both.
fn apply_link(model: &Model, state: &mut State, link: &Link) {
    let definite = match link.target {
        Target::Spelling(spelling) if !link.may_not_run => Some(spelling),
        _ => None,
    };
    let home = model.home[link.local];
    if definite.is_some_and(|spelling| model.home[spelling] == home) {
        return;
    }
    for cell in &mut state.cells {
        for hidden in cell.values_mut() {
            let shared = definite.is_some_and(|spelling| hidden.contains(&spelling));
            hidden.remove(&link.local);
            if shared {
                hidden.insert(link.local);
            }
        }
    }
    for partner in std::mem::take(&mut state.same[link.local]) {
        state.same[partner].remove(&link.local);
    }
    if let Some(spelling) = definite {
        let mut group = state.same[spelling].clone();
        group.insert(spelling);
        for &member in &group {
            state.same[member].insert(link.local);
        }
        state.same[link.local] = group;
    }
    let cells = match link.target {
        Target::Spelling(spelling) => state.names[spelling].clone(),
        Target::Cell(cell) => BTreeSet::from([cell]),
    };
    if link.may_not_run {
        state.names[link.local].extend(cells);
    } else {
        state.names[link.local] = cells;
    }
    for twin in (0..model.home.len()).filter(|&twin| twin != link.local && model.home[twin] == home)
    {
        let names = state.names[link.local].clone();
        state.names[twin] = names;
        for cell in &mut state.cells {
            for hidden in cell.values_mut() {
                if hidden.contains(&link.local) {
                    hidden.insert(twin);
                } else {
                    hidden.remove(&twin);
                }
            }
        }
        for partner in std::mem::take(&mut state.same[twin]) {
            state.same[partner].remove(&twin);
        }
        let mut group = state.same[link.local].clone();
        group.insert(link.local);
        for &member in &group {
            state.same[member].insert(twin);
        }
        state.same[twin] = group;
    }
}

/// The statement's reads so far, joined with the same reads after one of its
/// substitutions links: a word may read the local between any two of them.
fn join_reads(
    before: Vec<CellRead>,
    statement: &SsaStatement,
    model: &Model,
    state: &State,
) -> Vec<CellRead> {
    let mut joined: BTreeMap<Symbol, CellRead> =
        before.into_iter().map(|read| (read.symbol, read)).collect();
    for (&symbol, &version) in &statement.uses {
        let Some(after) = read_of(model, state, symbol, version) else {
            continue;
        };
        match joined.get_mut(&symbol) {
            Some(read) => {
                for source in after.sources {
                    if !read.sources.contains(&source) {
                        read.sources.push(source);
                    }
                }
            }
            None => {
                joined.insert(symbol, after);
            }
        }
    }
    joined.into_values().collect()
}

fn read_of(model: &Model, state: &State, symbol: Symbol, version: Version) -> Option<CellRead> {
    let spelling = *model.index.get(&symbol)?;
    let sources: BTreeSet<Source> = state.names[spelling]
        .iter()
        .flat_map(|&cell| &state.cells[cell])
        .filter(|(_, hidden)| !hidden.contains(&spelling))
        .map(|(&source, _)| source)
        .collect();
    if sources.iter().all(|source| {
        matches!(source, Source::Entry) || matches!(source, Source::Write(s, _) if *s == symbol)
    }) {
        return None;
    }
    Some(CellRead {
        symbol,
        version,
        view: 0,
        sources: sources
            .into_iter()
            .filter_map(|source| match source {
                Source::Write(symbol, version) => Some((symbol, version)),
                Source::Entry => None,
            })
            .collect(),
    })
}

/// The spellings `ssa` ties to other cells, with the links each statement
/// makes, or `None` when no link or root-frame pair ties any.
fn model(func: &CfgFunction, ssa: &SsaFunction, found: LinkSites) -> Option<Model> {
    let LinkSites {
        mut sites,
        writes,
        unresolved: weak,
        ..
    } = found;
    let pairs = if func.root_frame {
        root_frame_pairs(ssa)
    } else {
        Vec::new()
    };
    let spelled = |name: &str| is_scalar(name).then(|| ssa.var_symbol(name)).flatten();
    if func.root_frame {
        for site in &mut sites {
            if spelled(&site.key).is_none()
                && let Some(twin) = root_twin(&site.key)
                && spelled(&twin).is_some()
            {
                site.key = twin;
            }
        }
    }
    let (index, home) = spellings(&sites, &pairs, &spelled)?;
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
        links_at: HashMap::new(),
        embedded_writes: HashMap::new(),
        binding_only: HashSet::new(),
        bound: HashSet::new(),
        weak,
    };
    let mut writes = writes.iter().peekable();
    for (position, site) in sites.iter().enumerate() {
        place_writes(&mut model, &mut writes, position, &spelled);
        let Some(local_symbol) = spelled(&site.local) else {
            continue;
        };
        let local = model.index[&local_symbol];
        let target = match spelled(&site.key) {
            Some(symbol) => Target::Spelling(model.index[&symbol]),
            None => Target::Cell(*key_cells.entry(site.key.as_str()).or_insert_with(|| {
                cell_count += 1;
                cell_count - 1
            })),
        };
        let at = (site.block, site.index);
        model.links_at.entry(at).or_default().push(Link {
            local,
            target,
            may_not_run: site.may_not_run,
            embedded: site.embedded,
        });
        if !site.embedded {
            if !writing.contains(&at) {
                model.binding_only.insert(at);
            } else if !site.writes_value {
                model.bound.insert((site.block, site.index, local_symbol));
            }
        }
    }
    place_writes(&mut model, &mut writes, sites.len(), &spelled);
    model.cell_count = cell_count;
    Some(model)
}

/// Each spelling the sites or root-frame pairs name, numbered, with the cell
/// it names at entry: a root pair's `::x` shares its `x`'s. `None` when the
/// frame spells none of them.
fn spellings(
    sites: &[LinkSite],
    pairs: &[(String, String)],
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

/// Each `::x` of the root frame whose `x` this frame also spells: both name
/// one cell from entry.
fn root_frame_pairs(ssa: &SsaFunction) -> Vec<(String, String)> {
    ssa.var_names()
        .iter()
        .filter_map(|name| {
            let relative = name.strip_prefix("::")?;
            (is_scalar(relative) && root_relative(relative) && ssa.var_symbol(relative).is_some())
                .then(|| (relative.to_owned(), name.clone()))
        })
        .collect()
}

/// A literal local a statement links.
struct LinkSite {
    local: String,
    /// The cell it links to, as `cell_key` names it.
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

/// The links a function makes.
struct LinkSites {
    /// Each literal local a statement links, in statement order.
    sites: Vec<LinkSite>,
    /// The names the commands a statement substitutes write between them.
    writes: Vec<WriteSite>,
    /// Some link's local or target is not literal, or the registry widens the
    /// variable cells (an expanded word): such a link may retarget any name, so
    /// no write may replace a cell.
    unresolved: bool,
    /// The links to a global or namespace variable named at run time.
    dynamic: Vec<FrameLink>,
}

impl LinkSites {
    fn frame_links(&self) -> Vec<FrameLink> {
        let known = self.sites.iter().filter(|site| site.key.starts_with("::"));
        let known = known.map(|site| FrameLink {
            at: (site.block, site.index),
            local: site.local.clone(),
            key: Some(site.key.clone()),
            writes_value: site.writes_value,
        });
        known.chain(self.dynamic.iter().cloned()).collect()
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

/// The links the statements in the `reached` blocks make.
fn link_sites(
    ssa: &SsaFunction,
    registry: &CommandRegistry,
    reached: Option<&HashSet<BlockId>>,
    namespace: Option<&str>,
) -> LinkSites {
    let mut dynamic = Vec::new();
    let mut sites = Vec::new();
    let mut writes = Vec::new();
    let mut unresolved = false;
    for (&block, ssa_block) in &ssa.blocks {
        if reached.is_some_and(|reached| !reached.contains(&block)) {
            continue;
        }
        for (index, statement) in ssa_block.statements.iter().enumerate() {
            let transitions = link_transitions(&statement.statement, registry);
            let own = if transitions.iter().any(|step| step.1) {
                own_writes(&statement.statement, registry)
            } else {
                None
            };
            for (transitions, embedded, may_not_run, written) in transitions {
                unresolved |= transitions.widens(StateTransitionDomain::VariableCells);
                for alias in transitions.variable_aliases() {
                    let (Some(local), Some(key)) = (
                        alias.local.literal(),
                        cell_key(&alias.target, registry, namespace),
                    ) else {
                        unresolved = true;
                        if let Some(local) = alias.local.literal()
                            && is_shared(&alias.target, registry)
                        {
                            dynamic.push(FrameLink {
                                at: (block, index),
                                local: local.to_owned(),
                                key: None,
                                writes_value: false,
                            });
                        }
                        continue;
                    };
                    sites.push(LinkSite {
                        local: local.to_owned(),
                        key,
                        block,
                        index,
                        writes_value: alias.writes_value,
                        embedded,
                        may_not_run,
                    });
                }
                for name in written {
                    writes.push(WriteSite {
                        last: own.as_ref().is_none_or(|own| own.contains(&name)),
                        name,
                        block,
                        index,
                        before_site: sites.len(),
                        may_not_run,
                    });
                }
            }
        }
    }
    LinkSites {
        sites,
        writes,
        unresolved,
        dynamic,
    }
}

/// The names `statement`'s own command writes, apart from the commands it
/// substitutes; `None` when they cannot be named.
fn own_writes(statement: &crate::ir::Statement, registry: &CommandRegistry) -> Option<Vec<String>> {
    use crate::ir::{Statement, WordExpr};
    use crate::ir_helpers::CommandWord;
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
    for (transitions, _, _, _) in link_transitions(statement, registry) {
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

/// The declared state transitions of each command `statement` substitutes
/// (`set ignored [upvar 0 y a]` links `a` too), flagged as embedded and, for
/// one in an expression or protected script, as one that may not run; then of
/// `statement` itself: Tcl runs the substitutions before the command.
pub(crate) fn link_transitions(
    statement: &crate::ir::Statement,
    registry: &CommandRegistry,
) -> Vec<(tcl_registry::StateTransitions, bool, bool, Vec<String>)> {
    let mut out = Vec::new();
    let embedded = crate::ir_helpers::evaluated_command_substitutions(statement, registry);
    for (words, in_frame) in embedded.all_commands_flagging_in_frame() {
        let Some(head) = words.first() else {
            continue;
        };
        let args: Vec<String> = words.iter().skip(1).map(|word| word.text.clone()).collect();
        let written =
            crate::ir_helpers::variable_write_effects_from_commands([words], registry).names;
        out.push((
            crate::alias::command_table_transitions(registry, &head.text, &args),
            true,
            in_frame,
            written,
        ));
    }
    if let Some(facts) = crate::var_escape::helpers::invocation_facts(statement, registry)
        && let Some(transitions) = facts.state_transitions.declared()
    {
        out.push((transitions.clone(), false, false, Vec::new()));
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

fn rpo(func: &CfgFunction) -> Vec<BlockId> {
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
    use super::current_namespace_key;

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
