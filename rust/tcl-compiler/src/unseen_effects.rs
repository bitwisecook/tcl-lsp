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

//! What code the module cannot see may do to one function.
//!
//! A command the module does not define, a computed head, a rebound name, a
//! file the function sources: each runs code the analyser never reads, and
//! that code may install a variable trace, rebind a command, or read, write
//! or unset any variable of a frame it reaches. [`UnseenEffects`] records
//! where such code runs in one function, once, from the CFG builder's
//! [`crate::ir::SyntheticMarker::UnseenCall`] markers, beside the function's
//! own computed-name accesses ([`DynamicNameBarrier`]).
//!
//! Which of those sites reach the function's own frame is a choice each
//! consumer makes with a [`Policy`]: every rewrite passes
//! [`Policy::Sound`], every diagnostic [`Policy::Lenient`]. See
//! `docs/design/compiler/unseen-effects.md`.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use rustc_hash::FxHashSet;
use tcl_lexer::Span;
use tcl_registry::{CommandRegistry, Traits};

use crate::cfg::{BlockId, Function as CfgFunction, ScriptWrites, Terminator};
use crate::dynamic_names::DynamicNameBarrier;
use crate::ir::Statement;
use crate::ir_helpers::{
    CommandWord, destroyed_variables, evaluated_command_substitutions,
    expression_command_substitutions_with_replay, nested_bodies, own_script_commands,
    variable_write_effects_from_commands,
};
use crate::realm::HeadSpelling;

/// Which unseen sites a consumer assumes reach the function's own frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// Every site reaches it: a sourced file runs there, and any other
    /// unseen command reaches it through `uplevel 1` or `upvar 1`. Every
    /// rewrite reads this view.
    Sound,
    /// Only a site that reaches it directly: a sourced file, or, in the
    /// global frame, any unseen code, which can name a global. A command in a
    /// procedure would need `uplevel 1` or `upvar 1` on a name it is not
    /// handed; a name it is handed is answered per name
    /// ([`crate::interprocedural::collect_opaque_callee_name_args`]). For
    /// diagnostics, where a false positive costs more than a missed warning.
    Lenient,
}

impl Policy {
    /// The policy's name, as the explorer prints it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sound => "sound",
            Self::Lenient => "lenient",
        }
    }
}

/// Why the code at a site is code the module cannot see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnseenKind {
    /// A file the function sources: its code runs in the function's frame.
    SourcedFile,
    /// The statement's own head is spelled at run time
    /// ([`crate::realm::HeadSpelling::Computed`]).
    Head,
    /// Any other command the CFG builder marks: a literal head the command
    /// bindings cannot name, one a `rename` or an alias may have moved, or a
    /// command a `[…]` substitution runs.
    Command,
}

impl UnseenKind {
    /// The kind's name, as the explorer prints it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SourcedFile => "sourced-file",
            Self::Head => "head",
            Self::Command => "command",
        }
    }
}

/// Where code the module cannot see may run: the statement `index` of
/// `block`, a marker sharing its host statement's span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnseenSite {
    /// The block the marker is in.
    pub block: BlockId,
    /// The marker's index among the block's statements.
    pub index: usize,
    /// Why the code is unseen.
    pub kind: UnseenKind,
    /// The text states what the call runs, and it stays in its own frame
    /// ([`crate::cfg::Function::own_frame_calls`]).
    pub(crate) stays: bool,
    /// The code runs in another frame, and its text is known
    /// ([`crate::cfg::Function::elsewhere_unseen`]).
    pub(crate) elsewhere: bool,
}

impl UnseenSite {
    /// Whether the site's code reaches the current frame without `uplevel` or
    /// `upvar`: a sourced file runs in it, and in the global frame any code
    /// names its variables.
    const fn reaches_directly(self, global_frame: bool) -> bool {
        !self.stays && (global_frame || matches!(self.kind, UnseenKind::SourcedFile))
    }
}

/// Code the module cannot see, for one function: each site where it may run
/// and the function's own computed-name accesses. Built once with the
/// [`crate::compilation_unit::FunctionUnit`]; read through [`Self::view`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnseenEffects {
    /// Nothing was read: every query answers that unseen code may run and
    /// may do anything ([`Self::unknown`]).
    unknown: bool,
    global_frame: bool,
    sites: Vec<UnseenSite>,
    diagnostic_call_sites: Vec<(BlockId, usize, crate::cfg::DiagnosticCallFrame)>,
    /// The blocks some site's block reaches over at least one edge.
    after_any: HashSet<BlockId>,
    /// The same, from the blocks of a site that reaches the frame directly.
    after_direct: HashSet<BlockId>,
    by_name: DynamicNameBarrier,
    /// `by_name.writes` less a link to a computed name
    /// ([`crate::computed_links`]) and the writes of a callee's caller-frame script
    /// that spells every name it writes: such a script may write another
    /// name only if code the module cannot see shadows one of its commands
    /// in the caller's namespace
    /// ([`crate::cfg::CalleeNames::unspelled_writes`]).
    spelled_writes_only: bool,
    /// [`crate::cfg::Function::callee_names`].
    callee_names: crate::cfg::CalleeNames,
    /// Where a script that is run-time data is all that may write another
    /// name; none where something else may.
    scripts: Option<UnspelledSites>,
    /// Where a command of the function writes a computed name.
    computed: UnspelledSites,
    /// The names that the scripts in the words of a command leave unset, where
    /// one of the writes above has a place.
    unset_inside: UnsetNames,
    /// Where a link to a computed name is written: a diagnostic counts the
    /// write, not the link.
    links: UnspelledSites,
}

/// Whether a function may write a name nothing spells.
#[derive(Debug, Clone)]
pub struct UnspelledWrites {
    /// By any means.
    pub anywhere: bool,
    /// By other means than [`crate::cfg::Function::opaque_scripts`] and
    /// [`Self::computed`].
    pub elsewhere: bool,
    /// Where its own commands write a computed name (`eval $s`, `set $n 1`).
    pub computed: Vec<(BlockId, usize)>,
    /// Where it does by writing a link to a computed name
    /// ([`crate::computed_links::LinkedWrites::sites`]), counted in none.
    pub through_links: Vec<(BlockId, usize)>,
}

/// A statement's place, as in [`UnspelledSites::sites`], and its span.
type PlacedSpan = ((BlockId, usize), Span);

/// Statements that may write a name nothing spells.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct UnspelledSites {
    /// Each one's place in its block, a terminator's being `usize::MAX`.
    sites: Vec<(BlockId, usize)>,
    /// The blocks reached from one of them.
    after: HashSet<BlockId>,
    /// What the ones that spell their variables may write.
    spelled: HashMap<(BlockId, usize), ScriptWrites>,
}

impl UnspelledSites {
    fn new(cfg: &CfgFunction, mut sites: Vec<(BlockId, usize)>) -> Self {
        sites.sort_unstable();
        Self {
            after: reached_after(cfg, sites.iter().map(|&(block, _)| block)),
            sites,
            spelled: HashMap::new(),
        }
    }

    /// The last place in a block of each of `spans`, as a marker of the
    /// statement stands before it; none where one of them stands nowhere.
    fn of_spans(cfg: &CfgFunction, spans: &FxHashSet<Span>) -> Option<Vec<PlacedSpan>> {
        let mut found = HashSet::new();
        let mut sites = Vec::new();
        for (&id, block) in &cfg.blocks {
            let mut last = HashMap::new();
            let statements = block.statements.iter().map(Statement::span).enumerate();
            let end = block.terminator.as_ref().and_then(Terminator::span);
            for (index, span) in statements.chain(end.map(|span| (usize::MAX, span))) {
                if spans.contains(&span) {
                    last.insert(span, index);
                }
            }
            for (span, index) in last {
                sites.push(((id, index), span));
                found.insert(span);
            }
        }
        (found.len() == spans.len()).then_some(sites)
    }

    /// Those of [`crate::cfg::Function::opaque_scripts`].
    fn of_opaque_scripts(cfg: &CfgFunction) -> Option<Self> {
        let placed = Self::of_spans(cfg, &cfg.opaque_scripts.keys().copied().collect())?;
        let spelled = placed.iter().filter_map(|&(site, span)| {
            let writes = &cfg.opaque_scripts[&span];
            (*writes != ScriptWrites::Any).then(|| (site, writes.clone()))
        });
        Some(Self {
            spelled: spelled.collect(),
            ..Self::new(cfg, placed.iter().map(|&(site, _)| site).collect())
        })
    }

    /// Whether one may have run before statement `index` of `block`, or
    /// before its terminator (-1). A read in the words of its own
    /// statement is taken to come first (`puts $b[if 1 $script]`).
    fn may_precede(&self, block: BlockId, index: i32) -> bool {
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        self.after.contains(&block)
            || self
                .sites
                .iter()
                .any(|&(site, last)| site == block && last < index)
    }

    /// Whether the statement at `site` is one that may write `name`.
    fn writes_at(&self, name: &str, site: (BlockId, usize)) -> bool {
        self.sites.contains(&site)
            && (self.spelled.get(&site)).is_none_or(|writes| writes.may_write(name))
    }

    fn stands_at(&self, block: BlockId, index: i32) -> bool {
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        self.sites.contains(&(block, index))
    }

    /// Whether one may be what sets `name` for a read: some path leads from it
    /// to the read with no `unset` of the name and no store on the way, and, if
    /// `undone`, no `unset` that it always comes before leads to the read. That
    /// it may leave its loop by a `break` of its own does not count. One that
    /// comes too late for the first time, and one of `others`, ends a path as a
    /// store does.
    fn may_supply(
        &self,
        name: &str,
        (block, index): (BlockId, i32),
        code: &FunctionCode<'_>,
        others: Option<&Self>,
        (unset_inside, undone): (&UnsetNames, bool),
    ) -> bool {
        let read = (block, usize::try_from(index).unwrap_or(usize::MAX));
        // One of another kind may come before a read in its own statement.
        if !undone && self.stands_at(block, index) {
            return true;
        }
        if !self.may_precede(block, index) {
            return false;
        }
        let predecessors = code.cfg.predecessors();
        let mut seen = HashSet::new();
        // A `catch` or `try` body does not dominate the code after it, as it
        // may fail at once, but whenever the block before the body runs, so
        // does the body, from its first command on.
        let mut entered = vec![block];
        while let Some(before) = code.block_before(entered[entered.len() - 1], &predecessors)
            && !entered.contains(&before)
        {
            entered.push(before);
        }
        // One that only comes after the read is too late for its first time.
        let comes_later = |site: BlockId, at: usize| {
            if site == read.0 {
                at >= read.1
            } else {
                !entered.contains(&site)
                    && (entered.iter()).any(|&from| crate::loops::dominates(code.ssa, from, site))
            }
        };
        // What a command the module cannot see does counts only where it always
        // comes first ([`UnseenView::ran_before_must`]).
        let counts = |sites: &Self, site: (BlockId, usize)| {
            sites.writes_at(name, site)
                && (sites.spelled.get(&site) != Some(&ScriptWrites::Unseen)
                    || site_precedes(code.ssa, site, (block, index)))
        };
        let undoes = |block: BlockId, at: usize| {
            self.sites.iter().any(|&(site, last)| {
                let before = if site == block {
                    last < at
                } else {
                    crate::loops::dominates(code.ssa, site, block)
                };
                before && counts(self, (site, last))
            })
        };
        let writes = |block: BlockId, at: usize| {
            if !counts(self, (block, at)) {
                let other = others.is_some_and(|others| counts(others, (block, at)));
                return other.then_some(Met::Store);
            }
            let later = comes_later(block, at);
            Some(if later { Met::Store } else { Met::Script })
        };
        let mut supplied = false;
        let mut work = vec![read];
        while let Some((block, end)) = work.pop() {
            let statements = code.ssa.blocks.get(&block).map(|block| &block.statements);
            let before = statements.map_or(&[][..], |all| &all[..end.min(all.len())]);
            let met = before.iter().enumerate().rev().find_map(|(at, found)| {
                let written = writes(block, at);
                let inside = unset_inside.get(&(block, at));
                match inside.and_then(|names| names.get(name)) {
                    Some(UnsetInside::AfterData) if written.is_some() || undone => Some(Met::Unset),
                    _ if written.is_some() => written,
                    Some(&place) => code
                        .met(name, found)
                        .or_else(|| (undone || place == UnsetInside::First).then_some(Met::Unset)),
                    None => code.met(name, found),
                }
                .map(|met| (met, at))
            });
            match met {
                Some((Met::Unset, at)) if undone && undoes(block, at) => return false,
                Some((Met::Script, _)) => supplied = true,
                _ => {}
            }
            if met.is_some() {
                continue;
            }
            for &from in predecessors.get(&block).into_iter().flatten() {
                let source = &code.cfg.blocks[&from];
                let jumps = source.terminator.as_ref().is_some_and(|terminator| {
                    let span = terminator.span();
                    span.is_some_and(|span| code.cfg.opaque_scripts.contains_key(&span))
                        && terminator.jumps_unseen(block, source.statements.is_empty())
                });
                if jumps || code.fails_unset(name, from, block) || !code.executable.contains(&from)
                {
                    continue;
                }
                match writes(from, usize::MAX) {
                    Some(met) => supplied |= matches!(met, Met::Script),
                    None if seen.insert(from) => work.push((from, usize::MAX)),
                    None => {}
                }
            }
        }
        supplied
    }
}

/// Where an `unset` stands in the scripts of a command that keeps them in its
/// words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnsetInside {
    /// Before every other command, and it always runs.
    First,
    /// After the last script there that is run-time data.
    AfterData,
    /// Elsewhere.
    Later,
}

/// [`names_left_unset`] of each statement that leaves any.
type UnsetNames = HashMap<(BlockId, usize), HashMap<String, UnsetInside>>;

fn unset_inside(cfg: &CfgFunction, registry: &CommandRegistry) -> UnsetNames {
    let mut found = HashMap::new();
    for (&id, block) in &cfg.blocks {
        for (index, stmt) in block.statements.iter().enumerate() {
            let unset = match cfg.opaque_scripts_inside.get(&stmt.span()) {
                Some(names) => {
                    let names = names.iter().cloned();
                    names.map(|name| (name, UnsetInside::AfterData)).collect()
                }
                None => names_left_unset(stmt, registry),
            };
            if !unset.is_empty() {
                found.insert((id, index), unset);
            }
        }
    }
    found
}

/// The names whose last mention in the scripts of a command that keeps them in
/// its words (`catch {unset x}` at the top level) is an `unset`.
fn names_left_unset(stmt: &Statement, registry: &CommandRegistry) -> HashMap<String, UnsetInside> {
    let mut unset = HashMap::new();
    if stmt.synthetic_marker().is_some() {
        return unset;
    }
    let scripts = own_script_commands(stmt, registry, None);
    if scripts.opaque {
        return unset;
    }
    for (index, words) in scripts.all_commands().enumerate() {
        let written = variable_write_effects_from_commands([words], registry).names;
        unset.retain(|name, _| !written.contains(name));
        for (at, name) in destroyed_variables(words, registry).into_iter().enumerate() {
            let first = index + at == 0 && !scripts.is_in_body(0);
            let place = if first {
                UnsetInside::First
            } else {
                UnsetInside::Later
            };
            unset.insert(name, place);
        }
    }
    unset
}

/// What a path back from a read of a name meets.
#[derive(Clone, Copy)]
enum Met {
    /// An `unset` of it.
    Unset,
    /// A store.
    Store,
    /// A script that may store it.
    Script,
}

/// The code of a function, for a question about one of its names.
#[derive(Clone, Copy)]
pub(crate) struct FunctionCode<'a> {
    pub(crate) cfg: &'a CfgFunction,
    pub(crate) ssa: &'a crate::ssa::SsaFunction,
    pub(crate) registry: &'a CommandRegistry,
    pub(crate) executable: &'a HashSet<BlockId>,
}

impl FunctionCode<'_> {
    /// The one block that `block` always follows: the one before a `catch` or
    /// `try` body, or the step before it in such a body.
    fn block_before(
        &self,
        block: BlockId,
        predecessors: &HashMap<BlockId, HashSet<BlockId>>,
    ) -> Option<BlockId> {
        let mut entries = self.cfg.region_entries.iter();
        if let Some(entry) = entries.find(|entry| entry.first == block) {
            return Some(entry.source);
        }
        let mut sources = predecessors.get(&block)?.iter().copied();
        let (before, None) = (sources.next()?, sources.next()) else {
            return None;
        };
        let end = self.cfg.blocks.get(&before)?.terminator.as_ref();
        matches!(end, Some(Terminator::Goto { .. })).then_some(before)
    }

    /// Whether an edge is only the failure of an `unset` of `name` that starts
    /// a `catch` or `try` body: it fails where the name is not set.
    fn fails_unset(&self, name: &str, from: BlockId, to: BlockId) -> bool {
        if self.cfg.blocks[&from].successors().contains(&to) {
            return false;
        }
        let entries = self.cfg.region_entries.iter();
        let mut first = entries
            .filter(|entry| (entry.source, entry.handler) == (from, to))
            .map(|entry| self.cfg.blocks[&entry.first].statements.first())
            .peekable();
        first.peek().is_some()
            && first.all(|first| {
                first
                    .and_then(|first| crate::cfg_builder::destroyed_names(first, self.registry))
                    .is_some_and(|names| names.first().is_some_and(|unset| unset == name))
            })
    }

    fn met(&self, name: &str, found: &crate::ssa::SsaStatement) -> Option<Met> {
        let unsets = crate::cfg_builder::destroyed_names(&found.statement, self.registry);
        if unsets.is_some_and(|names| names.iter().any(|unset| unset == name)) {
            return Some(Met::Unset);
        }
        let symbol = self.ssa.var_symbol(name)?;
        (found.defs.contains_key(&symbol) && !found.may_defs.contains(&symbol))
            .then_some(Met::Store)
    }
}

impl UnseenEffects {
    /// The fact for `cfg`, whose computed-name accesses are `by_name`, of
    /// which `unspelled` says whether a write remains once a callee's
    /// caller-frame script is taken to write only the names it spells.
    #[must_use]
    pub fn build(
        cfg: &CfgFunction,
        registry: &CommandRegistry,
        by_name: DynamicNameBarrier,
        unspelled: UnspelledWrites,
    ) -> Self {
        let mut ids: Vec<BlockId> = cfg.blocks.keys().copied().collect();
        ids.sort_unstable();
        let mut sites = Vec::new();
        let mut diagnostic_call_sites = Vec::new();
        for id in ids {
            let block = &cfg.blocks[&id];
            for (index, stmt) in block.statements.iter().enumerate() {
                if stmt.synthetic_marker().is_none()
                    && let Some(&frame) = cfg.diagnostic_call_frames.get(&stmt.span())
                {
                    diagnostic_call_sites.push((id, index, frame));
                }
                if crate::ssa::is_unseen_call_marker(stmt) {
                    let kind = site_kind(block, stmt.span(), registry);
                    sites.push(UnseenSite {
                        block: id,
                        index,
                        kind,
                        stays: cfg.own_frame_calls.contains(&stmt.span()),
                        elsewhere: cfg.elsewhere_unseen.contains(&stmt.span()),
                    });
                }
            }
        }
        let global_frame = cfg.top_level;
        let reached = |direct_only: bool| {
            reached_after(
                cfg,
                sites
                    .iter()
                    .filter(|site| !direct_only || site.reaches_directly(global_frame))
                    .map(|site| site.block),
            )
        };
        let inside = cfg.opaque_scripts_inside.keys().copied().collect();
        let inside = UnspelledSites::of_spans(cfg, &inside);
        let scripts = (!unspelled.elsewhere && inside.is_some())
            .then(|| UnspelledSites::of_opaque_scripts(cfg))
            .flatten();
        let mut computed = unspelled.computed;
        computed.extend(inside.into_iter().flatten().map(|(site, _)| site));
        let computed = UnspelledSites::new(cfg, computed);
        let has_sites = |writes: &UnspelledSites| !writes.sites.is_empty();
        let unset_inside = if has_sites(&computed) || scripts.as_ref().is_some_and(has_sites) {
            unset_inside(cfg, registry)
        } else {
            UnsetNames::new()
        };
        Self {
            unknown: false,
            global_frame,
            after_any: reached(false),
            after_direct: reached(true),
            sites,
            diagnostic_call_sites,
            by_name,
            callee_names: cfg.callee_names,
            spelled_writes_only: by_name.writes && !unspelled.anywhere,
            unset_inside,
            scripts,
            computed,
            links: UnspelledSites::new(cfg, unspelled.through_links),
        }
    }

    /// The fact for a body nothing was read of — one over the complexity
    /// ceiling: unseen code may run anywhere in it and do anything.
    #[must_use]
    pub fn unknown() -> Self {
        Self {
            unknown: true,
            by_name: DynamicNameBarrier {
                writes: true,
                destroys: true,
                reads: true,
            },
            ..Self::default()
        }
    }

    /// The fact as `policy` reads it, in the function's own frame.
    #[must_use]
    pub const fn view(&self, policy: Policy) -> UnseenView<'_> {
        self.view_in_frame(policy, self.global_frame)
    }

    /// The fact as `policy` reads it for a body the caller knows runs in the
    /// global frame or not — the analyser's frame identity, which a body with
    /// no procedure behind it takes as the global one.
    #[must_use]
    pub const fn view_in_frame(&self, policy: Policy, global_frame: bool) -> UnseenView<'_> {
        UnseenView {
            effects: self,
            policy,
            global_frame,
            within: None,
        }
    }

    /// Every site, whichever policy counts it.
    #[must_use]
    pub fn sites(&self) -> &[UnseenSite] {
        &self.sites
    }
}

/// [`UnseenEffects`] under one [`Policy`] and frame.
#[derive(Debug, Clone, Copy)]
pub struct UnseenView<'a> {
    effects: &'a UnseenEffects,
    policy: Policy,
    global_frame: bool,
    within: Option<&'a HashSet<BlockId>>,
}

impl<'a> UnseenView<'a> {
    /// The view restricted to the sites in `blocks`.
    #[must_use]
    pub const fn within(self, blocks: &'a HashSet<BlockId>) -> Self {
        Self {
            within: Some(blocks),
            ..self
        }
    }

    fn counts(&self, site: UnseenSite) -> bool {
        (self.policy == Policy::Sound || site.reaches_directly(self.global_frame))
            && self
                .within
                .is_none_or(|blocks| blocks.contains(&site.block))
    }

    /// The sites this view counts.
    pub fn sites(self) -> impl Iterator<Item = UnseenSite> + 'a {
        self.effects
            .sites
            .iter()
            .copied()
            .filter(move |&site| self.counts(site))
    }

    /// Every site in the blocks this view is restricted to, whichever frame
    /// its code reaches: the policies differ in what such code reaches, not
    /// in where it runs.
    fn running(self) -> impl Iterator<Item = UnseenSite> + 'a {
        self.effects.sites.iter().copied().filter(move |site| {
            self.within
                .is_none_or(|blocks| blocks.contains(&site.block))
        })
    }

    /// Whether unseen code may run anywhere in the function, whichever frame
    /// it reaches.
    #[must_use]
    pub fn may_run(self) -> bool {
        self.effects.unknown || self.running().next().is_some()
    }

    /// Whether unseen code may run in one of `blocks`, whichever frame it
    /// reaches. Running alone may end a loop there: a command that names no
    /// variable of the frame can `return -code break` or raise.
    #[must_use]
    pub fn runs_in(self, blocks: &HashSet<BlockId>) -> bool {
        self.effects.unknown || self.running().any(|site| blocks.contains(&site.block))
    }

    /// Whether, on **some** path, a counted site runs before statement
    /// `index` of `block`: earlier in the block, or in a block that reaches
    /// it over at least one edge (a loop runs its own sites again). A trace
    /// the code added there fires at this point. A restriction to blocks
    /// ([`Self::within`]) narrows only the sites listed earlier in `block`;
    /// the reach from other blocks reads every counted site, the sound
    /// direction.
    #[must_use]
    pub fn ran_before_may(self, block: BlockId, index: usize) -> bool {
        self.effects.unknown
            || self.after().contains(&block)
            || self
                .sites()
                .any(|site| site.block == block && site.index < index)
    }

    /// The view less the sites `harmless` clears, for a consumer that knows
    /// what the code of some site does. Its reach is that of the sites it
    /// keeps.
    #[must_use]
    pub fn clearing(
        self,
        cfg: &CfgFunction,
        harmless: impl Fn(UnseenSite) -> bool,
    ) -> UnseenReach<'a> {
        let mut cleared = false;
        let sites: Vec<UnseenSite> = self
            .sites()
            .filter(|&site| {
                let drop = harmless(site);
                cleared |= drop;
                !drop
            })
            .collect();
        let after = if cleared || self.within.is_some() {
            Cow::Owned(reached_after(cfg, sites.iter().map(|site| site.block)))
        } else {
            Cow::Borrowed(self.after())
        };
        UnseenReach {
            unknown: self.effects.unknown,
            sites,
            after,
        }
    }

    const fn after(self) -> &'a HashSet<BlockId> {
        if matches!(self.policy, Policy::Sound) || self.global_frame {
            &self.effects.after_any
        } else {
            &self.effects.after_direct
        }
    }

    /// Whether, on **every** path, a counted site runs before statement
    /// `index` of `block` — earlier in the block, or in a block that
    /// dominates it; `index` -1 is the block's terminator. A read in the
    /// statement a marker stands ahead of is after it, as the marker for a
    /// substitution's command stands ahead of its host.
    ///
    /// Under [`Policy::Lenient`] this asks what may have bound a name, so a
    /// script whose text shows what it does in another frame is no such site:
    /// the reader asks the script.
    #[must_use]
    pub fn ran_before_must(
        self,
        ssa: &crate::ssa::SsaFunction,
        block: BlockId,
        index: i32,
    ) -> bool {
        self.effects.unknown
            || self
                .sites()
                .filter(|site| self.policy == Policy::Sound || !site.elsewhere)
                .any(|site| site_precedes(ssa, (site.block, site.index), (block, index)))
    }

    /// Whether a literal callee with an unenumerated effect has already run
    /// and could have supplied a binding in the frame this view reads.
    pub(crate) fn callee_may_write_before(
        self,
        ssa: &crate::ssa::SsaFunction,
        block: BlockId,
        index: i32,
    ) -> bool {
        self.effects
            .diagnostic_call_sites
            .iter()
            .any(|&(site, at, frame)| {
                (self.global_frame || frame == crate::cfg::DiagnosticCallFrame::Caller)
                    && self.within.is_none_or(|blocks| blocks.contains(&site))
                    && site_precedes(ssa, (site, at), (block, index))
            })
    }

    /// Whether the function itself may read a variable whose name it
    /// computes (`[set $n]`, `subst $t`, a callee's opaque caller-frame
    /// read): such a read may observe any store. A callee that reads a global
    /// its argument spells counts under [`Policy::Sound`] only: the value holds
    /// code or a qualified name in few programs.
    #[must_use]
    pub const fn may_read_by_name(self) -> bool {
        self.effects.by_name.reads
            || (matches!(self.policy, Policy::Sound) && self.effects.callee_names.reads_by_value)
    }

    /// Whether the function itself may write a variable whose name it
    /// computes (`set $n v`, a callee's caller-frame `upvar` to a computed
    /// name): such a write may define any name. A callee's caller-frame
    /// script that spells every name it writes (`uplevel 1 [list set from
    /// 1]`) counts under [`Policy::Sound`] only: another name it could write
    /// only through a command code the module cannot see installs in the
    /// caller's namespace. Under [`Policy::Lenient`] a link to a computed name
    /// counts where something writes through it.
    #[must_use]
    pub const fn may_write_by_name(self) -> bool {
        self.effects.by_name.writes
            && (matches!(self.policy, Policy::Sound)
                || !self.effects.spelled_writes_only
                || !self.effects.links.sites.is_empty())
    }

    /// [`Self::may_write_by_name`] before statement `index` of `block`, or
    /// before its terminator (-1).
    #[must_use]
    pub fn may_write_by_name_before(self, block: BlockId, index: i32) -> bool {
        if matches!(self.policy, Policy::Sound) {
            return self.may_write_by_name();
        }
        self.may_write_an_unplaced_name_before(block, index)
            || (self.placed_writes()).any(|(writes, script)| {
                let own = !script && writes.stands_at(block, index);
                own || writes.may_precede(block, index)
            })
    }

    /// [`Self::may_write_by_name_before`], less the writes of the statements that
    /// `known` names, whose text the reader has.
    pub(crate) fn may_write_by_name_beside(
        self,
        cfg: &CfgFunction,
        known: impl Fn((BlockId, usize)) -> bool,
        (block, index): (BlockId, i32),
    ) -> bool {
        self.may_write_an_unplaced_name_before(block, index)
            || self.placed_writes().any(|(writes, _)| {
                let others = writes.sites.iter().filter(|&&site| !known(site));
                UnspelledSites::new(cfg, others.copied().collect()).may_precede(block, index)
            })
    }

    /// The scripts that are run-time data and the writes of a computed name that
    /// stand at a known place, each with whether it is such a script: a read in
    /// its own statement comes before it, and an `unset` after it undoes it even
    /// where that may not run.
    fn placed_writes(self) -> impl Iterator<Item = (&'a UnspelledSites, bool)> {
        let scripts = self.effects.scripts.iter().map(|scripts| (scripts, true));
        scripts.chain([(&self.effects.computed, false)])
    }

    /// [`Self::may_write_by_name_before`] by other means than
    /// [`Self::placed_writes`].
    pub(crate) fn may_write_an_unplaced_name_before(self, block: BlockId, index: i32) -> bool {
        let effects = self.effects;
        effects.links.may_precede(block, index)
            || if matches!(self.policy, Policy::Sound) {
                self.may_write_by_name()
            } else {
                effects.scripts.is_none() && effects.by_name.writes && !effects.spelled_writes_only
            }
    }

    /// Whether one of [`Self::placed_writes`] that may write `name` stands among
    /// the statements `places` of `block`.
    pub(crate) fn writes_by_name_between(
        self,
        name: &str,
        block: BlockId,
        places: std::ops::Range<usize>,
    ) -> bool {
        self.placed_writes().any(|(writes, script)| {
            writes.sites.iter().any(|&(site, at)| {
                site == block
                    && (places.contains(&at) || (!script && at == places.end))
                    && writes.writes_at(name, (site, at))
            })
        })
    }

    /// Whether such a write may be what sets `name` for a read there. One of
    /// [`Self::placed_writes`] counts as a store of any name, where it stands; a
    /// write through a link to a computed name does wherever it may come first.
    #[must_use]
    pub(crate) fn may_supply_by_name(
        self,
        name: &str,
        (block, index): (BlockId, i32),
        code: &FunctionCode<'_>,
    ) -> bool {
        matches!(self.policy, Policy::Sound) && self.may_write_by_name()
            || self.may_write_an_unplaced_name_before(block, index)
            || self.placed_writes().any(|(writes, undone)| {
                let mut others = self.placed_writes();
                let others = others.find(|&(_, other)| other != undone);
                let others = others.map(|(others, _)| others);
                let unset = (&self.effects.unset_inside, undone);
                writes.may_supply(name, (block, index), code, others, unset)
            })
    }
}

/// Whether the statement at `site` runs before `index` of `block` on every
/// path.
pub(crate) fn site_precedes(
    ssa: &crate::ssa::SsaFunction,
    (site, at): (BlockId, usize),
    (block, index): (BlockId, i32),
) -> bool {
    if site == block {
        usize::try_from(index).map_or(true, |index| at < index)
    } else {
        crate::loops::dominates(ssa, site, block)
    }
}

/// An [`UnseenView`] less the sites a consumer cleared
/// ([`UnseenView::clearing`]).
#[derive(Debug, Clone)]
pub struct UnseenReach<'a> {
    unknown: bool,
    sites: Vec<UnseenSite>,
    after: Cow<'a, HashSet<BlockId>>,
}

impl UnseenReach<'_> {
    /// Whether a site kept may run anywhere in the function.
    #[must_use]
    pub fn may_run(&self) -> bool {
        self.unknown || !self.sites.is_empty()
    }

    /// Whether nothing was read of the body, so a site may stand anywhere.
    #[must_use]
    pub const fn is_unknown(&self) -> bool {
        self.unknown
    }

    /// The sites kept.
    #[must_use]
    pub fn sites(&self) -> &[UnseenSite] {
        &self.sites
    }

    /// [`UnseenView::ran_before_may`] over the sites kept.
    #[must_use]
    pub fn ran_before_may(&self, block: BlockId, index: usize) -> bool {
        self.unknown
            || self.after.contains(&block)
            || self
                .sites
                .iter()
                .any(|site| site.block == block && site.index < index)
    }
}

/// The blocks the blocks `from` reach over at least one edge of `cfg`.
fn reached_after(cfg: &CfgFunction, from: impl Iterator<Item = BlockId>) -> HashSet<BlockId> {
    let mut reached = HashSet::new();
    let mut work: Vec<BlockId> = from.collect();
    while let Some(block) = work.pop() {
        for next in cfg.block_successors(block) {
            if reached.insert(next) {
                work.push(next);
            }
        }
    }
    reached
}

/// Why the code the marker at `span` in `block` stands for is unseen: a file
/// it sources, the host statement's own head, or another command.
fn site_kind(block: &crate::cfg::Block, span: Span, registry: &CommandRegistry) -> UnseenKind {
    let mut hosts = block
        .statements
        .iter()
        .filter(|stmt| stmt.span() == span && stmt.synthetic_marker().is_none());
    if sources_a_file_beside(block, span, registry) {
        UnseenKind::SourcedFile
    } else if hosts.any(|stmt| HeadSpelling::of_statement(stmt, registry).is_computed()) {
        UnseenKind::Head
    } else {
        UnseenKind::Command
    }
}

/// Whether the code the marker at `span` in `block` stands for sources a file
/// ([`Traits::SOURCES_FILE`]): a statement of the block that shares the
/// marker's span — the call it follows, or the statement it stands ahead of
/// — or the condition the block's branch reads there, or a command either of
/// them runs.
fn sources_a_file_beside(
    block: &crate::cfg::Block,
    span: Span,
    registry: &CommandRegistry,
) -> bool {
    block
        .statements
        .iter()
        .filter(|stmt| stmt.span() == span && stmt.synthetic_marker().is_none())
        .any(|stmt| statement_sources_a_file(stmt, registry))
        || matches!(
            &block.terminator,
            Some(Terminator::Branch {
                condition,
                span: Some(at),
                ..
            }) if *at == span
                && expression_command_substitutions_with_replay(
                    condition, registry, None, None, None,
                )
                .all_commands()
                .any(|words| words_source_a_file(words, registry))
        )
}

/// Whether `stmt`, a command one of its `[…]` substitutions runs, or a
/// statement of a script it keeps inside itself sources a file.
pub(crate) fn statement_sources_a_file(stmt: &Statement, registry: &CommandRegistry) -> bool {
    let itself = |stmt: &Statement| {
        let direct = match stmt {
            Statement::Call {
                command,
                canonical_command,
                args,
                ..
            }
            | Statement::Barrier {
                command,
                canonical_command,
                args,
                ..
            } => {
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                registry
                    .invocation_traits(
                        canonical_command.as_deref().unwrap_or(command),
                        &words,
                        registry.own_surface_query(),
                    )
                    .contains(Traits::SOURCES_FILE)
            }
            _ => false,
        };
        direct
            || evaluated_command_substitutions(stmt, registry)
                .all_commands()
                .any(|words| words_source_a_file(words, registry))
    };
    itself(stmt)
        || nested_bodies(stmt).into_iter().any(|body| {
            let mut found = false;
            crate::ir::for_each_statement(body, &mut |inner| found |= itself(inner));
            found
        })
}

/// Whether the recovered command `words` sources a file.
fn words_source_a_file(words: &[CommandWord], registry: &CommandRegistry) -> bool {
    let Some(head) = words.first().and_then(CommandWord::literal) else {
        return false;
    };
    let spellings: Vec<&str> = words
        .iter()
        .skip(1)
        .map(|word| word.literal().unwrap_or_default())
        .collect();
    registry
        .invocation_traits(head, &spellings, registry.own_surface_query())
        .contains(Traits::SOURCES_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compilation_unit::{CompilationUnit, FunctionUnit};

    fn unit(source: &str) -> CompilationUnit {
        CompilationUnit::build_for(source, &CommandRegistry::build_default(), false)
    }

    fn procedure<'a>(cu: &'a CompilationUnit, name: &str) -> &'a FunctionUnit {
        &cu.procedures[name]
    }

    /// The `(block, index)` of the first statement of `fu` whose source
    /// starts with `text`.
    fn statement_at(cu: &CompilationUnit, fu: &FunctionUnit, text: &str) -> (BlockId, usize) {
        let mut ids: Vec<BlockId> = fu.cfg.blocks.keys().copied().collect();
        ids.sort_unstable();
        ids.into_iter()
            .find_map(|id| {
                fu.cfg.blocks[&id]
                    .statements
                    .iter()
                    .position(|stmt| {
                        let span = fu.abs_span(stmt.span());
                        stmt.synthetic_marker().is_none()
                            && cu.source[span.start() as usize..].starts_with(text)
                    })
                    .map(|index| (id, index))
            })
            .expect(text)
    }

    fn kinds(fu: &FunctionUnit, policy: Policy) -> Vec<UnseenKind> {
        fu.unseen_effects
            .view(policy)
            .sites()
            .map(|site| site.kind)
            .collect()
    }

    /// A body over the complexity ceiling was never read, so under either
    /// policy unseen code may run anywhere in it and do anything.
    #[test]
    fn an_unread_body_may_run_unseen_code_anywhere() {
        let cu = unit("proc p {} {set f 0; set f 1}\n");
        let read = procedure(&cu, "::p");
        assert!(!read.unseen_effects.view(Policy::Sound).may_run());
        let guarded = FunctionUnit::trivial_guarded("::p", read.cfg.clone());
        let (block, _) = statement_at(&cu, read, "set f 1");
        for policy in [Policy::Sound, Policy::Lenient] {
            let view = guarded.unseen_effects.view(policy);
            assert!(view.may_run(), "{policy:?}");
            assert!(view.runs_in(&HashSet::from([block])), "{policy:?}");
            assert!(view.ran_before_may(block, 0), "{policy:?}");
            assert!(view.ran_before_must(&read.ssa, block, 0), "{policy:?}");
            assert!(
                view.may_read_by_name() && view.may_write_by_name(),
                "{policy:?}"
            );
        }
    }

    /// In a procedure an unseen command reaches the frame only through
    /// `uplevel 1` / `upvar 1`, so only the sound view counts it; a sourced
    /// file runs in the frame, so both do.
    #[test]
    fn a_procedure_counts_a_command_only_under_sound() {
        let cu = unit("proc p {} {foo; set f 0}\nproc q {} {source x.tcl; set f 0}\n");
        let p = procedure(&cu, "::p");
        assert_eq!(kinds(p, Policy::Sound), [UnseenKind::Command]);
        assert!(kinds(p, Policy::Lenient).is_empty());
        let q = procedure(&cu, "::q");
        assert_eq!(kinds(q, Policy::Sound), [UnseenKind::SourcedFile]);
        assert_eq!(kinds(q, Policy::Lenient), [UnseenKind::SourcedFile]);
    }

    /// In the global frame any unseen code names a global, so both views
    /// count it, as a procedure the analyser takes as the global frame does.
    #[test]
    fn the_global_frame_counts_every_site_under_both_policies() {
        let cu = unit("foo\nset f 0\nproc p {} {foo; set f 0}\n");
        assert_eq!(kinds(&cu.top_level, Policy::Lenient), [UnseenKind::Command]);
        let p = procedure(&cu, "::p");
        assert_eq!(
            p.unseen_effects
                .view_in_frame(Policy::Lenient, true)
                .sites()
                .count(),
            1
        );
    }

    /// A computed head is the statement's own unseen head; nothing is a site
    /// where every command is one the module can see.
    #[test]
    fn a_computed_head_is_a_head_site_and_a_known_command_is_none() {
        let cu = unit("proc p {c} {$c; set f 0}\nproc q {} {puts hi; set f 0}\n");
        assert_eq!(
            kinds(procedure(&cu, "::p"), Policy::Sound),
            [UnseenKind::Head]
        );
        assert!(kinds(procedure(&cu, "::q"), Policy::Sound).is_empty());
    }

    /// A cleared site no longer reaches a store, through its block's edges or
    /// earlier in its own block; one the consumer keeps still does.
    #[test]
    fn a_cleared_site_reaches_nothing() {
        let cu = unit(
            "proc p {x} {if {$x} {foo}; set f 0}\n\
             proc q {} {foo; bar; set f 0}\n",
        );
        let p = procedure(&cu, "::p");
        let (block, index) = statement_at(&cu, p, "set f 0");
        let view = p.unseen_effects.view(Policy::Sound);
        assert!(
            view.clearing(&p.cfg, |_| false)
                .ran_before_may(block, index)
        );
        assert!(!view.clearing(&p.cfg, |_| true).ran_before_may(block, index));
        let q = procedure(&cu, "::q");
        let (block, index) = statement_at(&cu, q, "set f 0");
        let view = q.unseen_effects.view(Policy::Sound);
        let first = view.sites().next().unwrap();
        assert!(
            view.clearing(&q.cfg, |site| site == first)
                .ran_before_may(block, index)
        );
        assert!(!view.clearing(&q.cfg, |_| true).ran_before_may(block, index));
    }

    /// "May" reaches a store on some path, a loop's earlier statements
    /// included; "must" only where the site dominates.
    #[test]
    fn may_and_must_differ_on_a_branch_and_a_loop() {
        let cu = unit(
            "proc p {x} {if {$x} {foo}; set f 0}\n\
             proc q {} {foreach i {1 2} {set f 0; foo}}\n\
             proc r {} {set f 0; foo; set f 1}\n",
        );
        let p = procedure(&cu, "::p");
        let (block, index) = statement_at(&cu, p, "set f 0");
        let view = p.unseen_effects.view(Policy::Sound);
        assert!(view.ran_before_may(block, index));
        assert!(!view.ran_before_must(&p.ssa, block, i32::try_from(index).unwrap()));
        let q = procedure(&cu, "::q");
        let (block, index) = statement_at(&cu, q, "set f 0");
        assert!(
            q.unseen_effects
                .view(Policy::Sound)
                .ran_before_may(block, index)
        );
        let r = procedure(&cu, "::r");
        let view = r.unseen_effects.view(Policy::Sound);
        let (block, index) = statement_at(&cu, r, "set f 0");
        assert!(!view.ran_before_may(block, index));
        let (block, index) = statement_at(&cu, r, "set f 1");
        assert!(view.ran_before_may(block, index));
        assert!(view.ran_before_must(&r.ssa, block, i32::try_from(index).unwrap()));
        assert!(
            !r.unseen_effects
                .view(Policy::Lenient)
                .ran_before_may(block, index)
        );
    }

    /// Where unseen code runs is no policy question: in a procedure the
    /// lenient view counts no command's site, yet the command still runs, and
    /// may end a loop it runs in (`return -code break`, an error).
    #[test]
    fn running_is_the_same_under_both_policies() {
        let cu = unit("proc p {} {set i 0; while {$i < 10} {foo}}\nproc q {} {set i 0}\n");
        let p = procedure(&cu, "::p");
        let blocks: HashSet<BlockId> = p.cfg.blocks.keys().copied().collect();
        assert!(kinds(p, Policy::Lenient).is_empty());
        for policy in [Policy::Sound, Policy::Lenient] {
            let view = p.unseen_effects.view(policy);
            assert!(view.may_run(), "{policy:?}");
            assert!(view.runs_in(&blocks), "{policy:?}");
            let q = procedure(&cu, "::q");
            assert!(!q.unseen_effects.view(policy).may_run(), "{policy:?}");
        }
    }

    /// A restriction to blocks leaves out the sites outside them.
    #[test]
    fn within_restricts_the_sites() {
        let cu = unit("foo\nset f 0\n");
        let top = &cu.top_level;
        let none = HashSet::new();
        assert_eq!(top.unseen_effects.view(Policy::Lenient).sites().count(), 1);
        let view = top.unseen_effects.view(Policy::Lenient).within(&none);
        assert_eq!(view.sites().count(), 0);
        assert!(!view.runs_in(&top.cfg.blocks.keys().copied().collect()));
    }

    /// The function's own computed-name accesses, read the same under both
    /// policies.
    #[test]
    fn by_name_accesses_are_the_functions_own() {
        let cu = unit("proc w {n} {set $n 1}\nproc r {n} {puts [set $n]}\n");
        for policy in [Policy::Sound, Policy::Lenient] {
            let w = procedure(&cu, "::w").unseen_effects.view(policy);
            assert!(w.may_write_by_name() && !w.may_read_by_name());
            let r = procedure(&cu, "::r").unseen_effects.view(policy);
            assert!(r.may_read_by_name() && !r.may_write_by_name());
        }
    }

    /// A callee's caller-frame script that spells the one name it writes
    /// may write another only through a command code the module cannot see
    /// installs in the caller's namespace: a write by name under the sound
    /// policy, none under the lenient one (C214). A computed script, or a
    /// write the caller makes by name itself, is one under both.
    #[test]
    fn a_spelled_caller_frame_write_is_by_name_only_under_sound() {
        let cu = unit(
            "proc f {} {uplevel 1 [list set from 1]}\n\
             proc h {body} {uplevel 1 $body}\n\
             proc a {} {f}\nproc b {s} {h $s}\nproc c {n} {f; set $n 1}\n",
        );
        let a = &procedure(&cu, "::a").unseen_effects;
        assert!(a.view(Policy::Sound).may_write_by_name());
        assert!(!a.view(Policy::Lenient).may_write_by_name());
        for name in ["::b", "::c"] {
            for policy in [Policy::Sound, Policy::Lenient] {
                let view = procedure(&cu, name).unseen_effects.view(policy);
                assert!(view.may_write_by_name(), "{name} {policy:?}");
            }
        }
    }
}
