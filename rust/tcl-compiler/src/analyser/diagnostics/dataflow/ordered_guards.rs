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

//! Whether the guard of a conditionally run script rests on a variable the
//! script reads.
//!
//! `test t1 {} -constraints hasx -body {puts $x}` skips its body unless
//! `testConstraint hasx [info exists x]` found `x`, so a read of `x` there is
//! not proven unset however absent `x` is (#3144). The registrations are read
//! from the document, through the variables and procedures their values use.
//! A guard that says nothing about the variable leaves the read alone.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};
use tcl_lexer::{Span, TokenType};
use tcl_registry::clause_grammar::{ClauseTiming, LoopPhase};
use tcl_registry::spec::CommandSpec;
use tcl_registry::symbol_def::DefinedSymbolKind;
use tcl_registry::value_transfer::{DomainFact, Existence, FactView};
use tcl_registry::{ArgRole, CommandRegistry, Traits};
use tcl_syntax::naming::{
    bareword_resolution_candidates, element_var_name, is_dynamic_word, is_qualified,
    key_holder_and_tail, qualify,
};
use tcl_syntax::word_rules::WordValueRules;

use crate::analyser::Analyser;
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::realm::HeadVerdict;
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use crate::tcl_expr_eval::{
    ConditionReading, FoldPolicy, PlaceFact, condition_edge_facts, constant_condition,
};
use crate::var_refs::{command_subst_texts_with_config, scan_var_ref_forms_with_config};
use crate::var_scoping::{
    global_scope_alias_local_indices, is_scope_alias_call, scope_alias_local_indices,
};

/// A command that gives a word a meaning: `set n …`, `proc p …`,
/// `testConstraint c …`, `unset n`.
#[derive(Clone)]
struct Definer {
    command: Span,
    /// The [`Index::scopes`] entry of the script it is in, if not the
    /// document's own.
    scope: Option<usize>,
    role: Role,
    /// The namespace it runs in: for a procedure, the one its body does.
    namespace: Rc<str>,
    /// Where the document's own command that holds it starts.
    outer: u32,
    /// Whether it is certain to run and to replace the value.
    replaces: bool,
    /// The command of the document's own that may write what it is given.
    caller: Option<Call>,
}

/// A command word and the namespace it is resolved in.
type Call = (Rc<str>, String);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Procedure,
    /// Registers a constraint, whose value is this word.
    Constraint(Option<Span>),
    Destroyer,
    Other,
}

/// A script that is word `word` of `command`.
struct Scope {
    command: Span,
    word: usize,
    parent: Option<usize>,
    /// In the frame of a procedure's body.
    local: bool,
    /// In a procedure's body, in whatever frame.
    deferred: bool,
    /// Whether it is certain to run: the document's own, or a namespace's.
    certain: bool,
    /// The namespace its command runs in.
    namespace: Rc<str>,
    outer: u32,
}

#[derive(Default)]
struct Index {
    scopes: Vec<Scope>,
    definers: Vec<Definer>,
    constraints: FxHashMap<String, Vec<usize>>,
    /// The procedures by qualified name, and by its tail.
    procedures: FxHashMap<String, Vec<usize>>,
    procedure_tails: FxHashMap<String, Vec<usize>>,
    /// The writers and destroyers of each variable: an array element under a
    /// literal key, or a whole name.
    by_variable: FxHashMap<String, Vec<usize>>,
    /// Those of an array's elements, by the array.
    by_element: FxHashMap<String, Vec<usize>>,
    /// The variables a namespace has as its own, and from where.
    declared: FxHashMap<String, u32>,
    /// The registrations of a computed name, which may be any.
    dynamic: Vec<usize>,
}

/// The words of a command that are not evidence of what it uses.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Skip {
    /// The word it defines.
    Defined,
    /// The script the definer is in.
    Body(usize),
}

/// The variables and commands some text uses.
#[derive(Default)]
struct Uses {
    /// Qualified variable names.
    names: FxHashSet<String>,
    /// Those of `names` that a procedure's body can only mean globally.
    global: FxHashSet<String>,
    commands: FxHashSet<Call>,
    /// What a command of the document's own is given, which it uses if it
    /// reaches its caller's frame.
    passed: Vec<(Call, Rc<Uses>)>,
    shifts_frame: bool,
    /// Whether it reaches variables it does not spell.
    reaches_frame: bool,
}

impl Uses {
    fn add(&mut self, name: String, global: bool) {
        if global {
            self.global.insert(name.clone());
        }
        self.names.insert(name);
    }

    /// Drop what a procedure's body means locally.
    fn keep_global(&mut self) {
        self.names = std::mem::take(&mut self.global);
        for (_, passed) in &mut self.passed {
            if let Some(passed) = Rc::get_mut(passed) {
                passed.keep_global();
            }
        }
    }
}

/// The variable `name` spells in `namespace`, and the global one a read of it
/// falls back to where the namespace has none. An element under a computed key
/// may be any, so it is the array.
fn identities(name: &str, namespace: &str) -> (String, Option<String>) {
    let name = element_var_name(name);
    let array = base(name);
    let own = qualify(namespace, array) + &name[array.len()..];
    let global = qualify("::", array) + &name[array.len()..];
    let fallback = (global != own).then_some(global);
    (own, fallback)
}

/// The variables a definition of which defines `name` or part of it.
fn containers(name: &str) -> impl Iterator<Item = &str> {
    let array = base(name);
    std::iter::once(name).chain((array != name).then_some(array))
}

/// The variables some text rests on.
#[derive(Default)]
struct Names {
    exact: FxHashSet<String>,
    /// The arrays an element of which is in `exact`.
    arrays: FxHashSet<String>,
}

impl Names {
    /// Whether they say anything of a read that may reach one of `read`.
    fn concern(&self, read: &[String]) -> bool {
        read.iter().any(|name| {
            containers(name).any(|name| self.exact.contains(name)) || self.arrays.contains(name)
        })
    }
}

/// What a satisfied constraint says of a variable.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Says {
    Nothing,
    MayBeSet,
    Unset,
}

impl Says {
    /// Of constraints that all hold.
    fn all(says: &[Self]) -> Self {
        [Self::Unset, Self::MayBeSet]
            .into_iter()
            .find(|fact| says.contains(fact))
            .unwrap_or(Self::Nothing)
    }

    /// Of constraints one of which holds.
    fn any(says: &[Self]) -> Self {
        match says {
            [first, rest @ ..] if rest.iter().all(|says| says == first) => *first,
            _ => Self::Nothing,
        }
    }
}

/// The guards of one document's scripts, indexed on first use.
pub(super) struct Guards<'a> {
    analyser: &'a Analyser,
    registry: &'a CommandRegistry,
    index: OnceCell<Index>,
    /// The variables each definer rests on, by its place in the index.
    rests_on: RefCell<FxHashMap<usize, Rc<Names>>>,
    /// What each command uses, by its start and the word left out.
    uses: RefCell<FxHashMap<(u32, Skip), Rc<Uses>>>,
    /// Whether each command reaches its caller's frame.
    reaching: RefCell<FxHashMap<Call, bool>>,
    /// The namespace at each offset asked about.
    namespaces: RefCell<FxHashMap<u32, Rc<str>>>,
}

impl<'a> Guards<'a> {
    pub(super) fn new(analyser: &'a Analyser, registry: &'a CommandRegistry) -> Self {
        Self {
            analyser,
            registry,
            index: OnceCell::new(),
            rests_on: RefCell::default(),
            uses: RefCell::default(),
            reaching: RefCell::default(),
            namespaces: RefCell::default(),
        }
    }

    /// Whether the script `guard` admits may find `name` set because of what
    /// the guard tests, though nothing shows `name` set before it.
    pub(super) fn may_rest_on(&self, guard: Span, name: &str) -> bool {
        let text = unbraced(self.slice(guard));
        let read = self.read_at(name, guard.start());
        self.admits(text, true, &read, guard.start(), 0) == Says::MayBeSet
    }

    /// The variables a read of `name` at `at` may reach, nearest first.
    fn read_at(&self, name: &str, at: u32) -> Vec<String> {
        let namespace = self.namespace_at(at);
        let (own, fallback) = identities(name, &namespace);
        let fallback = fallback.filter(|_| !self.index().declares(base(&own), at));
        std::iter::once(own).chain(fallback).collect()
    }

    fn namespace_at(&self, at: u32) -> Rc<str> {
        let mut namespaces = self.namespaces.borrow_mut();
        Rc::clone(namespaces.entry(at).or_insert_with(|| {
            let root = &self.analyser.result.global_scope;
            crate::analyser::scope::command_resolution_namespace_at(root, at).into()
        }))
    }

    /// Record a use of the variable `spelled` in `namespace`.
    fn use_name(&self, spelled: &str, namespace: &str, at: u32, uses: &mut Uses) {
        let (own, fallback) = identities(spelled, namespace);
        if base(spelled).is_empty() || is_dynamic_word(&own) {
            return;
        }
        let global = is_qualified(base(spelled).as_bytes());
        if let Some(fallback) = fallback.filter(|_| !self.index().declares(base(&own), at)) {
            uses.add(fallback, global);
        }
        uses.add(own, global);
    }

    fn slice(&self, span: Span) -> &'a str {
        self.analyser
            .source
            .get(span.as_range())
            .unwrap_or_default()
            .trim_end_matches(|c: char| c.is_whitespace() || c == '\\')
    }

    /// What the constraint expression `text` being `holds` says of `name`.
    fn admits(&self, text: &str, holds: bool, name: &[String], at: u32, depth: u32) -> Says {
        let text = text.trim();
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) || text.is_empty() {
            return Says::Nothing;
        }
        let part = |text: &str, holds| self.admits(text, holds, name, at, depth + 1);
        if text.contains(char::is_whitespace) && text.split_whitespace().all(is_constraint_name) {
            let says: Vec<_> = text
                .split_whitespace()
                .map(|text| part(text, holds))
                .collect();
            return if holds {
                Says::all(&says)
            } else {
                Says::any(&says)
            };
        }
        for (operator, disjunction) in [("||", true), ("&&", false)] {
            let parts = split_outside_groups(text, operator);
            if parts.len() > 1 {
                let says: Vec<_> = parts.into_iter().map(|text| part(text, holds)).collect();
                return if disjunction == holds {
                    Says::any(&says)
                } else {
                    Says::all(&says)
                };
            }
        }
        if let Some(rest) = text.strip_prefix('!') {
            return part(rest, !holds);
        }
        if let Some(inner) = text
            .strip_prefix('(')
            .and_then(|text| text.strip_suffix(')'))
        {
            return part(inner, holds);
        }
        if is_constraint_name(text) {
            return self.constraint(text, holds, name, at);
        }
        let namespace = self.namespace_at(at);
        if self.proves_unset(text, holds, name, at, &namespace) == Some(true) {
            return Says::Unset;
        }
        let mut uses = Uses::default();
        self.text_uses(text, &namespace, at, 0, &mut uses);
        // `-constraints $c` is guarded by whatever constraints `c` may name.
        for variable in &uses.names.clone() {
            for word in self.constraints_in(variable) {
                if self.constraint(word, holds, name, at) == Says::MayBeSet {
                    return Says::MayBeSet;
                }
            }
        }
        let rests_on = self.closure(vec![(Rc::new(uses), u32::MAX)], None);
        if rests_on.concern(name) {
            Says::MayBeSet
        } else {
            Says::Nothing
        }
    }

    /// What `constraint` holding (or, not `holds`, failing) says of `name`,
    /// from the registrations that may be in force at `at`.
    fn constraint(&self, constraint: &str, holds: bool, name: &[String], at: u32) -> Says {
        let index = self.index();
        // A procedure runs its tests after what the document says anywhere.
        let deferred = index.definers.iter().any(|definer| {
            definer.role == Role::Procedure && definer.command.as_range().contains(&(at as usize))
        });
        let mut registrations: Vec<_> = index
            .constraints
            .get(constraint)
            .into_iter()
            .flatten()
            .chain(&index.dynamic)
            .filter_map(|&id| {
                let definer = &index.definers[id];
                match definer.role {
                    Role::Constraint(Some(value)) if deferred || definer.start() < at => {
                        Some((id, definer, self.slice(value)))
                    }
                    _ => None,
                }
            })
            .collect();
        registrations.sort_unstable_by_key(|(_, definer, _)| definer.start());
        if !deferred
            && let Some(last) = registrations
                .iter()
                .rposition(|(_, definer, _)| definer.scope.is_none())
        {
            registrations.drain(..last);
        }
        let destroyed = |after: u32| {
            !deferred
                && containers(&name[0])
                    .filter_map(|name| index.by_variable.get(name))
                    .flatten()
                    .any(|&id| {
                        let definer = &index.definers[id];
                        definer.role == Role::Destroyer
                            && definer.scope.is_none()
                            && (after..at).contains(&definer.start())
                    })
        };
        let policy = FoldPolicy::from_registry(self.registry);
        let says: Vec<_> = registrations
            .iter()
            .map(|&(id, definer, value)| {
                if destroyed(definer.start()) {
                    return Says::Nothing;
                }
                let expr = crate::parse_expr_for_profile(unbraced(value), self.registry.profile());
                match constant_condition(&expr, policy) {
                    // A constraint that never holds admits no script.
                    Some(value) if definer.scope.is_none() => {
                        return if value == holds || registrations.len() > 1 {
                            Says::Nothing
                        } else {
                            Says::MayBeSet
                        };
                    }
                    _ => {}
                }
                if self.proves_unset(value, holds, name, at, &definer.namespace) == Some(true) {
                    return Says::Unset;
                }
                let rests_on = self.definer_rests_on(id);
                if rests_on.concern(name) {
                    Says::MayBeSet
                } else {
                    Says::Nothing
                }
            })
            .collect();
        if says.contains(&Says::MayBeSet) {
            Says::MayBeSet
        } else {
            Says::any(&says)
        }
    }

    /// Whether `value`, a command or an `expr` of a condition, being `holds`
    /// proves `name` unset. `None` where it says nothing of `name`.
    fn proves_unset(
        &self,
        value: &str,
        holds: bool,
        name: &[String],
        at: u32,
        namespace: &str,
    ) -> Option<bool> {
        let config = self.analyser.lexer_config();
        let mut text = unbraced(value).to_owned();
        if let Some(script) = value
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
            && let [command] = segment_commands_with_offset_and_config(script, 0, config).as_slice()
            && let [head, body] = command.texts.as_slice()
            && self
                .registry
                .get(head)
                .is_some_and(|spec| spec.traits.contains(Traits::EXPR_CONCATENATES_ARGS))
        {
            text.clone_from(body);
        }
        let expr = crate::parse_expr_for_profile(&text, self.registry.profile());
        let trusted = |head: &str| {
            matches!(
                self.analyser.head_identities.verdict_at(head, at),
                HeadVerdict::Builtin(_)
            )
        };
        let edges = condition_edge_facts(
            &expr,
            ConditionReading {
                registry: self.registry,
                config,
                policy: FoldPolicy::from_registry(self.registry),
                trusted: &trusted,
            },
        );
        let edge = if holds { edges.on_true } else { edges.on_false };
        edge.iter().find_map(|fact| match fact {
            PlaceFact {
                place,
                fact: FactView::Domain(DomainFact::Existence(fact)),
                ..
            } if containers(&name[0]).any(|name| name == identities(place, namespace).0) => {
                Some(*fact == Existence::Unbound)
            }
            _ => None,
        })
    }

    /// The constraints a command that sets `variable` spells.
    fn constraints_in(&self, variable: &str) -> impl Iterator<Item = &'a str> {
        let index = self.index();
        let mut words = Vec::new();
        for id in index.writers(variable) {
            words.extend(
                self.slice(index.definers[id].command)
                    .split(|c: char| c.is_whitespace() || matches!(c, '{' | '}' | '"'))
                    .filter(|word| index.constraints.contains_key(*word)),
            );
        }
        words.into_iter()
    }

    /// The variables `definer`, and whatever decides whether it runs, use.
    fn definer_rests_on(&self, id: usize) -> Rc<Names> {
        if let Some(names) = self.rests_on.borrow().get(&id) {
            return Rc::clone(names);
        }
        let names = Rc::new(self.closure(Vec::new(), Some(id)));
        self.rests_on.borrow_mut().insert(id, Rc::clone(&names));
        names
    }

    /// The names of `work`, uses each made by a command of the document that
    /// starts by its offset, and of the definers they lead to.
    fn closure(&self, mut work: Vec<(Rc<Uses>, u32)>, from: Option<usize>) -> Names {
        let index = self.index();
        let mut names = Names::default();
        let mut scopes = FxHashSet::default();
        let mut seen = FxHashSet::default();
        // The latest use of each name.
        let mut latest: FxHashMap<String, u32> = FxHashMap::default();
        if let Some(id) = from {
            let at = index.runs_at(id);
            seen.insert((id, at));
            self.definer_uses(id, at, &mut scopes, &mut work);
        }
        while let Some((uses, at)) = work.pop() {
            for (call, passed) in &uses.passed {
                if self.reaches_caller(call) {
                    work.push((Rc::clone(passed), at));
                }
            }
            for call in &uses.commands {
                for id in index.called(call) {
                    if seen.insert((id, at)) {
                        self.definer_uses(id, at, &mut scopes, &mut work);
                    }
                }
            }
            for name in &uses.names {
                if latest.get(name).is_some_and(|&latest| latest >= at) {
                    continue;
                }
                latest.insert(name.clone(), at);
                for id in self.writers_before(name, at) {
                    let at = index.runs_at(id);
                    if seen.insert((id, at)) {
                        self.definer_uses(id, at, &mut scopes, &mut work);
                    }
                }
                let array = base(name);
                if array != name {
                    names.arrays.insert(array.to_owned());
                }
                names.exact.insert(name.clone());
            }
        }
        names
    }

    /// The writers whose value `name` may hold in the document's command that
    /// starts at `at`.
    fn writers_before(&self, name: &str, at: u32) -> Vec<usize> {
        let index = self.index();
        let replaced = index
            .by_variable
            .get(name)
            .into_iter()
            .flatten()
            .map(|&id| &index.definers[id])
            .filter(|definer| at != u32::MAX && definer.replaces && definer.outer < at)
            .map(Definer::start)
            .max();
        index
            .writers(name)
            .filter(|&id| {
                let definer = &index.definers[id];
                definer.outer <= at
                    && replaced.is_none_or(|replaced| replaced <= definer.start())
                    && !index.is_local(definer.scope)
                    && definer
                        .caller
                        .as_ref()
                        .is_none_or(|call| self.reaches_caller(call))
            })
            .collect()
    }

    /// Whether `call` may use a variable its caller has. One the document does
    /// not define may.
    fn reaches_caller(&self, call: &Call) -> bool {
        if let Some(&reaches) = self.reaching.borrow().get(call) {
            return reaches;
        }
        let index = self.index();
        let mut seen: FxHashSet<Call> = FxHashSet::default();
        let mut calls = vec![call.clone()];
        let mut reaches = false;
        while let Some(call) = calls.pop().filter(|_| !reaches) {
            let called = index.called(&call);
            reaches = called.is_empty();
            for id in called {
                let definer = &index.definers[id];
                let uses = self.span_uses(definer.command, Skip::Defined, true, &definer.namespace);
                reaches |= uses.reaches_frame;
                for call in &uses.commands {
                    if seen.insert(call.clone()) {
                        calls.push(call.clone());
                    }
                }
            }
        }
        self.reaching.borrow_mut().insert(call.clone(), reaches);
        reaches
    }

    /// Add to `work` what `definer` uses at `at`, and what decides whether it
    /// runs, in the scripts around it that `scopes` does not already hold.
    fn definer_uses(
        &self,
        id: usize,
        at: u32,
        scopes: &mut FxHashSet<usize>,
        work: &mut Vec<(Rc<Uses>, u32)>,
    ) {
        let index = self.index();
        let definer = &index.definers[id];
        let uses = self.span_uses(
            definer.command,
            Skip::Defined,
            definer.role == Role::Procedure || index.is_local(definer.scope),
            &definer.namespace,
        );
        work.push((uses, at));
        let mut scope = definer.scope;
        while let Some(around) = scope.filter(|&around| scopes.insert(around)) {
            let around = &index.scopes[around];
            let uses = self.span_uses(
                around.command,
                Skip::Body(around.word),
                index.is_local(around.parent),
                &around.namespace,
            );
            work.push((uses, at));
            scope = around.parent;
        }
    }

    /// What the command at `command`, less its word `skip`, uses.
    fn span_uses(&self, command: Span, skip: Skip, local: bool, namespace: &Rc<str>) -> Rc<Uses> {
        if let Some(uses) = self.uses.borrow().get(&(command.start(), skip)) {
            return Rc::clone(uses);
        }
        let config = self.analyser.lexer_config();
        let mut found = Uses::default();
        for words in segment_commands_with_offset_and_config(self.slice(command), 0, config) {
            self.command_uses(
                &words,
                Some(skip),
                namespace,
                command.start(),
                0,
                &mut found,
            );
        }
        if local && !found.shifts_frame {
            found.keep_global();
        }
        let found = Rc::new(found);
        self.uses
            .borrow_mut()
            .insert((command.start(), skip), Rc::clone(&found));
        found
    }

    fn command_uses(
        &self,
        command: &SegmentedCommand,
        skip: Option<Skip>,
        namespace: &Rc<str>,
        at: u32,
        depth: u32,
        uses: &mut Uses,
    ) {
        let Some(head) = command.texts.first() else {
            return;
        };
        let spec = self.builtin(head, at);
        let has = |bit| spec.is_some_and(|spec| spec.traits.contains(bit));
        // A definition inside another script runs nothing of its body.
        if skip.is_none() && has(Traits::DEFINES_PROCEDURE) {
            return;
        }
        if spec.is_none() {
            self.text_uses(head, namespace, at, depth, uses);
            uses.commands.insert((Rc::clone(namespace), head.clone()));
        }
        uses.shifts_frame |= has(Traits::EVALUATES_IN_SHIFTED_FRAME);
        uses.reaches_frame |= has(Traits::EVALUATES_IN_SHIFTED_FRAME);
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let bodies = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body);
        let written = self.written(head, &args);
        // What a definer writes, or a loop binds, is not what it rests on.
        let bound = |index: usize| skip.is_some() && written.contains(&(index - 1));
        for role in ArgRole::ALL.iter().filter(|role| role.names_variable()) {
            for index in self.registry.arg_indices_for_role(head, &args, *role) {
                if let Some(word) = args.get(index).filter(|_| !bound(index + 1)) {
                    self.use_name(word, namespace, at, uses);
                }
            }
        }
        // `global x`, `info vars x`.
        let links = is_scope_alias_call(self.registry, head, command.args());
        let own_only = links
            && self
                .registry
                .arg_indices_for_role(head, &args, ArgRole::VarCell)
                .is_empty();
        uses.reaches_frame |= links && !own_only;
        let globals = global_scope_alias_local_indices(self.registry, head, command.args());
        let takes_names = links
            || self
                .registry
                .call_traits(head, &args)
                .contains(Traits::CURRENT_FRAME_INTROSPECTION);
        let inner = self.inner_namespace(namespace, head, &args);
        let evaluated = self.evaluated(spec, head, &args);
        let lambdas = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::LambdaLiteral);
        let never = self.never_run(spec, head, &args);
        let mut passed = Uses::default();
        for (index, text) in command.texts.iter().enumerate().skip(1) {
            // Of an enclosing command, only the words beside its scripts decide
            // whether the script runs and over what.
            let body = bodies.contains(&(index - 1));
            match skip {
                _ if bound(index) => continue,
                Some(Skip::Defined) if spec.is_some() && written.is_empty() && index == 1 => {
                    continue;
                }
                Some(Skip::Body(word)) if index == word || body => continue,
                Some(Skip::Body(_)) => {
                    for word in text
                        .split_whitespace()
                        .filter(|word| is_constraint_name(word))
                    {
                        let uses = if spec.is_some() {
                            &mut *uses
                        } else {
                            &mut passed
                        };
                        self.use_name(word, namespace, at, uses);
                    }
                }
                _ => {}
            }
            let braced = command.argv[index].kind == TokenType::Str
                && command.single_token_word.get(index) == Some(&true);
            uses.reaches_frame |= body && is_dynamic_word(text) && !braced;
            if spec.is_none() && is_constraint_name(text) {
                self.use_name(text, namespace, at, &mut passed);
            } else if takes_names && is_constraint_name(text) {
                let global = globals.contains(&(index - 1));
                Self::link_uses(text, namespace, global, own_only, uses);
            }
            if spec.is_none() && braced {
                self.script_uses(text, namespace, at, depth + 1, &mut passed);
            } else if body {
                if !never.contains(&(index - 1)) {
                    self.script_uses(text, &inner, at, depth + 1, uses);
                }
            } else if spec.is_some() && braced && lambdas.contains(&(index - 1)) {
                self.lambda_uses(text, at, depth + 1, uses);
            } else if !braced || evaluated.contains(&(index - 1)) {
                self.text_uses(text, namespace, at, depth, uses);
            }
        }
        if spec.is_none() {
            uses.shifts_frame |= passed.shifts_frame;
            uses.reaches_frame |= passed.reaches_frame;
            let call = (Rc::clone(namespace), head.clone());
            uses.passed.push((call, Rc::new(passed)));
        }
    }

    /// Record the variable a command given the name `text` links to: the
    /// `global` one, the namespace's `own_only`, or either.
    fn link_uses(text: &str, namespace: &str, global: bool, own_only: bool, uses: &mut Uses) {
        let (own, fallback) = identities(text, namespace);
        if global {
            uses.add(fallback.unwrap_or(own), true);
            return;
        }
        if let Some(fallback) = fallback.filter(|_| !own_only) {
            uses.add(fallback, true);
        }
        uses.add(own, true);
    }

    /// The scripts of `head args` a constant condition keeps from running. One
    /// that tests existence is not constant: what it finds is in question.
    fn never_run(&self, spec: Option<&CommandSpec>, head: &str, args: &[&str]) -> Vec<usize> {
        let Some(plan) = spec
            .and_then(|_| self.registry.clause_plan(head, args))
            .filter(|plan| plan.defect.is_none())
        else {
            return Vec::new();
        };
        let policy = FoldPolicy::from_registry(self.registry);
        let mut never = Vec::new();
        let (mut selected, mut looping) = (false, None);
        for clause in &plan.clauses {
            let condition = clause
                .operand(ArgRole::Expr)
                .and_then(|index| args.get(index))
                .and_then(|text| {
                    let expr = crate::parse_expr_for_profile(text, self.registry.profile());
                    constant_condition(&expr, policy)
                });
            let runs = match clause.timing {
                ClauseTiming::Selected => !selected && condition != Some(false),
                ClauseTiming::PerIteration | ClauseTiming::LoopFixture(LoopPhase::Next) => {
                    condition.or(looping) != Some(false)
                }
                _ => true,
            };
            selected |= clause.timing == ClauseTiming::Selected && condition == Some(true);
            match clause.operand(ArgRole::Body) {
                Some(body) if !runs => never.push(body),
                None => looping = looping.or(condition),
                _ => {}
            }
        }
        never
    }

    /// The words of `head args` it evaluates though braces quote them, other
    /// than its scripts.
    fn evaluated(&self, spec: Option<&CommandSpec>, head: &str, args: &[&str]) -> Vec<usize> {
        let Some(spec) = spec else {
            return Vec::new();
        };
        if spec.traits.contains(Traits::PERFORMS_SUBSTITUTION) {
            return (0..args.len()).collect();
        }
        [ArgRole::Expr, ArgRole::CommandPrefix, ArgRole::OpaqueScript]
            .into_iter()
            .flat_map(|role| self.registry.arg_indices_for_role(head, args, role))
            .collect()
    }

    /// The words of `head args` that name what it writes.
    fn written(&self, head: &str, args: &[&str]) -> Vec<usize> {
        [ArgRole::VarWrite, ArgRole::LoopVarList]
            .into_iter()
            .flat_map(|role| self.registry.arg_indices_for_role(head, args, role))
            .collect()
    }

    /// The variables `head args` destroys or may write.
    fn defined_variables<'t>(
        &self,
        role: Role,
        known: bool,
        head: &str,
        args: &[&'t str],
    ) -> Vec<&'t str> {
        if role == Role::Destroyer {
            args.to_vec()
        } else if known {
            self.written(head, args)
                .into_iter()
                .flat_map(|index| args[index].split_whitespace())
                .collect()
        } else {
            // A command of the document's own may write any it is given.
            args.iter()
                .copied()
                .filter(|word| is_constraint_name(word))
                .collect()
        }
    }

    /// The namespace the scripts of `head args`, run in `namespace`, run in.
    fn inner_namespace(&self, namespace: &Rc<str>, head: &str, args: &[&str]) -> Rc<str> {
        let traits = self.registry.call_traits(head, args);
        if traits.contains(Traits::DEFINES_PROCEDURE)
            && let Some(name) = args.first()
        {
            return key_holder_and_tail(&qualify(namespace, name)).0.into();
        }
        self.registry
            .arg_indices_for_role(head, args, ArgRole::NamespaceName)
            .first()
            .filter(|_| traits.contains(Traits::DECLARES_NAMESPACE))
            .and_then(|&index| args.get(index))
            .map_or_else(
                || Rc::clone(namespace),
                |name| qualify(namespace, name).into(),
            )
    }

    fn script_uses(&self, script: &str, namespace: &Rc<str>, at: u32, depth: u32, uses: &mut Uses) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let config = self.analyser.lexer_config();
        for command in segment_commands_with_offset_and_config(script, 0, config) {
            self.command_uses(&command, None, namespace, at, depth, uses);
        }
    }

    /// What the anonymous procedure `text` uses.
    fn lambda_uses(&self, text: &str, at: u32, depth: u32, uses: &mut Uses) {
        let rules = WordValueRules::of_profile(self.registry.profile());
        let Ok(elements) = rules.split_list(text) else {
            return;
        };
        let [_, body, rest @ ..] = elements.as_slice() else {
            return;
        };
        let namespace = rest
            .first()
            .map_or_else(|| "::".to_owned(), |name| qualify("::", name));
        let mut found = Uses::default();
        self.script_uses(body, &Rc::from(namespace), at, depth, &mut found);
        if !found.shifts_frame {
            found.keep_global();
        }
        for name in &found.names {
            uses.add(name.clone(), true);
        }
        uses.commands.extend(found.commands);
        uses.passed.extend(found.passed);
    }

    /// What `text`, a word or an expression, uses by substituting.
    fn text_uses(&self, text: &str, namespace: &Rc<str>, at: u32, depth: u32, uses: &mut Uses) {
        let config = self.analyser.lexer_config();
        for form in scan_var_ref_forms_with_config(text, config) {
            self.use_name(&form, namespace, at, uses);
        }
        for script in command_subst_texts_with_config(text, config) {
            self.script_uses(&script, namespace, at, depth + 1, uses);
        }
    }

    fn builtin(&self, head: &str, at: u32) -> Option<&'a CommandSpec> {
        match self.analyser.head_identities.verdict_at(head, at) {
            HeadVerdict::Builtin(target) => self.registry.get(&target),
            _ => None,
        }
    }

    fn index(&self) -> &Index {
        self.index.get_or_init(|| {
            let mut index = Index::default();
            let end = u32::try_from(self.analyser.source.len()).unwrap_or(0);
            self.index_script(Span::new(0, end), None, &Rc::from("::"), 0, &mut index);
            index
        })
    }

    fn role(&self, spec: Option<&CommandSpec>, head: &str, args: &[Span], texts: &[&str]) -> Role {
        let has = |bit| spec.is_some_and(|spec| spec.traits.contains(bit));
        let constraint = spec
            .and_then(|spec| spec.defines_symbol)
            .filter(|symbol| symbol.kind == DefinedSymbolKind::Constraint);
        if let Some(symbol) = constraint {
            let value = symbol.requires_arg.map(usize::from);
            Role::Constraint(value.and_then(|value| args.get(value)).copied())
        } else if has(Traits::DEFINES_PROCEDURE) {
            Role::Procedure
        } else if has(Traits::DESTROYS_VARIABLE)
            || self
                .registry
                .call_traits(head, texts)
                .contains(super::ordered_scripts::ARRAY_REDUCTION)
        {
            Role::Destroyer
        } else {
            Role::Other
        }
    }

    /// Whether `head args` leaves nothing of what its variable held.
    fn replaces(&self, spec: Option<&CommandSpec>, head: &str, args: &[String]) -> bool {
        args.len() > 1
            && spec.is_some_and(|spec| {
                spec.assigns_variable_at.is_some()
                    && spec.subcommands.is_empty()
                    && !spec.traits.contains(Traits::READS_BEFORE_WRITE)
            })
            && global_scope_alias_local_indices(self.registry, head, args).is_empty()
    }

    /// Record the variables `head args`, at `at`, makes `namespace`'s own.
    fn declare(&self, head: &str, args: &[String], namespace: &str, at: u32, out: &mut Index) {
        let globals = global_scope_alias_local_indices(self.registry, head, args);
        let own = scope_alias_local_indices(self.registry, head, args)
            .into_iter()
            .filter(|index| !globals.contains(index))
            .map(|index| qualify(namespace, &args[index]));
        for name in own {
            out.declared.entry(name).or_insert(at);
        }
    }

    fn index_script(
        &self,
        script: Span,
        scope: Option<usize>,
        namespace: &Rc<str>,
        depth: u32,
        out: &mut Index,
    ) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let Some(text) = self.analyser.source.get(script.as_range()) else {
            return;
        };
        let config = self.analyser.lexer_config();
        for command in segment_commands_with_offset_and_config(text, script.start(), config) {
            let end = command.span.end().min(script.end());
            let words = word_spans(&command, end);
            let [head, args @ ..] = words.as_slice() else {
                continue;
            };
            let spelled = self.slice(*head);
            let spec = self.builtin(spelled, head.start());
            if spec.is_some_and(|spec| spec.ordered_caller_scripts.is_some()) {
                continue;
            }
            let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let command_span = Span::new(head.start(), end);
            let role = self.role(spec, spelled, args, &texts);
            let inner_namespace = self.inner_namespace(namespace, spelled, &texts);
            let declares_namespace = self
                .registry
                .call_traits(spelled, &texts)
                .contains(Traits::DECLARES_NAMESPACE);
            let certain = scope.is_none_or(|scope| out.scopes[scope].certain);
            if spec.is_some() && certain {
                self.declare(spelled, command.args(), namespace, head.start(), out);
            }
            let outer = scope.map_or(head.start(), |scope| out.scopes[scope].outer);
            let runs_in = if role == Role::Procedure {
                &inner_namespace
            } else {
                namespace
            };
            let definer = Definer {
                command: command_span,
                scope,
                role,
                namespace: Rc::clone(runs_in),
                outer,
                replaces: scope.is_none() && self.replaces(spec, spelled, command.args()),
                caller: spec
                    .is_none()
                    .then(|| (Rc::clone(namespace), spelled.to_owned())),
            };
            if !matches!(role, Role::Procedure | Role::Constraint(_)) {
                for word in self.defined_variables(role, spec.is_some(), spelled, &texts) {
                    out.define_variable(word, definer.clone());
                }
            } else if let Some(&word) = args.first() {
                out.define(unbraced(self.slice(word)), definer);
            }
            // A builtin that runs no word as a script holds only data.
            if spec.is_some()
                && self
                    .registry
                    .arg_indices_for_role(spelled, &texts, ArgRole::Body)
                    .is_empty()
            {
                continue;
            }
            let shifts_frame =
                spec.is_some_and(|spec| spec.traits.contains(Traits::EVALUATES_IN_SHIFTED_FRAME));
            let never = self.never_run(spec, spelled, &texts);
            for (index, &word) in words.iter().enumerate().skip(1) {
                let spelled = self.slice(word);
                if never.contains(&(index - 1)) {
                    continue;
                }
                if !spelled.starts_with('{') || !spelled.ends_with('}') || spelled.len() < 2 {
                    continue;
                }
                let start = word.start() + 1;
                let length = u32::try_from(spelled.len() - 2).unwrap_or(0);
                let inner = out.scopes.len();
                out.scopes.push(Scope {
                    command: command_span,
                    word: index,
                    parent: scope,
                    local: role == Role::Procedure || (out.is_local(scope) && !shifts_frame),
                    deferred: role == Role::Procedure || out.is_deferred(scope),
                    certain: certain && spec.is_some() && declares_namespace,
                    namespace: Rc::clone(namespace),
                    outer,
                });
                self.index_script(
                    Span::new(start, start + length),
                    Some(inner),
                    &inner_namespace,
                    depth + 1,
                    out,
                );
            }
        }
    }
}

impl Index {
    fn define(&mut self, word: &str, definer: Definer) {
        let id = self.definers.len();
        if definer.role == Role::Procedure {
            let holder = &definer.namespace;
            let name = qualify("::", word);
            let tail = key_holder_and_tail(&name).1;
            let tails = self.procedure_tails.entry(tail.to_owned()).or_default();
            tails.push(id);
            let name = qualify(holder, tail);
            self.procedures.entry(name).or_default().push(id);
        } else if word.contains(['$', '[']) {
            self.dynamic.push(id);
        } else {
            let constraints = self.constraints.entry(word.to_owned()).or_default();
            constraints.push(id);
        }
        self.definers.push(definer);
    }

    fn define_variable(&mut self, word: &str, definer: Definer) {
        let id = self.definers.len();
        let (own, fallback) = identities(word, &definer.namespace);
        if is_dynamic_word(&own) {
            return;
        }
        if definer.replaces && is_qualified(word.as_bytes()) {
            let declared = self.declared.entry(base(&own).to_owned());
            declared.or_insert(definer.start());
        }
        let fallback = fallback.filter(|_| !self.declares(base(&own), definer.start()));
        for name in std::iter::once(own).chain(fallback) {
            let array = base(&name);
            if array != name {
                let elements = self.by_element.entry(array.to_owned()).or_default();
                elements.push(id);
            }
            self.by_variable.entry(name).or_default().push(id);
        }
        self.definers.push(definer);
    }

    /// Whether a namespace has the variable `name` as its own at `at`.
    fn declares(&self, name: &str, at: u32) -> bool {
        self.declared.get(name).is_some_and(|&declared| {
            declared < at
                && !self.by_variable.get(name).into_iter().flatten().any(|&id| {
                    let definer = &self.definers[id];
                    definer.role == Role::Destroyer && definer.start() > declared
                })
        })
    }

    /// Whether `scope` is in the frame of a procedure's body.
    fn is_local(&self, scope: Option<usize>) -> bool {
        scope.is_some_and(|scope| self.scopes[scope].local)
    }

    /// Whether a procedure runs `scope`.
    fn is_deferred(&self, scope: Option<usize>) -> bool {
        scope.is_some_and(|scope| self.scopes[scope].deferred)
    }

    /// Where the document runs `definer`: at any time, for a procedure's.
    fn runs_at(&self, id: usize) -> u32 {
        let definer = &self.definers[id];
        if self.is_deferred(definer.scope) {
            u32::MAX
        } else {
            definer.outer
        }
    }

    /// The procedures `call` may run: the one it names, or where the document
    /// has none so named, any it may import.
    fn called(&self, (namespace, head): &Call) -> Vec<usize> {
        bareword_resolution_candidates(namespace, head)
            .iter()
            .find_map(|name| self.procedures.get(name))
            .or_else(|| {
                (!is_qualified(head.as_bytes()))
                    .then(|| self.procedure_tails.get(head))
                    .flatten()
            })
            .cloned()
            .unwrap_or_default()
    }

    /// The definers whose value `name` may hold.
    fn writers(&self, name: &str) -> impl Iterator<Item = usize> {
        containers(name)
            .filter_map(|name| self.by_variable.get(name))
            .chain(self.by_element.get(name))
            .flatten()
            .copied()
            .filter(|&id| self.definers[id].role == Role::Other)
    }
}

impl Definer {
    fn start(&self) -> u32 {
        self.command.start()
    }
}

/// The words of `command`, each up to the next, the last to `end`.
fn word_spans(command: &SegmentedCommand, end: u32) -> Vec<Span> {
    (0..command.argv.len())
        .map(|index| {
            let start = command.argv[index].span.start();
            let next = command.argv.get(index + 1);
            Span::new(
                start,
                next.map_or(end, |token| token.span.start()).max(start),
            )
        })
        .collect()
}

/// `text` split at each `operator` outside parentheses, brackets and braces.
fn split_outside_groups<'t>(text: &'t str, operator: &str) -> Vec<&'t str> {
    let mut parts = Vec::new();
    let (mut depth, mut from) = (0_i32, 0);
    let mut skip = 0;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ if depth == 0
                && at >= skip
                && text.as_bytes()[at..].starts_with(operator.as_bytes()) =>
            {
                parts.push(&text[from..at]);
                from = at + operator.len();
                skip = from;
            }
            _ => {}
        }
    }
    parts.push(&text[from..]);
    parts
}

/// The text a word quotes, whether or not its span takes in the closer.
fn unbraced(text: &str) -> &str {
    let (inner, closer) = match text.as_bytes().first() {
        Some(b'{') => (&text[1..], '}'),
        Some(b'"') => (&text[1..], '"'),
        _ => return text.trim(),
    };
    inner.strip_suffix(closer).unwrap_or(inner).trim()
}

/// `name` without its element index.
fn base(name: &str) -> &str {
    crate::naming::split_element_ref(name).map_or(name, |(array, _)| array)
}

fn is_constraint_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.'))
}
