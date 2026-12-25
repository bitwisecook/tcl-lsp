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

//! The variables and commands a definer's value uses, directly and through what it calls.

use super::conditions::{Operands, Reached, is_constraint_name};
use super::script_index::constraint_read;
use super::{
    Call, Definer, Guards, Names, Read, Role, Skip, Uses, base, containers, identities, is_braced,
    shape,
};
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::rc::Rc;
use tcl_binding::var_refs::command_subst_texts_with_config;
use tcl_binding::var_scoping::{global_scope_alias_local_indices, is_scope_alias_call};
use tcl_expr::ast::{ExprNode, expr_text, quoted_string_body};
use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::spec::{CaseListSpec, CommandSpec};
use tcl_registry::substitution::SubstitutionKinds;
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::{SegmentedCommand, flatten_case_list_clauses};
use tcl_syntax::naming::{key_holder_and_tail, qualify};
use tcl_syntax::word_rules::WordValueRules;

impl Guards<'_> {
    /// The variables `definer`, and whatever decides whether it runs, use.
    pub(super) fn definer_rests_on(&self, id: usize) -> Rc<Names> {
        if let Some(names) = self.cache.rests_on.borrow().get(&id) {
            return Rc::clone(names);
        }
        let names = Rc::new(self.closure(Vec::new(), Some(id)));
        self.cache
            .rests_on
            .borrow_mut()
            .insert(id, Rc::clone(&names));
        names
    }

    /// Whether what `procedure` runs, given what some of it `uses`, rests on the
    /// variable of its own that `read` is of.
    pub(super) fn frame_rests_on(
        &self,
        mut uses: Vec<(Rc<Uses>, u32)>,
        procedure: Option<usize>,
        read: &Read,
    ) -> bool {
        let index = self.index();
        let mut seen = FxHashSet::default();
        while let Some((used, at)) = uses.pop() {
            let mut names = Names::default();
            for name in used.names.difference(&used.global) {
                if base(name) != name {
                    names.arrays.insert(base(name).to_owned());
                }
                names.exact.insert(name.clone());
                let writers = index.writers(name).filter(|&id| {
                    let scope = index.definers[id].scope;
                    index.is_local(scope) && index.procedure_of(scope) == procedure
                });
                let writers: Vec<_> = writers.collect();
                let last = index.last_there(writers.iter().copied(), at);
                for id in writers {
                    if index.reaches_there(id, last, at) && seen.insert(id) {
                        uses.extend(self.frame_uses(id));
                    }
                }
            }
            if names.concern(&read.names) {
                return true;
            }
        }
        false
    }

    /// What definer `id` of a procedure's body uses in the procedure's frame,
    /// and what decides there whether it runs.
    /// Each comes with the start of the command that uses it.
    pub(super) fn frame_uses(&self, id: usize) -> Vec<(Rc<Uses>, u32)> {
        let index = self.index();
        let definer = &index.definers[id];
        let around = std::iter::successors(definer.scope, |&scope| index.scopes[scope].parent)
            .map(|scope| &index.scopes[scope])
            .take_while(|scope| index.is_local(scope.parent))
            .filter(|scope| !scope.always_runs())
            .map(|around| {
                let skip = Skip::Body(around.word);
                let uses = self.span_uses(around.command, skip, false, &around.namespace);
                (uses, around.command.start())
            });
        let own = self.span_uses(definer.command, Skip::Defined, false, &definer.namespace);
        std::iter::once((own, definer.start()))
            .chain(around)
            .collect()
    }

    /// The definer of the innermost procedure `at` is in.
    pub(super) fn procedure_at(&self, at: u32) -> Option<usize> {
        let definers = self.index().definers.iter().enumerate();
        definers
            .filter(|(_, definer)| {
                definer.role == Role::Procedure
                    && definer.command.as_range().contains(&(at as usize))
            })
            .max_by_key(|(_, definer)| definer.start())
            .map(|(id, _)| id)
    }

    /// The names of `work`, uses each made by a command of the document that
    /// starts by its offset, and of the definers they lead to.
    pub(super) fn closure(&self, mut work: Vec<(Rc<Uses>, u32)>, from: Option<usize>) -> Names {
        let index = self.index();
        let mut names = Names::default();
        let mut scopes = FxHashSet::default();
        let mut seen = FxHashSet::default();
        let mut held = FxHashSet::default();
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
                for id in index.called_at(call, at) {
                    if seen.insert((id, at)) {
                        self.definer_uses(id, at, &mut scopes, &mut work);
                    }
                }
            }
            for constraint in &uses.constraints {
                for (id, _) in self.registrations(constraint, at, at == u32::MAX) {
                    if seen.insert((id, at)) {
                        self.definer_uses(id, at, &mut scopes, &mut work);
                    }
                }
            }
            for holder in &uses.named_by {
                if held.insert((holder.clone(), at)) {
                    work.push((Rc::new(self.named_in(holder, at)), at));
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
    pub(super) fn writers_before(&self, name: &str, at: u32) -> Vec<usize> {
        let index = self.index();
        let replaced = index
            .by_variable
            .get(name)
            .into_iter()
            .flatten()
            .map(|&id| &index.definers[id])
            .filter(|definer| {
                at != u32::MAX
                    && ((definer.is_sure() && definer.overwrites && definer.outer < at)
                        || (definer.loops && definer.start() == at))
            })
            .max_by_key(|definer| definer.order);
        index
            .writers(name)
            .filter(|&id| {
                let definer = &index.definers[id];
                let since = replaced.map_or(0, Definer::start);
                let holds = if index.is_local(definer.scope) {
                    self.is_shared(id, name) && self.may_be_called(definer.scope, since, at)
                } else {
                    replaced.is_none_or(|replaced| replaced.order <= definer.order)
                };
                definer.outer <= at
                    && holds
                    && definer
                        .caller
                        .as_ref()
                        .is_none_or(|call| self.reaches_caller(call))
            })
            .collect()
    }

    /// Whether what writer `id` of a procedure's body gives `name` outlives the
    /// call: the name is qualified, or the body links it.
    fn is_shared(&self, id: usize, name: &str) -> bool {
        let index = self.index();
        let definer = &index.definers[id];
        let around = index.procedure_of(definer.scope);
        index.qualified.contains(&id)
            || around.is_some_and(|around| {
                let around = &index.definers[around];
                let uses = self.span_uses(around.command, Skip::Defined, true, &around.namespace);
                containers(name).any(|name| uses.names.contains(name))
            })
    }

    /// Whether `call` may use a variable its caller has. One the document does
    /// not define may.
    fn reaches_caller(&self, call: &Call) -> bool {
        if let Some(&reaches) = self.cache.reaching.borrow().get(call) {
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
        self.cache
            .reaching
            .borrow_mut()
            .insert(call.clone(), reaches);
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
            if !around.always_runs() {
                let uses = self.span_uses(
                    around.command,
                    Skip::Body(around.word),
                    index.is_local(around.parent),
                    &around.namespace,
                );
                work.push((uses, at));
            }
            scope = around.parent;
        }
    }

    /// What the command at `command`, less its word `skip`, uses.
    pub(super) fn span_uses(
        &self,
        command: Span,
        skip: Skip,
        local: bool,
        namespace: &Rc<str>,
    ) -> Rc<Uses> {
        if let Some(uses) = self
            .cache
            .uses
            .borrow()
            .get(&(command.start(), skip, local))
        {
            return Rc::clone(uses);
        }
        let mut found = Uses::default();
        for words in self.commands(self.slice(command), 0) {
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
        self.cache
            .uses
            .borrow_mut()
            .insert((command.start(), skip, local), Rc::clone(&found));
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
        if let Some(constraint) = spec.and_then(|spec| constraint_read(spec, command.args())) {
            uses.constraints.insert(constraint.to_owned());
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
        let left_out: &[usize] = if skip.is_some() { &written } else { &[] };
        self.named_uses(spec, command, &args, left_out, (namespace, at), uses);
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
        let substituted = spec.and_then(|_| self.registry.substitutions_performed(head, &args));
        let role = |role| self.registry.arg_indices_for_role(head, &args, role);
        let lambdas = role(ArgRole::LambdaLiteral);
        let expressions = spec.map_or_default(|_| role(ArgRole::Expr));
        let never = self.never_run(spec, head, &args);
        let list = spec.and_then(|_| self.case_list(head, &args));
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
                Some(Skip::Body(word)) if Some(index) == word || body => continue,
                Some(Skip::Body(_)) if spec.is_none() => {
                    self.list_uses(text, namespace, at, &mut passed);
                }
                _ => {}
            }
            let braced = is_braced(command, index);
            let (name, literal) = self.name_word(command, index);
            uses.reaches_frame |= body && !literal;
            if spec.is_none() && is_constraint_name(&name) {
                self.use_name(&name, namespace, at, &mut passed);
            } else if !literal && (spec.is_none() || takes_names) {
                let uses = if spec.is_none() {
                    &mut passed
                } else {
                    &mut *uses
                };
                uses.reaches_frame |= takes_names;
                self.named_by(text, namespace, uses);
            } else if takes_names {
                let global = globals.contains(&(index - 1));
                Self::link_uses((name.clone(), literal), namespace, global, own_only, uses);
            }
            if spec.is_none() && braced {
                self.script_uses(text, namespace, at, depth + 1, &mut passed);
            } else if body {
                if !never.contains(&(index - 1)) {
                    let case = list.as_ref().filter(|(list, _)| *list == index - 1);
                    let case = case.map(|(_, case)| case);
                    self.body_uses(text, case, &inner, at, depth + 1, uses);
                }
            } else if spec.is_some() && braced && lambdas.contains(&(index - 1)) {
                self.lambda_uses(text, at, depth + 1, uses);
            } else if let Some(kinds) = substituted.filter(|_| literal) {
                self.template_uses(&name, kinds, (namespace, at), depth, uses);
            } else if literal && expressions.contains(&(index - 1)) {
                if !never.contains(&(index - 1)) {
                    self.expression_uses(&name, namespace, at, depth, uses);
                }
            } else if !braced || evaluated.contains(&(index - 1)) {
                self.text_uses(text, namespace, at, depth, uses);
            }
        }
        if spec.is_none() {
            uses.pass((Rc::clone(namespace), head.clone()), passed);
        }
    }

    /// Record what the expression `text` uses, but for the operands a constant
    /// keeps it from evaluating.
    pub(super) fn expression_uses(
        &self,
        text: &str,
        namespace: &Rc<str>,
        at: u32,
        depth: u32,
        uses: &mut Uses,
    ) {
        let expr = tcl_expr::expr::parser::parse_expr_for_profile(text, self.registry.profile());
        let operands = Operands::of(&expr, Reached::Always, self.registry);
        let skips = |(_, reached): &(_, Reached)| *reached == Reached::Never;
        if operands.too_deep || !operands.found.iter().any(skips) {
            self.text_uses(text, namespace, at, depth, uses);
            return;
        }
        for (operand, _) in operands.found.iter().filter(|found| !skips(found)) {
            self.text_uses(&expr_text(operand), namespace, at, depth, uses);
        }
    }

    /// Record the variables the list `text` may name.
    fn list_uses(&self, text: &str, namespace: &str, at: u32, uses: &mut Uses) {
        let rules = WordValueRules::of_profile(self.registry.profile());
        for word in rules.split_list_tolerant(text) {
            if is_constraint_name(&word) {
                self.use_name(&word, namespace, at, uses);
            }
        }
    }

    /// Record the variables `command`, given `args`, names, but for the words `left_out` and
    /// those it only overwrites.
    fn named_uses(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        args: &[&str],
        left_out: &[usize],
        (namespace, at): (&str, u32),
        uses: &mut Uses,
    ) {
        let head = &command.texts[0];
        let overwrites = self.overwrites(spec, head, args);
        let naming = ArgRole::ALL
            .iter()
            .filter(|role| role.names_variable() && !(**role == ArgRole::VarWrite && overwrites));
        for role in naming {
            for index in self.registry.arg_indices_for_role(head, args, *role) {
                if index < args.len() && !left_out.contains(&index) {
                    let (word, literal) = self.name_word(command, index + 1);
                    self.use_variable((&word, literal), namespace, at, uses);
                }
            }
        }
    }

    /// Record the variable a command given a name links to: the
    /// `global` one, the namespace's `own_only`, or either.
    fn link_uses(
        (name, literal): (Cow<'_, str>, bool),
        namespace: &str,
        global: bool,
        own_only: bool,
        uses: &mut Uses,
    ) {
        let (own, fallback) = identities(&name, literal, namespace);
        if global {
            uses.add(fallback.unwrap_or(own), true);
            return;
        }
        if let Some(fallback) = fallback.filter(|_| !own_only) {
            uses.add(fallback, true);
        }
        uses.add(own, true);
    }

    /// The variables `command` destroys or may write, each with whether its
    /// name is literal.
    pub(super) fn defined_variables(
        &self,
        role: Role,
        known: bool,
        command: &SegmentedCommand,
    ) -> Vec<(String, bool)> {
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let spelled = |index: usize| {
            let (name, literal) = self.name_word(command, index + 1);
            (name.into_owned(), literal)
        };
        let named = |role| {
            let indices = self.registry.arg_indices_for_role(head, &args, role);
            indices.into_iter().map(spelled)
        };
        if role == Role::Destroyer {
            named(ArgRole::VarWrite).collect()
        } else if role == Role::Reducer {
            // With a pattern, it may leave any element.
            let last = args.len().checked_sub(1);
            let written = self.written(head, &args);
            let removed = last.filter(|last| written.contains(last));
            removed.map(spelled).into_iter().collect()
        } else if known {
            let rules = WordValueRules::of_profile(self.registry.profile());
            named(ArgRole::LoopVarList)
                .flat_map(|(names, literal)| {
                    let each = rules.split_word_names(&names).unwrap_or_default();
                    each.into_iter().map(move |name| (name, literal))
                })
                .chain(named(ArgRole::VarWrite))
                .collect()
        } else {
            // A command of the document's own may write any it is given.
            let words = args.iter().filter(|word| is_constraint_name(word));
            words.map(|word| ((*word).to_owned(), true)).collect()
        }
    }

    /// The namespace the scripts of `head args`, run in `namespace`, run in.
    pub(super) fn inner_namespace(
        &self,
        namespace: &Rc<str>,
        head: &str,
        args: &[&str],
    ) -> Rc<str> {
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
        for command in self.commands(script, 0) {
            // One stopped by a bracket gives no value: only what ran matters.
            let brackets = self.brackets(&command, at);
            if let Some(last) = self.stopping(&brackets, at, depth) {
                for (script, _) in &brackets[..=last] {
                    self.script_uses(script, namespace, at, depth + 1, uses);
                }
                break;
            }
            self.command_uses(&command, None, namespace, at, depth, uses);
            if self.leaves(&command, at, depth).is_some() {
                break;
            }
        }
    }

    /// The bracketed scripts `command` may run before it does anything else, in
    /// order, each with whether it is certain to if those before it complete:
    /// those of its words, then of its first expression.
    pub(super) fn brackets(&self, command: &SegmentedCommand, at: u32) -> Vec<(String, bool)> {
        let config = self.analyser.lexer_config();
        let scripts = |text: &str| command_subst_texts_with_config(text, config).into_iter();
        let mut brackets: Vec<_> = (0..command.texts.len())
            .filter(|&index| command.texts[index].contains('[') && !is_braced(command, index))
            .flat_map(|index| scripts(&command.texts[index]))
            .map(|script| (script, true))
            .collect();
        let Some(head) = command.texts.first() else {
            return brackets;
        };
        if !command.texts.iter().any(|text| text.contains('[')) || self.builtin(head, at).is_none()
        {
            return brackets;
        }
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let expressions = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Expr);
        let first = expressions
            .first()
            .filter(|&&index| index < args.len())
            .map(|&index| self.name_word(command, index + 1))
            .filter(|(text, literal)| *literal && text.contains('['));
        if let Some((text, _)) = first {
            let expr =
                tcl_expr::expr::parser::parse_expr_for_profile(&text, self.registry.profile());
            let operands = Operands::of(&expr, Reached::Always, self.registry);
            for (operand, reached) in operands.found {
                let text = match operand {
                    _ if reached == Reached::Never => continue,
                    ExprNode::Command { text, .. } => text,
                    ExprNode::String { text, .. } => quoted_string_body(text).unwrap_or_default(),
                    _ => continue,
                };
                let certain = reached == Reached::Always && !operands.too_deep;
                brackets.extend(scripts(text).map(|script| (script, certain)));
            }
        }
        brackets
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

    /// What a command that makes the substitutions `kinds` in `text` uses.
    fn template_uses(
        &self,
        text: &str,
        kinds: SubstitutionKinds,
        (namespace, at): (&Rc<str>, u32),
        depth: u32,
        uses: &mut Uses,
    ) {
        let config = self.analyser.lexer_config();
        let mut scripts = command_subst_texts_with_config(text, config);
        let end = self
            .template_end(text, at, depth)
            .filter(|_| kinds.commands);
        let text = if let Some((end, _)) = end {
            scripts.truncate(end + 1);
            let mut length = 0;
            for script in &scripts {
                let bracket = format!("[{script}]");
                length += text[length..]
                    .find(&bracket)
                    .map_or(0, |at| at + bracket.len());
            }
            &text[..length]
        } else {
            text
        };
        if kinds.variables {
            // Without command substitution, a bracket is only text.
            let text = if kinds.commands {
                Cow::Borrowed(text)
            } else {
                Cow::Owned(text.replace(['[', ']'], " "))
            };
            for (form, literal) in self.references(&text) {
                self.use_variable((&form, literal), namespace, at, uses);
            }
        }
        if kinds.commands {
            for script in scripts {
                self.script_uses(&script, namespace, at, depth + 1, uses);
            }
        }
    }

    /// What `text`, a word or an expression, uses by substituting.
    fn text_uses(&self, text: &str, namespace: &Rc<str>, at: u32, depth: u32, uses: &mut Uses) {
        let config = self.analyser.lexer_config();
        for (form, literal) in self.references(text) {
            self.use_variable((&form, literal), namespace, at, uses);
            // The key's own substitutions choose the element.
            let key = form.split_once('(').filter(|_| !literal);
            if let Some((_, key)) = key.filter(|_| !MAX_BRACKET_TEXT_DEPTH.exceeded(depth)) {
                self.text_uses(key, namespace, at, depth + 1, uses);
            }
        }
        for script in command_subst_texts_with_config(text, config) {
            self.script_uses(&script, namespace, at, depth + 1, uses);
        }
    }

    /// What the script `text`, or the scripts it lists for `case`, uses.
    fn body_uses(
        &self,
        text: &str,
        case: Option<&CaseListSpec>,
        namespace: &Rc<str>,
        at: u32,
        depth: u32,
        uses: &mut Uses,
    ) {
        let Some(case) = case else {
            self.script_uses(text, namespace, at, depth, uses);
            return;
        };
        let end = u32::try_from(text.len()).unwrap_or(0);
        let token = Token::with_content_offset(TokenType::Str, Span::new(0, end), 0);
        let config = self.analyser.lexer_config();
        for (_, (script, _)) in flatten_case_list_clauses(text, text, token, &shape(case), config) {
            self.script_uses(&script, namespace, at, depth, uses);
        }
    }
}
