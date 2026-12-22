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
use tcl_registry::spec::CommandSpec;
use tcl_registry::symbol_def::DefinedSymbolKind;
use tcl_registry::value_transfer::{DomainFact, Existence, FactView};
use tcl_registry::{ArgRole, CommandRegistry, Traits};
use tcl_syntax::naming::{
    element_var_name, is_dynamic_word, is_qualified, key_holder_and_tail, qualify,
};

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
}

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
    /// A procedure's body, or a script inside one.
    local: bool,
    /// The namespace its command runs in.
    namespace: Rc<str>,
}

#[derive(Default)]
struct Index {
    scopes: Vec<Scope>,
    definers: Vec<Definer>,
    /// The constraints and procedures, by the word that names them.
    by_word: FxHashMap<String, Vec<usize>>,
    /// The writers and destroyers of each variable: an array element under a
    /// literal key, or a whole name.
    by_variable: FxHashMap<String, Vec<usize>>,
    /// Those of an array's elements, by the array.
    by_element: FxHashMap<String, Vec<usize>>,
    /// The variables a namespace declares its own.
    declared: FxHashSet<String>,
    /// The definers of a word that substitutes, which may be any word.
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
    commands: FxHashSet<String>,
    shifts_frame: bool,
}

impl Uses {
    fn add(&mut self, name: String, global: bool) {
        if global {
            self.global.insert(name.clone());
        }
        self.names.insert(name);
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
        let fallback = fallback.filter(|_| !self.index().declared.contains(base(&own)));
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
    fn use_name(&self, spelled: &str, namespace: &str, uses: &mut Uses) {
        let (own, fallback) = identities(spelled, namespace);
        if base(spelled).is_empty() || is_dynamic_word(&own) {
            return;
        }
        let global = is_qualified(base(spelled).as_bytes());
        if let Some(fallback) = fallback.filter(|_| !self.index().declared.contains(base(&own))) {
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
        let rests_on = self.closure(uses, None);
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
            .by_word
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
                    .filter(|word| {
                        index.by_word.get(*word).is_some_and(|ids| {
                            ids.iter()
                                .any(|&id| matches!(index.definers[id].role, Role::Constraint(_)))
                        })
                    }),
            );
        }
        words.into_iter()
    }

    /// The variables `definer`, and whatever decides whether it runs, use.
    fn definer_rests_on(&self, id: usize) -> Rc<Names> {
        if let Some(names) = self.rests_on.borrow().get(&id) {
            return Rc::clone(names);
        }
        let names = Rc::new(self.closure(Uses::default(), Some(id)));
        self.rests_on.borrow_mut().insert(id, Rc::clone(&names));
        names
    }

    /// The names of `uses` and of the definers they lead to.
    fn closure(&self, mut uses: Uses, from: Option<usize>) -> Names {
        let index = self.index();
        let mut names = Names::default();
        let mut scopes = FxHashSet::default();
        let mut seen: FxHashSet<usize> = from.into_iter().collect();
        if let Some(id) = from {
            self.definer_uses(id, &mut scopes, &mut uses);
        }
        loop {
            let mut next = Vec::new();
            for command in uses.commands.drain() {
                let defining = |word: &str| index.by_word.get(word).into_iter().flatten().copied();
                let tail = command.rsplit("::").next().unwrap_or(&command);
                next.extend(
                    defining(&command)
                        .chain(defining(tail))
                        .filter(|&id| index.definers[id].role == Role::Procedure),
                );
            }
            for name in uses.names.drain() {
                if names.exact.contains(&name) {
                    continue;
                }
                next.extend(index.writers(&name).filter(|&id| {
                    let scope = index.definers[id].scope;
                    !scope.is_some_and(|scope| index.scopes[scope].local)
                }));
                let array = base(&name);
                if array != name {
                    names.arrays.insert(array.to_owned());
                }
                names.exact.insert(name);
            }
            next.retain(|&id| seen.insert(id));
            if next.is_empty() {
                return names;
            }
            for id in next {
                self.definer_uses(id, &mut scopes, &mut uses);
            }
        }
    }

    /// Add to `uses` what `definer` uses, and what decides whether it runs, in
    /// the scripts around it that `scopes` does not already hold.
    fn definer_uses(&self, id: usize, scopes: &mut FxHashSet<usize>, uses: &mut Uses) {
        let index = self.index();
        let definer = &index.definers[id];
        let local = |scope: Option<usize>| scope.is_some_and(|scope| index.scopes[scope].local);
        let mut add = |found: &Uses| {
            uses.names.extend(found.names.iter().cloned());
            uses.commands.extend(found.commands.iter().cloned());
        };
        add(&self.span_uses(
            definer.command,
            Skip::Defined,
            definer.role == Role::Procedure || local(definer.scope),
            &definer.namespace,
        ));
        let mut scope = definer.scope;
        while let Some(at) = scope.filter(|&at| scopes.insert(at)) {
            let around = &index.scopes[at];
            add(&self.span_uses(
                around.command,
                Skip::Body(around.word),
                local(around.parent),
                &around.namespace,
            ));
            scope = around.parent;
        }
    }

    /// What the command at `command`, less its word `skip`, uses.
    fn span_uses(&self, command: Span, skip: Skip, local: bool, namespace: &str) -> Rc<Uses> {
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
            found.names = std::mem::take(&mut found.global);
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
        namespace: &str,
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
            uses.commands.insert(unrooted(head).to_owned());
        }
        uses.shifts_frame |= has(Traits::EVALUATES_IN_SHIFTED_FRAME);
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
                    self.use_name(word, namespace, uses);
                }
            }
        }
        // `global x`, `info vars x`.
        let own_only = is_scope_alias_call(self.registry, head, command.args())
            && self
                .registry
                .arg_indices_for_role(head, &args, ArgRole::VarCell)
                .is_empty();
        let globals = global_scope_alias_local_indices(self.registry, head, command.args());
        let takes_names = is_scope_alias_call(self.registry, head, command.args())
            || self
                .registry
                .call_traits(head, &args)
                .contains(Traits::CURRENT_FRAME_INTROSPECTION);
        let inner = self.inner_namespace(namespace, head, &args);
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
                        self.use_name(word, namespace, uses);
                    }
                }
                _ => {}
            }
            let braced = command.argv[index].kind == TokenType::Str
                && command.single_token_word.get(index) == Some(&true);
            // A command of the document's own may take a variable's name.
            if (spec.is_none() || takes_names) && is_constraint_name(text) {
                let (own, global) = identities(text, namespace);
                let linked = spec.is_some();
                if globals.contains(&(index - 1)) {
                    uses.add(global.unwrap_or(own), linked);
                } else {
                    // `variable x` names only the namespace's own `x`.
                    if let Some(global) = global.filter(|_| !own_only) {
                        uses.add(global, linked);
                    }
                    uses.add(own, linked);
                }
            }
            if body || (spec.is_none() && braced) {
                self.script_uses(text, &inner, at, depth + 1, uses);
            } else {
                self.text_uses(text, namespace, at, depth, uses);
            }
        }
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
    fn inner_namespace(&self, namespace: &str, head: &str, args: &[&str]) -> String {
        let traits = self.registry.call_traits(head, args);
        if traits.contains(Traits::DEFINES_PROCEDURE)
            && let Some(name) = args.first()
        {
            return key_holder_and_tail(&qualify(namespace, name)).0.to_owned();
        }
        self.registry
            .arg_indices_for_role(head, args, ArgRole::NamespaceName)
            .first()
            .filter(|_| traits.contains(Traits::DECLARES_NAMESPACE))
            .and_then(|&index| args.get(index))
            .map_or_else(|| namespace.to_owned(), |name| qualify(namespace, name))
    }

    fn script_uses(&self, script: &str, namespace: &str, at: u32, depth: u32, uses: &mut Uses) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        let config = self.analyser.lexer_config();
        for command in segment_commands_with_offset_and_config(script, 0, config) {
            self.command_uses(&command, None, namespace, at, depth, uses);
        }
    }

    /// What `text`, a word or an expression, uses by substituting.
    fn text_uses(&self, text: &str, namespace: &str, at: u32, depth: u32, uses: &mut Uses) {
        let config = self.analyser.lexer_config();
        for form in scan_var_ref_forms_with_config(text, config) {
            self.use_name(&form, namespace, uses);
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

    /// Record the variables `head args` makes `namespace`'s own.
    fn declare(&self, head: &str, args: &[String], namespace: &str, out: &mut Index) {
        let globals = global_scope_alias_local_indices(self.registry, head, args);
        let own = scope_alias_local_indices(self.registry, head, args)
            .into_iter()
            .filter(|index| !globals.contains(index))
            .map(|index| qualify(namespace, &args[index]));
        out.declared.extend(own);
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
            let words: Vec<Span> = (0..command.argv.len())
                .map(|index| {
                    let start = command.argv[index].span.start();
                    let next = command.argv.get(index + 1);
                    Span::new(
                        start,
                        next.map_or(end, |token| token.span.start()).max(start),
                    )
                })
                .collect();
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
            let inner_namespace = if *inner_namespace == **namespace {
                Rc::clone(namespace)
            } else {
                Rc::from(inner_namespace)
            };
            if spec.is_some() && !scope.is_some_and(|scope| out.scopes[scope].local) {
                self.declare(spelled, command.args(), namespace, out);
            }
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
            };
            match role {
                Role::Procedure | Role::Constraint(_) => {
                    if let Some(&word) = args.first() {
                        out.define(unbraced(self.slice(word)), definer);
                    }
                }
                _ => {
                    for word in self.defined_variables(role, spec.is_some(), spelled, &texts) {
                        out.define_variable(word, definer.clone());
                    }
                }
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
            for (index, &word) in words.iter().enumerate().skip(1) {
                let spelled = self.slice(word);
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
                    local: role == Role::Procedure
                        || scope.is_some_and(|scope| out.scopes[scope].local),
                    namespace: Rc::clone(namespace),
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
        if word.contains(['$', '[']) {
            self.dynamic.push(id);
        } else {
            let word = unrooted(word).to_owned();
            self.by_word.entry(word).or_default().push(id);
        }
        self.definers.push(definer);
    }

    fn define_variable(&mut self, word: &str, definer: Definer) {
        let id = self.definers.len();
        let (own, fallback) = identities(word, &definer.namespace);
        if is_dynamic_word(&own) {
            return;
        }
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

/// `name` without its global marker.
fn unrooted(name: &str) -> &str {
    name.strip_prefix("::").unwrap_or(name)
}

fn is_constraint_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.'))
}
