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
//! A write replaces the cell only when every link of its class dominates
//! every block that spells the class, no statement before the link spells its
//! local (that name is another cell until the link runs), and no local of the class is linked at
//! two sites (a second link may retarget it, leaving the first target a cell
//! of its own); otherwise the write joins the earlier ones. A kill only drops
//! writes through other spellings: the read's own SSA version always joins
//! the view, so the answer never drops a value SSA's own chain carries.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    /// A link of the class may have run: until then a spelling reads only its
    /// own cell. A link local instead waits for a link of itself or of a name
    /// sharing its own cell ([`Source::Linked`]).
    Active,
    /// A link of this local may have run: before it, a write through the
    /// local reaches only the local's own cell.
    Linked(Symbol),
    Entry,
    Write(Symbol, Version),
    /// A write through a link local before its own link: it stays in the
    /// local's own cell, which that link discards (a link may not replace a
    /// variable that holds a value).
    Own(Symbol, Version),
}

/// Per class, each source that may supply the cell, with the spellings it is
/// hidden from: a later write through a spelling supplies every read of that
/// spelling, linked or not, until the name is linked again.
type State = Vec<BTreeMap<Source, BTreeSet<Symbol>>>;

struct Classes {
    of: HashMap<Symbol, usize>,
    definite: Vec<bool>,
    /// Classes whose spellings share a cell from entry (root-frame `x` and
    /// `::x`), with no link to run first.
    linked_at_entry: Vec<bool>,
    /// Link statements that write no value: their defs bind names, not values.
    links: HashSet<(BlockId, usize)>,
    /// The locals a link statement that also writes a value (`variable x v`)
    /// only binds.
    bound: HashSet<(BlockId, usize, Symbol)>,
    /// The locals each link statement binds.
    relinked: HashMap<(BlockId, usize), Vec<Symbol>>,
    /// Each link local of a class that shares no cell from entry, with the
    /// spellings that do not alias its own cell: until [`Source::Linked`], a
    /// write through it is hidden from them.
    own_cell: HashMap<Symbol, BTreeSet<Symbol>>,
}

/// Compute the per-cell reads of `ssa`, built from `func`.
#[must_use]
pub(crate) fn compute(
    func: &CfgFunction,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
) -> CellReads {
    compute_on(func, ssa, registry, None)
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
    ssa.cell_reads = compute_on(func, ssa, registry, Some(executable));
}

fn compute_on(
    func: &CfgFunction,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
    executable: Option<&HashSet<(BlockId, BlockId)>>,
) -> CellReads {
    let Some(classes) = classes(func, ssa, registry, executable) else {
        return CellReads::new();
    };
    let preds = func.predecessors_fx();
    let blocks = rpo(func);
    let mut out: FxHashMap<BlockId, State> = FxHashMap::default();
    let mut changed = true;
    while changed {
        changed = false;
        for &block in &blocks {
            let mut state = block_entry(
                block,
                func.entry,
                &preds,
                &out,
                &classes.linked_at_entry,
                executable,
            );
            transfer_block(ssa, &classes, block, &mut state, None);
            if out.get(&block) != Some(&state) {
                out.insert(block, state);
                changed = true;
            }
        }
    }
    let mut next_view = max_version(ssa);
    let mut reads = CellReads::new();
    for &block in &blocks {
        let mut state = block_entry(
            block,
            func.entry,
            &preds,
            &out,
            &classes.linked_at_entry,
            executable,
        );
        let mut found = Vec::new();
        transfer_block(ssa, &classes, block, &mut state, Some(&mut found));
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
    block: BlockId,
    entry: BlockId,
    preds: &FxHashMap<BlockId, rustc_hash::FxHashSet<BlockId>>,
    out: &FxHashMap<BlockId, State>,
    linked_at_entry: &[bool],
    executable: Option<&HashSet<(BlockId, BlockId)>>,
) -> State {
    let mut state: State = vec![BTreeMap::new(); linked_at_entry.len()];
    if block == entry {
        for (sources, &linked) in state.iter_mut().zip(linked_at_entry) {
            sources.insert(Source::Entry, BTreeSet::new());
            if linked {
                sources.insert(Source::Active, BTreeSet::new());
            }
        }
    }
    for pred in preds.get(&block).into_iter().flatten() {
        if executable.is_some_and(|edges| !edges.contains(&(*pred, block))) {
            continue;
        }
        if let Some(pred_out) = out.get(pred) {
            for (sources, from) in state.iter_mut().zip(pred_out) {
                for (source, hidden) in from {
                    match sources.get_mut(source) {
                        Some(joined) => joined.retain(|symbol| hidden.contains(symbol)),
                        None => {
                            sources.insert(*source, hidden.clone());
                        }
                    }
                }
            }
        }
    }
    state
}

fn transfer_block(
    ssa: &SsaFunction,
    classes: &Classes,
    block: BlockId,
    state: &mut State,
    mut found: Option<&mut Vec<(usize, CellRead)>>,
) {
    let Some(ssa_block) = ssa.blocks.get(&block) else {
        return;
    };
    for (index, statement) in ssa_block.statements.iter().enumerate() {
        if let Some(found) = found.as_deref_mut() {
            for (&symbol, &version) in &statement.uses {
                if let Some(read) = read_of(classes, state, symbol, version) {
                    found.push((index, read));
                }
            }
        }
        for symbol in classes.relinked.get(&(block, index)).into_iter().flatten() {
            if let Some(&class) = classes.of.get(symbol) {
                for hidden in state[class].values_mut() {
                    hidden.remove(symbol);
                }
                state[class].insert(Source::Active, BTreeSet::new());
                state[class].insert(Source::Linked(*symbol), BTreeSet::new());
                state[class]
                    .retain(|source, _| !matches!(source, Source::Own(own, _) if own == symbol));
            }
        }
        if !classes.links.contains(&(block, index)) {
            let writes: Vec<(usize, Symbol, Version)> = statement
                .defs
                .iter()
                .filter(|&(&symbol, _)| !classes.bound.contains(&(block, index, symbol)))
                .filter_map(|(&symbol, &version)| {
                    Some((*classes.of.get(&symbol)?, symbol, version))
                })
                .collect();
            for &(class, symbol, _) in &writes {
                if statement.may_defs.contains(&symbol) {
                    continue;
                }
                if classes.definite[class] {
                    state[class]
                        .retain(|source, _| matches!(source, Source::Active | Source::Linked(_)));
                }
                for hidden in state[class].values_mut() {
                    hidden.insert(symbol);
                }
            }
            for (class, symbol, version) in writes {
                let (source, hidden) = write_source(classes, &state[class], symbol, version);
                state[class].insert(source, hidden);
            }
        }
        if let Some(versions) = ssa
            .value_clobbers
            .get(&block)
            .and_then(|markers| markers.get(&index))
        {
            for (&symbol, &(_, fresh)) in versions {
                if let Some(&class) = classes.of.get(&symbol) {
                    let (source, hidden) = write_source(classes, &state[class], symbol, fresh);
                    state[class].insert(source, hidden);
                }
            }
        }
    }
}

/// The source a write through `symbol` adds, with the spellings it is hidden
/// from: before the local's own link, an [`Source::Own`] write hidden from the
/// spellings that do not alias its own cell.
fn write_source(
    classes: &Classes,
    sources: &BTreeMap<Source, BTreeSet<Symbol>>,
    symbol: Symbol,
    version: Version,
) -> (Source, BTreeSet<Symbol>) {
    match classes.own_cell.get(&symbol) {
        Some(others) if !sources.contains_key(&Source::Linked(symbol)) => {
            (Source::Own(symbol, version), others.clone())
        }
        _ => (Source::Write(symbol, version), BTreeSet::new()),
    }
}

fn read_of(classes: &Classes, state: &State, symbol: Symbol, version: Version) -> Option<CellRead> {
    let class = *classes.of.get(&symbol)?;
    let connected = match classes.own_cell.get(&symbol) {
        Some(hidden) => state[class]
            .keys()
            .any(|source| matches!(source, Source::Linked(linked) if !hidden.contains(linked))),
        None => state[class].contains_key(&Source::Active),
    };
    if !connected {
        return None;
    }
    let sources: Vec<Source> = state[class]
        .iter()
        .filter(|(source, hidden)| {
            matches!(source, Source::Entry | Source::Write(..) | Source::Own(..))
                && !hidden.contains(&symbol)
        })
        .map(|(&source, _)| source)
        .collect();
    if sources.iter().all(|source| {
        matches!(source, Source::Entry)
            || matches!(source, Source::Write(s, _) | Source::Own(s, _) if *s == symbol)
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
                Source::Write(symbol, version) | Source::Own(symbol, version) => {
                    Some((symbol, version))
                }
                Source::Active | Source::Linked(_) | Source::Entry => None,
            })
            .collect(),
    })
}

/// The classes of scalar names `ssa` spells that share a cell, with the
/// statements that link them, or `None` when no two names share one.
fn classes(
    func: &CfgFunction,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
    executable: Option<&HashSet<(BlockId, BlockId)>>,
) -> Option<Classes> {
    let mut union = Union::default();
    let reached: Option<HashSet<BlockId>> = executable.map(|edges| {
        edges
            .iter()
            .map(|&(_, to)| to)
            .chain(std::iter::once(func.entry))
            .collect()
    });
    let (link_sites, unresolved) = link_sites(ssa, registry, reached.as_ref(), &mut union);
    let entry_linked = if func.root_frame {
        root_frame_pairs(ssa, &mut union)
    } else {
        Vec::new()
    };
    let mut members: HashMap<String, Vec<Symbol>> = HashMap::new();
    for name in union.names() {
        if is_scalar(&name)
            && let Some(symbol) = ssa.var_symbol(&name)
        {
            members.entry(union.find(&name)).or_default().push(symbol);
        }
    }
    let mut roots: Vec<String> = members
        .iter()
        .filter(|(_, symbols)| symbols.len() > 1)
        .map(|(root, _)| root.clone())
        .collect();
    if roots.is_empty() {
        return None;
    }
    roots.sort_unstable();
    let mut of = HashMap::new();
    for (class, root) in roots.iter().enumerate() {
        for &symbol in &members[root] {
            of.insert(symbol, class);
        }
    }
    let spelled = spellings(ssa, &of, roots.len());
    let repeats = repeated_links(ssa, &link_sites);
    let mut sites_of: HashMap<String, usize> = HashMap::new();
    let mut writing: HashSet<(BlockId, usize)> = HashSet::new();
    for (site, &repeated) in link_sites.iter().zip(&repeats) {
        if !repeated {
            *sites_of.entry(site.local.clone()).or_default() += 1;
        }
        if site.writes_value {
            writing.insert((site.block, site.index));
        }
    }
    let mut definite = vec![!unresolved; roots.len()];
    let mut linked_at_entry = vec![false; roots.len()];
    for name in &entry_linked {
        if let Some(&class) = ssa.var_symbol(name).and_then(|symbol| of.get(&symbol)) {
            linked_at_entry[class] = true;
        }
    }
    let mut links = HashSet::new();
    let mut bound = HashSet::new();
    let mut relinked: HashMap<(BlockId, usize), Vec<Symbol>> = HashMap::new();
    for (site, repeated) in link_sites.iter().zip(repeats) {
        let (block, index) = (site.block, site.index);
        let Some(symbol) = ssa.var_symbol(&site.local) else {
            continue;
        };
        let Some(&class) = of.get(&symbol) else {
            continue;
        };
        relinked.entry((block, index)).or_default().push(symbol);
        if !site.embedded {
            if !writing.contains(&(block, index)) {
                links.insert((block, index));
            } else if !site.writes_value {
                bound.insert((block, index, symbol));
            }
        }
        if !repeated && (sites_of[&site.local] > 1 || !precedes(ssa, &spelled[class], site, symbol))
        {
            definite[class] = false;
        }
    }
    let own_cell = own_cell_locals(ssa, &link_sites, &of, &linked_at_entry);
    Some(Classes {
        of,
        definite,
        linked_at_entry,
        links,
        bound,
        relinked,
        own_cell,
    })
}

/// Each `::x` of the root frame that also spells `x`, joined with it in `union`:
/// both name one cell from entry.
fn root_frame_pairs(ssa: &SsaFunction, union: &mut Union) -> Vec<String> {
    let mut paired = Vec::new();
    for name in ssa.var_names() {
        if let Some(relative) = name.strip_prefix("::")
            && is_scalar(relative)
            && !relative.contains("::")
            && ssa.var_symbol(relative).is_some()
        {
            union.join(relative, name);
            paired.push(name.to_owned());
        }
    }
    paired
}

/// Each statement of each class, with the member it spells there.
fn spellings(
    ssa: &SsaFunction,
    of: &HashMap<Symbol, usize>,
    count: usize,
) -> Vec<BTreeSet<(BlockId, usize, Symbol)>> {
    let mut spelled = vec![BTreeSet::new(); count];
    for (&block, ssa_block) in &ssa.blocks {
        for (index, statement) in ssa_block.statements.iter().enumerate() {
            for symbol in statement.uses.keys().chain(statement.defs.keys()) {
                if let Some(&class) = of.get(symbol) {
                    spelled[class].insert((block, index, *symbol));
                }
            }
        }
    }
    spelled
}

/// Whether the link `site` makes for `symbol` comes before every spelling of
/// its class: it dominates them, and no earlier statement of its block spells
/// the local.
fn precedes(
    ssa: &SsaFunction,
    spelled: &BTreeSet<(BlockId, usize, Symbol)>,
    site: &LinkSite,
    symbol: Symbol,
) -> bool {
    spelled.iter().all(|&(block, at, spelling)| {
        if spelling == symbol && block == site.block {
            at >= site.index
        } else {
            dominates(ssa, site.block, block)
        }
    })
}

/// Each link local of a class that shares no cell from entry, with the
/// members of its class that alias neither it nor, through a chain of links,
/// a name that does (`upvar 0 a b` shares `a`'s own cell with `b`).
fn own_cell_locals(
    ssa: &SsaFunction,
    sites: &[LinkSite],
    of: &HashMap<Symbol, usize>,
    linked_at_entry: &[bool],
) -> HashMap<Symbol, BTreeSet<Symbol>> {
    let mut own_cell = HashMap::new();
    for site in sites {
        let Some(symbol) = ssa.var_symbol(&site.local) else {
            continue;
        };
        let Some(&class) = of.get(&symbol) else {
            continue;
        };
        if linked_at_entry[class] || own_cell.contains_key(&symbol) {
            continue;
        }
        let mut sharing: HashSet<&str> = HashSet::from([site.local.as_str()]);
        while let Some(next) = sites.iter().find(|other| {
            sharing.contains(other.key.as_str()) && !sharing.contains(other.local.as_str())
        }) {
            sharing.insert(next.local.as_str());
        }
        let hidden = of
            .iter()
            .filter(|&(_, &other)| other == class)
            .map(|(&member, _)| member)
            .filter(|&member| {
                !sharing
                    .iter()
                    .any(|name| ssa.var_symbol(name) == Some(member))
            })
            .collect();
        own_cell.insert(symbol, hidden);
    }
    own_cell
}

/// For each site, whether an earlier link of its local to the same cell
/// dominates it: linking a name again to its own cell changes nothing.
fn repeated_links(ssa: &SsaFunction, sites: &[LinkSite]) -> Vec<bool> {
    sites
        .iter()
        .map(|site| {
            sites.iter().any(|earlier| {
                earlier.local == site.local
                    && earlier.key == site.key
                    && if earlier.block == site.block {
                        earlier.index < site.index
                    } else {
                        dominates(ssa, earlier.block, site.block)
                    }
            })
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
}

/// Each literal local a statement in a `reached` block links; every local
/// joins its target's class in `union`. The flag is set when some link's local or target
/// is not literal, or the registry widens the variable cells (an expanded
/// word): such a link may retarget any name, so no class may strongly kill.
fn link_sites(
    ssa: &SsaFunction,
    registry: &CommandRegistry,
    reached: Option<&HashSet<BlockId>>,
    union: &mut Union,
) -> (Vec<LinkSite>, bool) {
    let mut sites = Vec::new();
    let mut unresolved = false;
    for (&block, ssa_block) in &ssa.blocks {
        if reached.is_some_and(|reached| !reached.contains(&block)) {
            continue;
        }
        for (index, statement) in ssa_block.statements.iter().enumerate() {
            for (transitions, embedded) in link_transitions(&statement.statement, registry) {
                unresolved |= transitions.widens(StateTransitionDomain::VariableCells);
                for alias in transitions.variable_aliases() {
                    let (Some(local), Some(key)) =
                        (alias.local.literal(), cell_key(&alias.target, registry))
                    else {
                        unresolved = true;
                        continue;
                    };
                    union.join(local, &key);
                    sites.push(LinkSite {
                        local: local.to_owned(),
                        key,
                        block,
                        index,
                        writes_value: alias.writes_value,
                        embedded,
                    });
                }
            }
        }
    }
    (sites, unresolved)
}

/// The names of this frame that `statement` ties to a cell another spelling
/// may write: each linked local, and its target where this frame spells it.
/// `None` when a link it may make names no literal local or target.
pub(crate) fn linked_names(
    statement: &crate::ir::Statement,
    registry: &CommandRegistry,
) -> Option<Vec<String>> {
    let mut names = Vec::new();
    for (transitions, _) in link_transitions(statement, registry) {
        if transitions.widens(StateTransitionDomain::VariableCells) {
            return None;
        }
        for alias in transitions.variable_aliases() {
            names.push(alias.local.literal()?.to_owned());
            names.push(cell_key(&alias.target, registry)?);
        }
    }
    Some(names)
}

/// The declared state transitions of `statement` and of each command it
/// substitutes (`set ignored [upvar 0 y a]` links `a` too), the latter flagged.
fn link_transitions(
    statement: &crate::ir::Statement,
    registry: &CommandRegistry,
) -> Vec<(tcl_registry::StateTransitions, bool)> {
    let mut out = Vec::new();
    if let Some(facts) = crate::var_escape::helpers::invocation_facts(statement, registry)
        && let Some(transitions) = facts.state_transitions.declared()
    {
        out.push((transitions.clone(), false));
    }
    let embedded = crate::ir_helpers::evaluated_command_substitutions(statement, registry);
    for words in embedded.all_commands() {
        let Some(head) = words.first() else {
            continue;
        };
        let args: Vec<String> = words.iter().skip(1).map(|word| word.text.clone()).collect();
        out.push((
            crate::alias::command_table_transitions(registry, &head.text, &args),
            true,
        ));
    }
    out
}

/// The cell a link's target names, as a spelling of this frame where it has
/// one: the local itself for the current frame, and the qualified name for the
/// global one or for a variable of an absolute namespace. A cell of another
/// frame or of a relative namespace gets a key no variable spells, so the
/// locals linked to it share a class without any local of the same name.
fn cell_key(target: &VariableAliasTarget, registry: &CommandRegistry) -> Option<String> {
    match target {
        VariableAliasTarget::Global { variable } => Some(global_spelling(variable.literal()?)),
        VariableAliasTarget::CallerSelectedFrame { frame, variable } => {
            let variable = variable.literal()?;
            let level = frame.frame_level(registry)?;
            if level.is_current_frame() {
                Some(variable.to_owned())
            } else if level.is_global_frame() {
                Some(global_spelling(variable))
            } else if matches!(level, tcl_registry::FrameLevel::Dynamic) {
                None
            } else {
                Some(format!("\0frame {level:?} {variable}"))
            }
        }
        VariableAliasTarget::CurrentNamespace { variable } => {
            Some(format!("\0namespace {}", variable.literal()?))
        }
        VariableAliasTarget::Namespace {
            namespace,
            variable,
        } => {
            let (namespace, variable) = (namespace.literal()?, variable.literal()?);
            Some(match namespace.strip_prefix("::") {
                Some(_) if variable.contains("::") => format!("\0namespace {namespace} {variable}"),
                Some("") => global_spelling(variable),
                Some(_) => format!("{namespace}::{variable}"),
                None => format!("\0namespace {namespace} {variable}"),
            })
        }
    }
}

fn global_spelling(variable: &str) -> String {
    format!("::{}", variable.trim_start_matches(':'))
}

fn is_scalar(name: &str) -> bool {
    !name.contains('(')
}

fn dominates(ssa: &SsaFunction, dominator: BlockId, block: BlockId) -> bool {
    let mut current = Some(block);
    while let Some(id) = current {
        if id == dominator {
            return true;
        }
        current = ssa.idom.get(&id).copied().flatten();
    }
    false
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

#[derive(Default)]
struct Union {
    parent: HashMap<String, String>,
}

impl Union {
    fn find(&mut self, name: &str) -> String {
        let parent = self
            .parent
            .entry(name.to_owned())
            .or_insert_with(|| name.to_owned())
            .clone();
        if parent == name {
            return parent;
        }
        let root = self.find(&parent);
        self.parent.insert(name.to_owned(), root.clone());
        root
    }

    fn join(&mut self, a: &str, b: &str) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            let (low, high) = if a < b { (a, b) } else { (b, a) };
            self.parent.insert(high, low);
        }
    }

    fn names(&self) -> Vec<String> {
        self.parent.keys().cloned().collect()
    }
}
