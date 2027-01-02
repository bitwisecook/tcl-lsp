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
//! What procedures leave to each other in global and namespace variables.
//!
//! Each function's names are matched to the variables they stand for
//! (`global code`, `upvar #0 st state`, `variable code`, `::code`). The
//! interprocedural solve joins what every function stores in each, and gives
//! that to the functions that read it: where they link the name, and after each
//! call that may run another procedure (#3563).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::{ArgRole, CommandRegistry, Traits};
use tcl_syntax::naming::{ElementKey, source_element_key};

use super::{KnownProcs, TaintColour, TaintCtx, TaintLattice, ValueKey, code_words};
use crate::cell_reads::{FrameLink, global_key, namespace_cell_key};
use crate::cfg::{BlockId, Function as CfgFunction, Terminator};
use crate::compilation_unit::FunctionUnit;
use crate::ir::Statement;
use crate::ir_helpers::{
    CommandWord, EvaluatedCommandSubstitutions, statement_command_words,
    text_command_substitutions, variable_write_effects_from_commands,
};
use crate::sccp::SccpResult;
use crate::ssa::{SsaBlock, SsaFunction, SsaStatement, Symbol, Version, defs_of_with_registry};
use crate::taint_interproc::ProcTaintSummary;

/// A shared variable, or one element of it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    variable: String,
    element: Option<String>,
}

/// How the key of an element starts and ends, as far as it is spelled out.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct KeyShape {
    start: String,
    end: String,
}

impl KeyShape {
    fn of(key: &str) -> Self {
        let start = key.split(['$', '[', '\\']).next().unwrap_or_default();
        Self {
            start: start.to_owned(),
            end: key_end(key).to_owned(),
        }
    }

    /// Whether keys of both shapes may be equal.
    fn meets(&self, other: &Self) -> bool {
        let starts = self.start.starts_with(&other.start) || other.start.starts_with(&self.start);
        starts && (self.end.ends_with(&other.end) || other.end.ends_with(&self.end))
    }

    fn holds(&self, key: &str) -> bool {
        key.starts_with(&self.start) && key.ends_with(&self.end)
    }
}

/// The frame whose variables a function's plain names are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Frame {
    /// That of its namespace, in a script that runs once, such as the one the
    /// file is: what it stores itself is not there before it. The number tells
    /// it from the others.
    Once(usize),
    /// The function's own, as in a procedure.
    Local,
    /// That of the namespace it runs in: a script or a `namespace eval` body.
    Namespace,
}

/// The shared variables one function names.
pub(crate) struct SharedNames {
    places: FxHashMap<Symbol, Vec<Place>>,
    /// The statements after which a name holds what other functions stored.
    refreshing: FxHashSet<(BlockId, usize)>,
    /// The names that alone stand for one variable or one element.
    sole: FxHashSet<Symbol>,
    /// The definitions whose value another function may read.
    left: BTreeSet<(Symbol, Version)>,
    /// Those of statements that do not spell the name: what a called procedure
    /// or an unread script may have written, which mostly has stored it itself.
    inferred: BTreeSet<(Symbol, Version)>,
    /// The arrays with an element the function names.
    arrays: FxHashSet<Symbol>,
    /// The definitions of an array that only show a write to one element.
    echoes: FxHashSet<(Symbol, Version)>,
    /// The key where a definition is of an element not known: a write to
    /// `state(message,$id)` leaves `state(tls)` as it was.
    shapes: FxHashMap<(Symbol, Version), KeyShape>,
    /// The elements the function names of an array that it names in no other
    /// way: `data($id,done)` never reads what `data($id,buffer)` holds.
    named: FxHashMap<Symbol, Vec<KeyShape>>,
    /// The number of a script that runs once.
    once: Option<usize>,
}

impl SharedNames {
    /// `None` where the function names no shared variable.
    pub(crate) fn of(
        (cfg, ssa, sccp): (&CfgFunction, &SsaFunction, &SccpResult),
        registry: &CommandRegistry,
        frame: Frame,
        source: &str,
    ) -> Option<Self> {
        let places: FxHashMap<Symbol, Vec<Place>> = ssa
            .var_names()
            .iter()
            .filter_map(|name| {
                let places = places_of(name, cfg, &ssa.frame_links, frame);
                (!places.is_empty()).then_some((ssa.var_symbol(name)?, places))
            })
            .collect();
        if places.is_empty() {
            return None;
        }
        let sole = sole_names(&places, ssa);
        let mut running: FxHashSet<(BlockId, usize)> = FxHashSet::default();
        for (&id, block) in &ssa.blocks {
            for (index, stmt) in block.statements.iter().enumerate() {
                if runs_procedures(&stmt.statement, registry) {
                    running.insert((id, index));
                }
            }
        }
        let inferred = inferred_defs(ssa, registry);
        let left = left_versions((cfg, ssa, sccp), &places, &running, registry);
        let binding = ssa.frame_links.iter().filter(|link| !link.writes_value);
        let refreshing = running
            .into_iter()
            .chain(binding.map(|link| link.at))
            .collect();
        let shared_defs = |stmt: &SsaStatement| {
            let defs = stmt.defs.iter().map(|(&var, &version)| (var, version));
            defs.filter(|(var, _)| places.contains_key(var))
                .collect::<Vec<_>>()
        };
        let echoes = ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .flat_map(|stmt| {
                let defs = shared_defs(stmt);
                let spelled = if defs.is_empty() {
                    Vec::new()
                } else {
                    spelled_defs(&stmt.statement, registry)
                };
                defs.into_iter()
                    .filter(move |&(var, _)| writes_an_element(&spelled, ssa.var_name(var)))
            })
            .collect();
        let statements = ssa.blocks.values().flat_map(|block| &block.statements);
        let shapes = statements
            .flat_map(|stmt| {
                shared_defs(stmt).into_iter().filter_map(|def| {
                    let name = written_element(&stmt.statement, ssa.var_name(def.0), registry)?;
                    Some((def, KeyShape::of(key_of(name)?)))
                })
            })
            .collect();
        let arrays = places.keys().copied();
        let arrays = arrays
            .filter(|&var| is_array(ssa.var_name(var), ssa))
            .collect();
        let text = text_without_links(cfg, ssa, source);
        let named = places.keys().filter_map(|&var| {
            let shapes = named_elements(&text, ssa.var_name(var))?;
            Some((var, shapes))
        });
        let named = named.collect();
        let (inferred, left) = left.into_iter().partition(|def| inferred.contains(def));
        Some(Self {
            places,
            refreshing,
            sole,
            left,
            inferred,
            arrays,
            echoes,
            shapes,
            named,
            once: match frame {
                Frame::Once(script) => Some(script),
                Frame::Local | Frame::Namespace => None,
            },
        })
    }

    /// The variables the function names.
    pub(crate) fn variables(&self) -> impl Iterator<Item = &str> {
        let places = self.places.values().flatten();
        places.map(|place| place.variable.as_str())
    }
}

/// The definitions by statements that do not spell the name.
fn inferred_defs(ssa: &SsaFunction, registry: &CommandRegistry) -> BTreeSet<(Symbol, Version)> {
    let unspelled = |stmt: &SsaStatement| {
        // The names of a procedure's call are those the procedure writes.
        let calls = matches!(&stmt.statement, Statement::Call { command, .. }
            if registry.get(command).is_none());
        let spelled = if calls {
            Vec::new()
        } else {
            spelled_defs(&stmt.statement, registry)
        };
        let defs = stmt.defs.iter().map(|(&var, &version)| (var, version));
        let is_spelled = |&(var, _): &(Symbol, Version)| {
            let name = ssa.var_name(var);
            spelled.iter().any(|spelled| spelled == name)
        };
        defs.filter(|def| !is_spelled(def)).collect::<Vec<_>>()
    };
    let statements = ssa.blocks.values().flat_map(|block| &block.statements);
    let clobbers = ssa.value_clobbers.values().flat_map(HashMap::values);
    statements
        .flat_map(unspelled)
        .chain(clobbers.flatten().map(|(&var, &(_, fresh))| (var, fresh)))
        .collect()
}

/// The taint of everything that is stored in each shared variable.
#[derive(Default)]
pub(crate) struct SharedStores(HashMap<String, Stored>);

#[derive(Default)]
struct Stored {
    /// Of the elements with a computed key, by its shape; under `None` of the
    /// variable itself.
    whole: BTreeMap<Option<KeyShape>, TaintLattice>,
    elements: HashMap<String, TaintLattice>,
    by: Option<Writer>,
}

/// Who stores something in a shared variable.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Writer {
    /// Only this script, which runs once.
    Once(usize),
    /// Several, or a body that may run again: a procedure, a callback.
    Any,
}

impl SharedStores {
    /// Add what a function leaves, given its solved `taints`: what its own
    /// statements write, or else what they are only `inferred` to. Returns the
    /// variables whose taint has changed.
    pub(crate) fn add<S: std::hash::BuildHasher>(
        &mut self,
        names: &SharedNames,
        taints: &HashMap<ValueKey, TaintLattice, S>,
        inferred: bool,
    ) -> BTreeSet<String> {
        let mut changed = BTreeSet::new();
        for key in if inferred {
            &names.inferred
        } else {
            &names.left
        } {
            let Some(taint) = taints.get(key).filter(|taint| taint.is_tainted()) else {
                continue;
            };
            for place in &names.places[&key.0] {
                if inferred {
                    let known = self.of(place, None);
                    let shown = known.join(*taint).with(TaintColour::NOT_MISREAD);
                    if known.is_tainted() && shown == known.with(TaintColour::NOT_MISREAD) {
                        continue;
                    }
                }
                let stored = self.0.entry(place.variable.clone()).or_default();
                let slot = if let Some(element) = &place.element {
                    stored.elements.entry(element.clone()).or_default()
                } else {
                    let shape = names.shapes.get(key).cloned();
                    stored.whole.entry(shape).or_default()
                };
                let joined = slot.join(*taint);
                let is_new = joined != *slot;
                *slot = joined;
                let writer = names.once.map_or(Writer::Any, Writer::Once);
                let by = match stored.by {
                    Some(other) if other != writer => Writer::Any,
                    _ => writer,
                };
                if stored.by.replace(by) != Some(by) || is_new {
                    changed.insert(place.variable.clone());
                }
            }
        }
        changed
    }

    /// What `place` holds; of an array only the elements of the shapes `named`.
    fn of(&self, place: &Place, named: Option<&[KeyShape]>) -> TaintLattice {
        let Some(stored) = self.0.get(&place.variable) else {
            return TaintLattice::clean();
        };
        let is_named = |matches: &dyn Fn(&KeyShape) -> bool| {
            named.is_none_or(|shapes| shapes.iter().any(matches))
        };
        let mut taints: Vec<TaintLattice> = if let Some(element) = &place.element {
            stored.elements.get(element).copied().into_iter().collect()
        } else {
            let some = stored.elements.iter();
            some.filter(|(key, _)| is_named(&|shape| shape.holds(key)))
                .map(|(_, taint)| taint.with(TaintColour::NOT_MISREAD))
                .collect()
        };
        let is_known = place.element.is_none() && stored.elements.is_empty();
        let is_read = |written: &Option<KeyShape>| match (written, &place.element) {
            (None, _) => true,
            (Some(written), Some(element)) => written.holds(element),
            (Some(written), None) => is_named(&|shape| shape.meets(written)),
        };
        let whole = stored.whole.iter().filter(|(shape, _)| is_read(shape));
        taints.extend(whole.map(|(shape, taint)| {
            if is_known && shape.is_none() {
                *taint
            } else {
                taint.with(TaintColour::NOT_MISREAD)
            }
        }));
        taints
            .into_iter()
            .fold(TaintLattice::clean(), TaintLattice::join)
    }
}

/// What other functions leave in the names of one.
#[derive(Clone, Copy)]
pub(crate) struct SharedTaints<'a> {
    pub(crate) names: &'a SharedNames,
    pub(crate) stores: &'a SharedStores,
    /// Leave out of each array what its elements hold, so that a write to an
    /// element not known (`array set state $x`) shows what it stores itself.
    pub(crate) elements_apart: bool,
}

impl SharedTaints<'_> {
    pub(super) fn of(self, var: Symbol) -> TaintLattice {
        if self.elements_apart && self.is_array(var) {
            return TaintLattice::clean();
        }
        let places = self.names.places.get(&var).into_iter().flatten();
        let named = self.names.named.get(&var).map(Vec::as_slice);
        places.fold(TaintLattice::clean(), |taint, place| {
            taint.join(self.stores.of(place, named))
        })
    }

    fn is_array(self, var: Symbol) -> bool {
        let has_elements = |place: &Place| {
            let stored = self.stores.0.get(&place.variable);
            place.element.is_none() && stored.is_some_and(|stored| !stored.elements.is_empty())
        };
        self.names.arrays.contains(&var)
            || self
                .names
                .places
                .get(&var)
                .into_iter()
                .flatten()
                .any(has_elements)
    }

    /// Whether the definition is left clean, being of an array for a write to
    /// one element.
    pub(super) fn leaves_out(self, def: (Symbol, Version)) -> bool {
        self.elements_apart && self.names.echoes.contains(&def)
    }

    /// Whether the function may leave a tainted value in an element not known.
    pub(crate) fn writes_arrays<S: std::hash::BuildHasher>(
        self,
        taints: &HashMap<ValueKey, TaintLattice, S>,
    ) -> bool {
        let mut defs = self.names.left.iter().chain(&self.names.inferred);
        defs.any(|def| {
            taints.get(def).is_some_and(|taint| taint.is_tainted()) && self.is_array(def.0)
        })
    }

    /// Whether only the script itself, which runs once, taints the variable.
    pub(super) fn is_own(self, var: Symbol) -> bool {
        let mut places = self.names.places.get(&var).into_iter().flatten();
        self.names.once.is_some() && places.all(|place| !self.is_stored_elsewhere(place))
    }

    /// Whether another function, or another run of this one, stores a tainted
    /// value in the variable.
    fn is_stored_elsewhere(self, place: &Place) -> bool {
        let own = self.names.once.map(Writer::Once);
        let stored = self.stores.0.get(&place.variable);
        stored.is_some_and(|stored| stored.by != own)
    }

    /// Whether it is a scalar or an element that only the script itself taints,
    /// under this one name: a procedure that runs leaves in it what it held.
    pub(super) fn is_own_scalar(self, var: Symbol) -> bool {
        self.names.sole.contains(&var) && self.is_own(var) && !self.is_array(var)
    }

    /// The value from before the statement `index` of `block` that such a
    /// variable still has after it, where the statement may run a procedure:
    /// what the script stores later is not there yet.
    pub(super) fn keeps(
        self,
        (block, id, index): (&SsaBlock, BlockId, usize),
        var: Symbol,
    ) -> Option<ValueKey> {
        let refreshes = self.names.refreshing.contains(&(id, index));
        (refreshes && self.is_own_scalar(var))
            .then(|| (var, super::version_before(block, index, var)))
    }

    /// What the names a statement defines hold of others after it.
    pub(super) fn after(self, at: (BlockId, usize), var: Symbol) -> TaintLattice {
        if self.names.refreshing.contains(&at) {
            self.of(var)
        } else {
            TaintLattice::clean()
        }
    }

    /// The tainted names, for their values at entry.
    pub(super) fn tainted(self) -> impl Iterator<Item = (Symbol, TaintLattice)> {
        let is_there = move |place: &Place| self.is_stored_elsewhere(place);
        let names = self.names.places.iter();
        names
            .filter(move |(_, places)| places.iter().any(is_there))
            .map(|(var, _)| var)
            .map(move |&var| (var, self.of(var)))
            .filter(|(_, taint)| taint.is_tainted())
    }

    pub(crate) fn any(self) -> bool {
        let mut names = self.names.places.keys();
        names.any(|&var| self.of(var).is_tainted())
    }
}

/// The names that alone stand for one variable, or for one element of an array
/// that the function calls by one name.
fn sole_names(places: &FxHashMap<Symbol, Vec<Place>>, ssa: &SsaFunction) -> FxHashSet<Symbol> {
    let array_of = |var| ssa.var_name(var).split('(').next().unwrap_or_default();
    let mut by_variable: FxHashMap<&str, Vec<Symbol>> = FxHashMap::default();
    for (&var, places) in places {
        for place in places {
            by_variable.entry(&place.variable).or_default().push(var);
        }
    }
    let is_sole = |var: Symbol, places: &[Place]| {
        let [place] = places else {
            return false;
        };
        let names = &by_variable[&*place.variable];
        let is_same_array = || names.iter().all(|&name| array_of(name) == array_of(var));
        names.len() == 1 || (place.element.is_some() && is_same_array())
    };
    let sole = places.iter().filter(|&(&var, places)| is_sole(var, places));
    sole.map(|(&var, _)| var).collect()
}

/// The shared variables that a procedure and those it calls write, or `None`
/// where they may write one in a way that the solve does not follow.
pub(crate) fn written_shared(
    fu: &FunctionUnit,
    registry: &CommandRegistry,
    summaries: &HashMap<String, ProcTaintSummary>,
) -> Option<BTreeSet<String>> {
    let (cfg, ssa) = (&fu.cfg, &fu.ssa);
    let blocks = ssa.blocks.values();
    let defined: FxHashSet<Symbol> = blocks
        .flat_map(|block| &block.statements)
        .flat_map(|stmt| stmt.defs.keys().copied())
        .collect();
    let places = |name: &str| places_of(name, cfg, &ssa.frame_links, Frame::Local);
    let mut stores = BTreeSet::new();
    for place in defined.iter().flat_map(|&var| places(ssa.var_name(var))) {
        if place.variable.starts_with('\0') {
            return None;
        }
        stores.insert(place.variable);
    }
    if fu.complexity_guarded {
        return None;
    }
    let hidden = Hidden {
        registry,
        summaries,
        caller: &ssa.name,
        stores: &stores,
        is_shared: &|name| !places(name).is_empty(),
    };
    let is_hidden = code_words::statements(fu).any(|stmt| hidden.in_statement(stmt))
        || code_words::any_substituted(fu, registry, &|found| hidden.in_substituted(found));
    (!is_hidden).then_some(stores)
}

/// The writes of a procedure that the solve of shared variables does not
/// follow: to a computed name, or by a script it does not read.
struct Hidden<'a> {
    registry: &'a CommandRegistry,
    summaries: &'a HashMap<String, ProcTaintSummary>,
    caller: &'a str,
    stores: &'a BTreeSet<String>,
    is_shared: &'a dyn Fn(&str) -> bool,
}

impl Hidden<'_> {
    fn in_statement(&self, stmt: &Statement) -> bool {
        // The solve reads such a script.
        if crate::taint_interproc::global_script(stmt, self.registry).is_some() {
            return false;
        }
        let name = match stmt {
            Statement::AssignConst { name, .. }
            | Statement::AssignExpr { name, .. }
            | Statement::AssignValue { name, .. }
            | Statement::Incr { name, .. } => name,
            // Kept whole, as is each loop with a command in its condition.
            Statement::UpFrame { .. }
            | Statement::While { .. }
            | Statement::For { .. }
            | Statement::Foreach { .. }
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Catch { .. }
            | Statement::Try { .. } => return true,
            _ => {
                let words = statement_command_words(stmt);
                return words.is_some_and(|words| {
                    // A script that is kept, whole or for later, and names one.
                    self.in_command(&words) || self.scripts(&words).any(|word| self.names_one(word))
                });
            }
        };
        let variable = name.split('(').next().unwrap_or_default();
        variable.contains(['$', '['])
    }

    fn in_substituted(&self, found: &EvaluatedCommandSubstitutions) -> bool {
        let is_built = |words: &Vec<CommandWord>| {
            let mut scripts = self.scripts(words).filter(|word| word.substituted);
            scripts.any(|word| !self.in_value(word))
        };
        // What such a call passes does not reach the parameters.
        let stores_an_argument = |words: &[CommandWord]| {
            words.iter().skip(1).any(|word| word.substituted)
                && (self.callee(words)).is_some_and(|callee| {
                    callee
                        .stores
                        .as_ref()
                        .is_none_or(|stores| !stores.is_empty())
                })
        };
        let mut commands = found.all_commands();
        commands.any(|words| self.in_command(words) || stores_an_argument(words))
            || (found.opaque && !found.all_commands().any(is_built))
    }

    fn callee(&self, words: &[CommandWord]) -> Option<&ProcTaintSummary> {
        let known = KnownProcs::Summaries(self.summaries);
        let name = known.resolve(words.first()?.literal()?, self.caller)?;
        self.summaries.get(&name)
    }

    /// The scripts among the words of a command.
    fn scripts<'w>(&self, words: &'w [CommandWord]) -> impl Iterator<Item = &'w CommandWord> {
        let texts: Vec<&str> = words.iter().map(|word| &*word.text).collect();
        let bodies = texts.split_first().map(|(head, args)| {
            self.registry
                .arg_indices_for_role(head, args, ArgRole::Body)
        });
        let bodies = bodies.into_iter().flatten();
        bodies.filter_map(|index| words.get(index + 1))
    }

    fn in_command(&self, words: &[CommandWord]) -> bool {
        let Some((head, args)) = words.split_first() else {
            return false;
        };
        // What a computed command does is not assumed.
        let Some(name) = head.literal() else {
            return false;
        };
        if let Some(callee) = self.callee(words) {
            return callee.stores.is_none();
        }
        let (registry, literals): (_, Vec<&str>) =
            (self.registry, args.iter().map(|word| &*word.text).collect());
        if let Some(effect) = registry.frame_effect(name)
            && effect.layout == FrameArgLayout::ScriptInSelectedFrame
        {
            let (level, _) = effect.resolve_for_version(&literals, registry.runtime_version());
            let is_read = args.last().is_some_and(|word| word.braced_literal);
            if !level.is_current_frame() {
                return !(level.is_global_frame() && is_read);
            }
        }
        let written = variable_write_effects_from_commands([&words.to_vec()], registry);
        let mut scripts = self.scripts(words).peekable();
        let keeps_a_result =
            scripts.peek().is_some() && written.names.iter().any(|name| (self.is_shared)(name));
        let sources = registry.call_traits(name, &literals);
        written.opaque
            || keeps_a_result
            || sources.contains(Traits::SOURCES_FILE)
            || scripts.any(|word| self.in_value(word))
    }

    /// Whether a computed script may write one: `$script`, or a command that
    /// `list` builds and that writes by its own name.
    fn in_value(&self, word: &CommandWord) -> bool {
        if !word.substituted {
            return false;
        }
        let built = text_command_substitutions(&word.text, self.registry);
        let mut built = built.all_commands();
        let (Some(list), None) = (built.next(), built.next()) else {
            return true;
        };
        let is_list = list
            .first()
            .and_then(CommandWord::literal)
            .is_some_and(|head| {
                tcl_registry::taint::words_kept_as_elements(self.registry, head) == Some(0)
            });
        let command = &list[1..];
        !is_list
            || command.first().is_some_and(|head| !head.substituted)
                && (self.in_command(command) || command.iter().any(|word| self.names_one(word)))
    }

    fn names_one(&self, word: &CommandWord) -> bool {
        let mut stores = self.stores.iter();
        !word.substituted
            && stores.any(|name| word.text.contains(tcl_syntax::naming::key_tail(name)))
    }
}

/// Whether `callee` is known to write all that `var` stands for, so that the
/// solve of its body tells what it leaves there.
pub(super) fn is_written_by(
    callee: &ProcTaintSummary,
    var: Symbol,
    cfg: &CfgFunction,
    ctx: TaintCtx<'_>,
) -> bool {
    let own = ctx.shared.and_then(|shared| shared.names.places.get(&var));
    let places = own.map_or_else(
        || {
            let name = ctx.ssa.var_name(var);
            Cow::Owned(places_of(name, cfg, &ctx.ssa.frame_links, Frame::Local))
        },
        Cow::Borrowed,
    );
    !places.is_empty()
        && callee.stores.as_ref().is_some_and(|stores| {
            let mut places = places.iter();
            places.all(|place| stores.contains(&place.variable))
        })
}

/// The variables `name` may stand for.
fn places_of(name: &str, cfg: &CfgFunction, links: &[FrameLink], frame: Frame) -> Vec<Place> {
    let (variable, element) = match source_element_key(name) {
        Some(ElementKey::Literal { array, key }) => (array, Some(key.to_owned())),
        Some(_) => return Vec::new(),
        None => (name, None),
    };
    let namespace = cfg.variable_namespace.as_deref();
    let mut variables: Vec<String> = Vec::new();
    for link in links.iter().filter(|link| link.local == variable) {
        if let Some(key) = &link.key {
            variables.push(key.clone());
        } else {
            // A target named at run time: elements of one key are taken for one
            // variable, whichever array it is.
            variables.push(format!("\0 {variable}"));
            if element.is_some() {
                variables.push("\0".to_owned());
            }
        }
    }
    if variables.is_empty() {
        if variable.starts_with("::") {
            variables.push(namespace_cell_key("::", variable));
        } else if frame != Frame::Local {
            variables.push(match namespace {
                Some(namespace) => namespace_cell_key(namespace, variable),
                None => global_key(variable),
            });
        } else if variable.contains("::") {
            variables.push(namespace_cell_key("::", variable));
            variables.extend(namespace.map(|outer| namespace_cell_key(outer, variable)));
        }
    }
    variables.sort_unstable();
    variables.dedup();
    variables
        .into_iter()
        .map(|variable| Place {
            variable,
            element: element.clone(),
        })
        .collect()
}

/// Whether `stmt` may run a procedure.
fn runs_procedures(stmt: &Statement, registry: &CommandRegistry) -> bool {
    match stmt {
        Statement::Barrier { .. } => return true,
        Statement::Call { command, .. } if registry.get(command).is_none() => return true,
        _ => {}
    }
    let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
    names_a_procedure(&embedded, registry)
}

fn names_a_procedure(
    embedded: &crate::ir_helpers::EvaluatedCommandSubstitutions,
    registry: &CommandRegistry,
) -> bool {
    embedded.all_commands().any(|words| {
        words.first().is_some_and(|head| {
            head.literal()
                .is_none_or(|head| registry.get(head).is_none())
        })
    })
}

/// What a block does to the values that the shared names hold, in its order.
enum Step {
    /// All they hold is left behind.
    Leave,
    /// What names of more than one variable hold is.
    Rebind,
    /// The name with this index holds a version, too or instead.
    Hold(usize, Version, bool),
}

/// The steps of the blocks that run, in postorder, each block with the ones
/// that follow it.
fn steps_of(
    (cfg, ssa, sccp): (&CfgFunction, &SsaFunction, &SccpResult),
    indices: &FxHashMap<Symbol, usize>,
    running: &FxHashSet<(BlockId, usize)>,
    registry: &CommandRegistry,
) -> Vec<(BlockId, Vec<Step>, Vec<BlockId>)> {
    let binding: FxHashSet<(BlockId, usize)> = ssa
        .frame_links
        .iter()
        .filter(|link| !link.writes_value)
        .map(|link| link.at)
        .collect();
    let mut reached = FxHashSet::from_iter([cfg.entry]);
    let mut blocks = Vec::new();
    for id in cfg.reverse_postorder() {
        let (Some(block), Some(ssa_block)) = (cfg.blocks.get(&id), ssa.blocks.get(&id)) else {
            continue;
        };
        let mut steps = Vec::new();
        let clobbers = ssa.value_clobbers.get(&id);
        for (index, stmt) in ssa_block.statements.iter().enumerate() {
            if running.contains(&(id, index)) {
                steps.push(Step::Leave);
            }
            // A name that a link binds holds what is stored already, but what
            // it held stays in the variable it stood for.
            if binding.contains(&(id, index)) {
                steps.push(Step::Rebind);
            } else {
                hold(stmt, &mut steps, indices, ssa, registry);
            }
            let fresh = clobbers.and_then(|at| at.get(&index)).into_iter().flatten();
            steps.extend(fresh.filter_map(|(var, &(_, fresh))| {
                Some(Step::Hold(*indices.get(var)?, fresh, false))
            }));
        }
        let successors = cfg.block_successors(id);
        let runs_one = || {
            let Some(Terminator::Branch { condition, .. }) = &block.terminator else {
                return false;
            };
            let embedded =
                crate::ir_helpers::expression_command_substitutions(condition, registry, None);
            names_a_procedure(&embedded, registry)
        };
        if successors.is_empty() || runs_one() {
            steps.push(Step::Leave);
        }
        let runs = successors.into_iter();
        let runs: Vec<BlockId> = runs
            .filter(|next| sccp.executable_blocks.contains(next))
            .collect();
        blocks.push((id, steps, runs));
    }
    let nexts: FxHashMap<BlockId, &[BlockId]> = blocks
        .iter()
        .map(|(id, _, next)| (*id, next.as_slice()))
        .collect();
    let mut queue = vec![cfg.entry];
    while let Some(id) = queue.pop() {
        for &next in nexts.get(&id).copied().into_iter().flatten() {
            if reached.insert(next) {
                queue.push(next);
            }
        }
    }
    blocks.retain(|(id, _, _)| reached.contains(id));
    blocks.reverse();
    blocks
}

/// The definitions of the shared names that hold where the function ends, or
/// where it may run another. Found from there backwards, by the names whose
/// value is still to be left: the versions that reach a place are many more.
fn left_versions(
    function: (&CfgFunction, &SsaFunction, &SccpResult),
    places: &FxHashMap<Symbol, Vec<Place>>,
    running: &FxHashSet<(BlockId, usize)>,
    registry: &CommandRegistry,
) -> BTreeSet<(Symbol, Version)> {
    let names: Vec<Symbol> = places.keys().copied().collect();
    let indices = names.iter().enumerate().map(|(index, &var)| (var, index));
    let blocks = steps_of(function, &indices.collect(), running, registry);
    let mut rebound = vec![0_u64; names.len().div_ceil(64)];
    for (index, var) in names.iter().enumerate() {
        rebound[index / 64] |= u64::from(places[var].len() > 1) << (index % 64);
    }
    let mut left = BTreeSet::new();
    let mut entered: FxHashMap<BlockId, Vec<u64>> = FxHashMap::default();
    let mut changed = true;
    while std::mem::take(&mut changed) {
        for (id, steps, successors) in &blocks {
            let mut wanted = vec![0; rebound.len()];
            for next in successors.iter().filter_map(|next| entered.get(next)) {
                add(&mut wanted, next);
            }
            for step in steps.iter().rev() {
                match *step {
                    Step::Leave => wanted.fill(u64::MAX),
                    Step::Rebind => add(&mut wanted, &rebound),
                    Step::Hold(index, version, replaces) => {
                        let bit = 1 << (index % 64);
                        if wanted[index / 64] & bit != 0 {
                            left.insert((names[index], version));
                        }
                        if replaces {
                            wanted[index / 64] &= !bit;
                        }
                    }
                }
            }
            if entered.get(id) != Some(&wanted) {
                entered.insert(*id, wanted);
                changed = true;
            }
        }
    }
    left
}

fn add(names: &mut [u64], more: &[u64]) {
    for (names, more) in names.iter_mut().zip(more) {
        *names |= more;
    }
}

/// Add what `stmt` puts in the shared names. A definition replaces the others
/// only where the statement spells the name; an array is no more than its
/// elements where the statement writes one of those.
fn hold(
    stmt: &SsaStatement,
    steps: &mut Vec<Step>,
    indices: &FxHashMap<Symbol, usize>,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
) {
    if !stmt.defs.keys().any(|var| indices.contains_key(var)) {
        return;
    }
    let spelled = spelled_defs(&stmt.statement, registry);
    for (&var, &version) in &stmt.defs {
        let Some(&index) = indices.get(&var) else {
            continue;
        };
        let name = ssa.var_name(var);
        let is_spelled = spelled.iter().any(|spelled| spelled == name);
        if writes_an_element(&spelled, name) {
            continue;
        }
        let replaces = is_spelled && !stmt.may_defs.contains(&var) && !is_array(name, ssa);
        steps.push(Step::Hold(index, version, replaces));
    }
}

/// The source text the function's statements stand in, bar those that only
/// link a name.
fn text_without_links(cfg: &CfgFunction, ssa: &SsaFunction, source: &str) -> String {
    let mut from = usize::MAX;
    let mut to = 0;
    let mut links = Vec::new();
    for (&id, block) in &cfg.blocks {
        let statements = block.statements.iter().map(Statement::span);
        let end = block.terminator.as_ref().and_then(Terminator::span);
        for span in statements.chain(end) {
            from = from.min(span.start() as usize);
            to = to.max(span.end() as usize);
        }
        let here = ssa.frame_links.iter().filter(|link| link.at.0 == id);
        links.extend(here.filter(|link| !link.writes_value).filter_map(|link| {
            let span = block.statements.get(link.at.1)?.span();
            Some(span.start() as usize..span.end() as usize)
        }));
    }
    links.sort_unstable_by_key(|link| link.start);
    let mut text = String::new();
    for link in links {
        if link.start >= from {
            text.push_str(source.get(from..link.start).unwrap_or_default());
            text.push('\n');
            from = link.end;
        }
    }
    text.push_str(source.get(from..to).unwrap_or_default());
    text
}

/// The shapes of the keys that `text` names elements of `array` with, or
/// `None` where it also names the array itself.
fn named_elements(text: &str, array: &str) -> Option<Vec<KeyShape>> {
    if array.contains('(') {
        return None;
    }
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    let mut shapes = Vec::new();
    for (at, _) in text.match_indices(array) {
        let rest = &text[at + array.len()..];
        if text[..at].ends_with(is_part) || rest.starts_with(is_part) {
            continue;
        }
        let key = rest.strip_prefix('(')?;
        let mut depth = 0_u32;
        let end = key.find(|c: char| {
            match c {
                '(' => depth += 1,
                ')' if depth == 0 => return true,
                ')' => depth -= 1,
                _ => {}
            }
            false
        })?;
        shapes.push(KeyShape::of(&key[..end]));
    }
    (!shapes.is_empty()).then_some(shapes)
}

/// The key in the name of an element.
fn key_of(name: &str) -> Option<&str> {
    let (_, key) = name.split_once('(')?;
    Some(key.strip_suffix(')').unwrap_or(key))
}

/// The text that ends a key, after the last part of it that is computed.
fn key_end(key: &str) -> &str {
    let after_script = key.rfind([']', '\\']).map_or(0, |at| at + 1);
    let Some(dollar) = key.rfind('$').filter(|&at| at >= after_script) else {
        return &key[after_script..];
    };
    let name = &key[dollar + 1..];
    if name.starts_with('{') {
        return name.split_once('}').map_or("", |(_, end)| end);
    }
    name.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_' || c == ':')
}

/// Whether `spelled` is an element with a computed key (`data($token,stream)`)
/// and the array has its taint only from writes to elements whose keys end
/// differently (`data($token,buffer)`).
pub(super) fn holds_other_elements(
    spelled: &str,
    array: Symbol,
    (ssa, registry): (&SsaFunction, &CommandRegistry),
    is_tainted: impl Fn(&(Symbol, Version)) -> bool,
) -> bool {
    // An element the function has a name of its own for is no other.
    if ssa.var_name(array).contains('(') {
        return false;
    }
    let Some(end) = key_of(spelled).map(key_end) else {
        return false;
    };
    if end.is_empty() || is_tainted(&(array, 0)) {
        return false;
    }
    let name = ssa.var_name(array);
    let statements = ssa.blocks.values().flat_map(|block| &block.statements);
    let mut writes = statements.filter(|stmt| {
        let version = stmt.defs.get(&array);
        version.is_some_and(|&version| is_tainted(&(array, version)))
    });
    writes.all(|stmt| {
        written_element(&stmt.statement, name, registry)
            .and_then(key_of)
            .map(key_end)
            .is_some_and(|other| !other.ends_with(end) && !end.ends_with(other))
    })
}

/// Whether the names `one` and `other` of elements of an array may be of one.
pub(super) fn may_be_one_element(one: &str, other: &str) -> bool {
    match (key_of(one), key_of(other)) {
        (Some(one), Some(other)) => KeyShape::of(one).meets(&KeyShape::of(other)),
        _ => true,
    }
}

/// The one element of `array` that `stmt` writes, as it spells that.
pub(super) fn written_element<'a>(
    stmt: &'a Statement,
    array: &str,
    registry: &CommandRegistry,
) -> Option<&'a str> {
    let names: Vec<&str> = match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::Incr { name, .. } => vec![name],
        Statement::Call { command, args, .. } => {
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            registry
                .arg_indices_for_role(command, &words, ArgRole::VarWrite)
                .into_iter()
                .filter_map(|index| words.get(index).copied())
                .collect()
        }
        _ => return None,
    };
    let &[name] = names.as_slice() else {
        return None;
    };
    name.strip_prefix(array)?.starts_with('(').then_some(name)
}

/// The names `stmt` spells for what it writes. A call lists the array for an
/// element (`append state(a) $x`), whose key its words tell.
fn spelled_defs(stmt: &Statement, registry: &CommandRegistry) -> Vec<String> {
    let mut defs = defs_of_with_registry(stmt, Some(registry));
    let Statement::Call { command, args, .. } = stmt else {
        return defs;
    };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let written = registry.arg_indices_for_role(command, &words, ArgRole::VarWrite);
    let mut elements: BTreeSet<&str> = BTreeSet::new();
    let mut arrays: BTreeSet<&str> = BTreeSet::new();
    let mut others: BTreeSet<&str> = BTreeSet::new();
    for word in written.into_iter().filter_map(|index| words.get(index)) {
        if let Some(ElementKey::Literal { array, .. }) = source_element_key(word) {
            elements.insert(word);
            arrays.insert(array);
        } else {
            others.insert(word.split('(').next().unwrap_or(word));
        }
    }
    defs.retain(|name| !arrays.contains(name.as_str()) || others.contains(name.as_str()));
    defs.extend(elements.into_iter().map(str::to_owned));
    defs
}

/// Whether a statement that spells the names `spelled` writes an element of
/// `array`, and not the array itself.
fn writes_an_element(spelled: &[String], array: &str) -> bool {
    let is_element = |name: &String| {
        matches!(source_element_key(name),
            Some(ElementKey::Literal { array: written, .. }) if written == array)
    };
    !spelled.iter().any(|name| name == array) && spelled.iter().any(is_element)
}

fn is_array(name: &str, ssa: &SsaFunction) -> bool {
    ssa.var_names().iter().any(|other| {
        other
            .strip_prefix(name)
            .is_some_and(|rest| rest.starts_with('('))
    })
}
