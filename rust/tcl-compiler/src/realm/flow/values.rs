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
//! The values that variables may hold, for a command whose name is computed:
//! `rename $name old_$name`.

use std::rc::Rc;

use rustc_hash::FxHashMap;
use tcl_registry::frame_effect::FrameLevel;
use tcl_registry::native_lowering::{CellUpdate, NativeLowering};
use tcl_registry::value_transfer::{
    Budget, CommandSemantics, EvalAnswer, ExactValue, Existence, LiteralInputs, OperandId,
    StoreOutcome,
};
use tcl_registry::{
    ArgRole, ClausePlan, CommandBindingTransition, CommandSpec, StateTransitions, Traits,
    TransitionSubject, VariableAliasTarget, VariableCellAliasTransition,
};
use tcl_syntax::list::{join_list, split_list_in};

use super::{Scan, Walk, literal_word, static_subject};
use crate::alias::command_table_transitions;
use crate::segmenter::SegmentedCommand;

/// How many spellings of one statement are followed.
pub(super) const MAX_SPELLINGS: usize = 64;

/// The longest value that is worked out from others.
pub(super) const MAX_BUILT: usize = 4096;

/// What something may be.
#[derive(Clone, Default)]
pub(super) struct Known {
    pub(super) values: Vec<Rc<str>>,
    /// There are more than are kept.
    pub(super) more: bool,
}

impl Known {
    pub(super) fn one(value: &str) -> Self {
        Self {
            values: vec![Rc::from(value)],
            more: false,
        }
    }

    pub(super) fn add(&mut self, value: &Rc<str>) {
        if self.values.contains(value) {
            return;
        }
        if self.values.len() == MAX_SPELLINGS {
            self.more = true;
            return;
        }
        self.values.push(Rc::clone(value));
    }

    pub(super) fn join(&mut self, other: &Self) {
        self.more |= other.more;
        for value in &other.values {
            self.add(value);
        }
    }
}

/// A variable of one frame, by the frame's number.
type Cell = (usize, String);

/// The variables of one frame.
#[derive(Default)]
struct Frame {
    /// The values the text shows for each, since it was first written there.
    known: FxHashMap<String, Known>,
    /// The variables that each name made by a command such as `upvar` stands
    /// for.
    links: FxHashMap<String, Vec<Cell>>,
}

/// The variables of the active frames, those of the global one first.
pub(super) struct Variables {
    frames: Vec<Frame>,
    /// One of them may hold a script that changes a binding.
    pub(super) hold_a_change: bool,
}

impl Default for Variables {
    fn default() -> Self {
        Self {
            frames: vec![Frame::default()],
            hold_a_change: false,
        }
    }
}

impl Variables {
    /// The number of the current frame.
    pub(super) const fn current(&self) -> usize {
        self.frames.len() - 1
    }

    /// The variables that `name` may stand for in `frame`.
    fn cells(&self, frame: usize, name: &str) -> Vec<Cell> {
        if name.contains("::") {
            return vec![(0, name.trim_start_matches(':').to_owned())];
        }
        let (base, index) = name.split_at(name.find('(').unwrap_or(name.len()));
        match self.frames.get(frame).and_then(|it| it.links.get(base)) {
            Some(cells) => cells
                .iter()
                .map(|(frame, name)| (*frame, format!("{name}{index}")))
                .collect(),
            None => vec![(frame, name.to_owned())],
        }
    }

    pub(super) fn get(&self, name: &str) -> Option<Known> {
        let current = &self.frames[self.current()];
        if !name.contains("::") && current.links.is_empty() {
            return current.known.get(name).cloned();
        }
        let mut found: Option<Known> = None;
        for (frame, name) in self.cells(self.current(), name) {
            if let Some(known) = self.frames.get(frame).and_then(|it| it.known.get(&name)) {
                match &mut found {
                    Some(found) => found.join(known),
                    None => found = Some(known.clone()),
                }
            }
        }
        found
    }

    fn add(&mut self, name: &str, given: &Known) {
        for (frame, name) in self.cells(self.current(), name) {
            if let Some(frame) = self.frames.get_mut(frame) {
                frame.known.entry(name).or_default().join(given);
            }
        }
    }

    fn link(&mut self, local: &str, cells: Vec<Cell>) {
        let current = self.current();
        let links = self.frames[current]
            .links
            .entry(local.to_owned())
            .or_default();
        for cell in cells {
            if !links.contains(&cell) && cell != (current, local.to_owned()) {
                links.push(cell);
            }
        }
        if links.is_empty() {
            self.frames[current].links.remove(local);
        }
    }

    /// Everything the current frame holds, and whether there is more.
    pub(super) fn all(&self) -> (Vec<Rc<str>>, bool) {
        let current = &self.frames[self.current()];
        let linked = current
            .links
            .values()
            .flatten()
            .filter_map(|(frame, name)| self.frames.get(*frame)?.known.get(name));
        let known: Vec<&Known> = current.known.values().chain(linked).collect();
        let values = known.iter().flat_map(|known| known.values.iter().cloned());
        (values.collect(), known.iter().any(|known| known.more))
    }
}

/// What calls of a command that stores values give its variables, by the
/// command, its words and which of them are open, and then by what the variable
/// held before.
pub(super) type Stores = FxHashMap<
    (&'static str, String, Vec<bool>),
    FxHashMap<Option<Rc<str>>, Vec<(String, Rc<str>)>>,
>;

/// What a call gives each parameter.
pub(super) type Arguments = Vec<(String, Known)>;

impl Scan<'_> {
    /// Run `follow` in a frame whose variables are `arguments`.
    pub(super) fn with_arguments(&mut self, arguments: Arguments, follow: impl FnOnce(&mut Self)) {
        let known = arguments.into_iter().collect();
        let links = FxHashMap::default();
        self.variables.frames.push(Frame { known, links });
        follow(self);
        self.variables.frames.pop();
    }

    /// Run `follow` with the variables of `frame`.
    pub(super) fn with_variables_of(&mut self, frame: usize, follow: impl FnOnce(&mut Self)) {
        let frame = frame.min(self.variables.current());
        let above = self.variables.frames.split_off(frame + 1);
        follow(self);
        self.variables.frames.extend(above);
    }

    /// The namespace and the variables of the frame that `level` names.
    pub(super) fn frame_at(&self, level: FrameLevel) -> (String, usize) {
        let frame = match level {
            FrameLevel::Relative(levels) => {
                let up = self.frames.len().checked_sub(levels as usize + 1);
                up.and_then(|frame| self.frames.get(frame))
            }
            FrameLevel::Absolute(0) | FrameLevel::Dynamic => None,
            FrameLevel::Absolute(frame) => self.frames.get(frame as usize - 1),
        };
        frame.cloned().unwrap_or_else(|| ("::".to_owned(), 0))
    }

    /// Keep that `name` may hold what is `given`. A variable of a namespace
    /// has that name too.
    fn give(&mut self, name: &str, given: &Known, enclosing: &str) {
        if !self.variables.hold_a_change {
            self.variables.hold_a_change = given.values.iter().any(|value| self.rebinds_in(value));
        }
        self.variables.add(name, given);
        let in_namespace = !matches!(enclosing, "" | "::") && !name.contains("::");
        if self.variables.current() == 0 && in_namespace {
            self.variables.add(&format!("{enclosing}::{name}"), given);
        }
    }

    /// Keep what `seg` gives variables.
    pub(super) fn note_value(&mut self, seg: &SegmentedCommand, resolved: &str, enclosing: &str) {
        if !self.reads_values() || seg.texts.len() < 3 {
            return;
        }
        let Some(spec) = self.registry.get(resolved) else {
            return;
        };
        if seg.texts.len() == 3
            && spec.assigns_variable_at == Some(0)
            && spec.subcommands.is_empty()
            && !updates_a_variable(spec)
        {
            if let Some(name) = literal_word(seg, 1) {
                if let Some(given) = self.values_of(seg, 2) {
                    self.give(name, &given, enclosing);
                }
                return;
            }
            for spelling in self.spellings(seg, &[1, 2]).all {
                if !spelling.open[0] && !spelling.open[1] {
                    self.give(
                        &spelling.words[0],
                        &Known::one(&spelling.words[1]),
                        enclosing,
                    );
                }
            }
        } else if stores_values(spec) {
            self.note_stores(seg, spec, enclosing);
        }
    }

    /// Keep what a command such as `lassign` or `append` stores, which the
    /// registry works out from its words.
    fn note_stores(&mut self, seg: &SegmentedCommand, spec: &CommandSpec, enclosing: &str) {
        // How often something is added isn't followed, so what is built up past
        // the limit is open.
        let full =
            |known: Option<Known>| known.is_some_and(|known| known.values.len() == MAX_SPELLINGS);
        if updates_a_variable(spec)
            && let Some(name) = literal_word(seg, 1)
            && full(self.variables.get(name))
        {
            return;
        }
        let words: Vec<usize> = (1..seg.texts.len()).collect();
        let spellings = self.spellings(seg, &words);
        for spelling in &spellings.all {
            let args: Vec<&str> = spelling.words.iter().map(String::as_str).collect();
            let length: usize = args.iter().map(|word| word.len()).sum();
            if length > MAX_BUILT {
                continue;
            }
            let Some((semantics, roles)) =
                crate::value_transfer::resolved_literal_semantics(self.registry, spec.name, &args)
            else {
                continue;
            };
            let written = roles.iter().find(|(_, role)| *role == ArgRole::VarWrite);
            let Some(&(target, _)) = written else {
                continue;
            };
            let sub = spec.resolve_subcommand(args[0]);
            let traits = spec.traits | sub.map_or_else(Traits::empty, |sub| sub.traits);
            let updates = traits.contains(Traits::READS_BEFORE_WRITE);
            let before = self.variables.get(args[target]).filter(|_| updates);
            let more = spellings.more || before.as_ref().is_some_and(|known| known.more);
            if before
                .as_ref()
                .is_some_and(|known| known.values.len() == MAX_SPELLINGS)
            {
                continue;
            }
            let priors: Vec<Option<&Rc<str>>> = match &before {
                Some(known) => known.values.iter().map(Some).collect(),
                None => vec![None],
            };
            let mut stored: FxHashMap<String, Known> = FxHashMap::default();
            let call = (spec.name, args.join("\0"), spelling.open.clone());
            let mut known_stores = self.stores.remove(&call).unwrap_or_default();
            for prior in priors {
                let given = known_stores.entry(prior.cloned()).or_insert_with(|| {
                    let inputs = self.inputs(spec, &args, &roles, &spelling.open, (target, prior));
                    stores(semantics.semantics(), &inputs, &args)
                });
                for (name, value) in given {
                    let known = stored.entry(name.clone()).or_default();
                    known.more |= more;
                    if value.len() <= MAX_BUILT {
                        known.add(value);
                    }
                }
            }
            self.stores.insert(call, known_stores);
            for (name, mut known) in stored {
                if updates {
                    let kept = before.as_ref().map_or(0, |known| known.values.len());
                    known.values.truncate(MAX_SPELLINGS - kept);
                }
                self.give(&name, &known, enclosing);
            }
        }
    }

    /// The words of a call of `spec`, where the variable that word `target`
    /// names held `prior`.
    fn inputs<'w>(
        &self,
        spec: &'w CommandSpec,
        args: &[&'w str],
        roles: &[(usize, ArgRole)],
        open: &[bool],
        (target, prior): (usize, Option<&Rc<str>>),
    ) -> LiteralInputs<'w> {
        let sub = spec.resolve_subcommand(args[0]).map(|sub| sub.name);
        let rest = &args[usize::from(sub.is_some())..];
        let mut inputs = LiteralInputs::new(spec.name, sub, rest, self.registry.profile());
        for &(index, role) in roles {
            inputs = inputs.with_role(OperandId(index), role);
        }
        for (index, _) in open.iter().enumerate().filter(|(_, open)| **open) {
            inputs = inputs.with_unproven(OperandId(index));
        }
        match prior {
            Some(prior) => inputs.with_prior(args[target], ExactValue::from_literal(prior)),
            None => inputs.with_existence(args[target], Existence::Unbound),
        }
    }

    /// Keep which variables of other frames `seg` gives a name here.
    pub(super) fn note_links(
        &mut self,
        seg: &SegmentedCommand,
        transitions: &StateTransitions,
        enclosing: &str,
    ) {
        if !self.reads_values() || transitions.variable_aliases().next().is_none() {
            return;
        }
        let words: Vec<usize> = (1..seg.texts.len()).collect();
        for spelling in self.spellings(seg, &words).all {
            let transitions =
                command_table_transitions(self.registry, &seg.texts[0], &spelling.words);
            for alias in transitions.variable_aliases() {
                self.link(alias, enclosing);
                let value = alias.words.target + 1;
                if alias.writes_value
                    && spelling.open.get(value) == Some(&false)
                    && let Some(local) = static_subject(&alias.local)
                {
                    self.give(local, &Known::one(&spelling.words[value]), enclosing);
                }
            }
        }
    }

    fn link(&mut self, alias: &VariableCellAliasTransition, enclosing: &str) {
        let Some(local) = static_subject(&alias.local) else {
            return;
        };
        let in_namespace = |namespace: &str, name: &str| {
            let name = tcl_syntax::naming::qualify(namespace, name);
            vec![(0, name.trim_start_matches(':').to_owned())]
        };
        let cells = match &alias.target {
            VariableAliasTarget::Global { variable } => {
                static_subject(variable).map(|name| in_namespace("::", name))
            }
            // At the top the name already is that variable.
            VariableAliasTarget::CurrentNamespace { .. } if self.variables.current() == 0 => None,
            VariableAliasTarget::CurrentNamespace { variable } => {
                static_subject(variable).map(|name| in_namespace(enclosing, name))
            }
            VariableAliasTarget::Namespace {
                namespace,
                variable,
            } => static_subject(namespace)
                .zip(static_subject(variable))
                .map(|(namespace, name)| in_namespace(namespace, name)),
            VariableAliasTarget::CallerSelectedFrame { frame, variable } => frame
                .frame_level(self.registry)
                .zip(static_subject(variable))
                .map(|(level, name)| self.variables.cells(self.frame_at(level).1, name)),
        };
        if let Some(cells) = cells {
            self.variables.link(local, cells);
        }
    }

    /// Keep what the lists of a loop give its variables.
    pub(super) fn note_loop(&mut self, seg: &SegmentedCommand, plan: &ClausePlan, enclosing: &str) {
        if !self.reads_values() {
            return;
        }
        for clause in &plan.clauses {
            let (Some(names), Some(list)) = (
                clause.operand(ArgRole::LoopVarList),
                clause.operand(ArgRole::Value),
            ) else {
                continue;
            };
            let Some(Ok(names)) =
                literal_word(seg, names + 1).map(|list| split_list_in(list, self.config.escapes))
            else {
                continue;
            };
            let Some(lists) = self.values_of(seg, list + 1) else {
                continue;
            };
            let mut given: FxHashMap<&str, Known> = FxHashMap::default();
            for list in &lists.values {
                let items = split_list_in(list, self.config.escapes).unwrap_or_default();
                for (item, name) in items.iter().zip(names.iter().cycle()) {
                    given.entry(name).or_default().add(&Rc::from(&**item));
                }
            }
            for name in names.iter().filter(|_| lists.more) {
                given.entry(name).or_default().more = true;
            }
            for (name, known) in given {
                self.give(name, &known, enclosing);
            }
        }
    }

    /// Keep the parameters of the procedure `seg` defines as `body`.
    pub(super) fn note_parameters(&mut self, seg: &SegmentedCommand, body: u32) {
        if let Some(list) = literal_word(seg, 2).filter(|_| self.reads_values()) {
            let parameters = self.parameter_list(list);
            self.parameters.insert(body, parameters);
        }
    }

    pub(super) fn parameter_list(&self, list: &str) -> Vec<String> {
        let parameters = split_list_in(list, self.config.escapes).unwrap_or_default();
        parameters.iter().map(ToString::to_string).collect()
    }

    /// What the call `seg` gives the parameters of `body`.
    pub(super) fn arguments(&mut self, seg: &SegmentedCommand, body: u32) -> Arguments {
        match self.parameters.get(&body).cloned() {
            Some(parameters) => self.bind(&parameters, seg, 1),
            None => Arguments::new(),
        }
    }

    /// What the words of `seg` from `first` on give `parameters`.
    pub(super) fn bind(
        &mut self,
        parameters: &[String],
        seg: &SegmentedCommand,
        first: usize,
    ) -> Arguments {
        let mut arguments = Arguments::with_capacity(parameters.len());
        for (at, parameter) in parameters.iter().enumerate() {
            let parts = split_list_in(parameter, self.config.escapes).unwrap_or_default();
            let Some(name) = parts.first() else { continue };
            let word = first + at;
            let given = if crate::signature_scan::arity::is_variadic_formal_name(name)
                && at + 1 == parameters.len()
            {
                self.rest(seg, word)
            } else if word < seg.texts.len() {
                self.values_of(seg, word)
            } else {
                parts.get(1).map(|default| Known::one(default))
            };
            if let Some(given) = given {
                arguments.push((name.to_string(), given));
            }
        }
        arguments
    }

    /// The list of the words from `word` on.
    fn rest(&mut self, seg: &SegmentedCommand, word: usize) -> Option<Known> {
        let words: Vec<usize> = (word..seg.texts.len()).collect();
        let spellings = self.spellings(seg, &words);
        let mut known = Known {
            more: spellings.more,
            ..Known::default()
        };
        for spelling in &spellings.all {
            let list = join_list(spelling.words.iter().map(String::as_str));
            if !spelling.open.contains(&true) || self.acts(&list) {
                known.add(&Rc::from(list));
            }
        }
        (!known.values.is_empty()).then_some(known)
    }

    /// Follow `seg`, which names a command that it rebinds by a variable, once
    /// for each name the variable may hold here. Whether all of them were seen
    /// before.
    pub(super) fn computed_names(
        &mut self,
        seg: &SegmentedCommand,
        (written, namespace): (&StateTransitions, &str),
        valid: bool,
        walk: Walk<'_>,
    ) -> bool {
        if !self.reads_values() {
            return false;
        }
        // Of a definition, only the word with the name matters.
        let names: Option<Vec<Option<usize>>> = written
            .command_bindings()
            .map(|binding| match binding {
                CommandBindingTransition::Define { name, .. } => Some(match name {
                    TransitionSubject::Unknown { argument_index, .. } => Some(argument_index + 1),
                    TransitionSubject::Literal(_) => None,
                }),
                _ => None,
            })
            .collect();
        let words: Vec<usize> = match names {
            Some(names) => names.into_iter().flatten().collect(),
            None => (1..seg.texts.len()).collect(),
        };
        let spellings = self.spellings(seg, &words);
        if !spellings.varies {
            return false;
        }
        let mut repeats = !spellings.more;
        for (pass, spelling) in spellings.all.into_iter().enumerate() {
            let mut args = seg.args().to_vec();
            for (&word, text) in words.iter().zip(spelling.words) {
                args[word - 1] = text;
            }
            let transitions = command_table_transitions(self.registry, &seg.texts[0], &args);
            let written = format!("{namespace}\0{}\0{}", seg.texts[0], args.join("\0"));
            let known = !self.later.computed.insert(written);
            repeats &= known;
            let stated = self.map.stated;
            self.may_run_computed(seg, |scan| {
                for transition in transitions.command_bindings() {
                    scan.rebind(namespace, transition, valid, seg.argv[0].span.start());
                    if valid {
                        let walk = Walk {
                            placed: walk.placed && pass == 0,
                            ..walk
                        };
                        scan.track_procedure(seg, namespace, transition, walk);
                    }
                }
            });
            if known {
                self.later.repeated += self.map.stated - stated;
            }
        }
        if spellings.more {
            let patterns: Vec<(String, String)> = words
                .iter()
                .filter_map(|&word| self.around_variables(seg, word))
                .collect();
            self.give_up(seg.argv[0].span.start(), |name| {
                let name = name.trim_start_matches(':');
                let fits = |(before, after): &(String, String)| {
                    name.starts_with(before) && name.ends_with(after)
                };
                patterns.iter().any(fits)
            });
        }
        repeats
    }
}

/// The variables that a call with `args` writes, and the value of each.
fn stores(
    semantics: Option<&dyn CommandSemantics>,
    inputs: &LiteralInputs<'_>,
    args: &[&str],
) -> Vec<(String, Rc<str>)> {
    let Some(EvalAnswer::Evaluated(outcome)) =
        semantics.map(|semantics| semantics.evaluate(inputs, &mut Budget::evaluation()))
    else {
        return Vec::new();
    };
    let stores = outcome.ordered_stores.into_iter();
    stores
        .filter_map(|store| match store {
            StoreOutcome::Write { target, value } => {
                Some((args[target.0.0].to_owned(), value.bytes))
            }
            StoreOutcome::WriteElement { target, key, value } => {
                Some((format!("{}({key})", args[target.0.0]), value.bytes))
            }
            _ => None,
        })
        .filter_map(|(name, value)| Some((name, Rc::from(String::from_utf8(value).ok()?))))
        .collect()
}

/// Whether `spec` changes what a variable holds, as `append` does.
const fn updates_a_variable(spec: &CommandSpec) -> bool {
    matches!(
        spec.native_lowering,
        Some(NativeLowering::CellReadModifyWrite(_))
    )
}

/// Whether `spec` may store values that follow from its words, other than a
/// count.
fn stores_values(spec: &CommandSpec) -> bool {
    if let Some(NativeLowering::CellReadModifyWrite(update)) = spec.native_lowering {
        return update != CellUpdate::Increment;
    }
    let writes = |role: &ArgRole| *role == ArgRole::VarWrite;
    spec.arg_role_resolver_roles.iter().any(writes)
        || spec
            .subcommands
            .iter()
            .any(|sub| sub.arg_roles.iter().any(|(_, role)| writes(role)))
}
