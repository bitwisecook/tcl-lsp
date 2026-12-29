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

//! `interp eval` into a child interpreter that cannot exist (W140).
//!
//! The walk records where the document creates, deletes and evaluates in each
//! named child. This pass decides the evaluations once the whole document is
//! known, by reading the statements that surely run before each one. A
//! procedure body counts where it is called, never where it is written.
//!
//! Every doubt leaves the evaluation alone: a name the source writes where no
//! creation or call can be read, a condition that is not a constant, or a
//! creation whose time is unknown.

use crate::analyser::bounds_checks::condition_constant;
use crate::analyser::state::{Analyser, InterpEvent, InterpEventKind};
use crate::analyser::types::{Diagnostic, Severity};
use rustc_hash::FxHashSet;
use std::collections::HashMap;
use tcl_binding::command_binding::ir::{Module, ProcedureBodyKind, Script, Statement, SwitchMode};
use tcl_binding::signature_scan::types::{SignatureCommandInvocation, SignatureCommandLookup};
use tcl_core_types::DiagCode;
use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_registry::{ArgRole, Traits, facts::FactView};
use tcl_source::segment::segment_commands_with_offset_and_config;

/// What some code leaves of the child.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Keeps,
    Removes,
    /// It may create the child.
    Unknown,
}

impl Step {
    fn then(self, next: Self) -> Self {
        if next == Self::Keeps { self } else { next }
    }
}

impl Analyser {
    pub(super) fn emit_missing_interpreters(&mut self, module: &Module, registry: FactView<'_>) {
        let mut events = std::mem::take(&mut self.interp_events);
        if self.dynamic_interp_ops || self.disabled_diagnostics.contains("W140") {
            return;
        }
        events.sort_by_key(|event| event.span.start());
        events.dedup();
        let mut children: HashMap<&str, Option<Child<'_>>> = HashMap::new();
        let mut found = Vec::new();
        for site in &events {
            let InterpEventKind::Eval { path, path_span } = &site.kind else {
                continue;
            };
            let child = children
                .entry(&site.key)
                .or_insert_with(|| Child::of(self, module, registry, &events, &site.key));
            let Some(state) = child.as_mut().and_then(|child| child.missing_at(site)) else {
                continue;
            };
            found.push(Diagnostic::new(
                DiagCode::W140,
                *path_span,
                format!(
                    "interpreter '{path}' {state} — \
                     `interp eval` will raise `could not find interpreter`"
                ),
                Severity::Warning,
            ));
        }
        self.result.diagnostics.extend(found);
    }
}

/// One child interpreter, as the module shows it.
struct Child<'a> {
    analyser: &'a Analyser,
    module: &'a Module,
    registry: FactView<'a>,
    /// Its creations and deletions.
    events: Vec<&'a InterpEvent>,
    /// The procedures whose run may create it, directly or through a call.
    creators: FxHashSet<&'a str>,
    /// What a call of each procedure leaves. A procedure still being read
    /// holds the answer for a recursive call.
    calls: HashMap<&'a str, Step>,
}

impl<'a> Child<'a> {
    /// `None` where the child may be created at a time the module does not show.
    fn of(
        analyser: &'a Analyser,
        module: &'a Module,
        registry: FactView<'a>,
        events: &'a [InterpEvent],
        key: &str,
    ) -> Option<Self> {
        let name = last_name(key);
        let read = |at: u32| {
            events.iter().any(|event| event.reads_name_at(key, at))
                || analyser.calls_at(at).next().is_some()
        };
        // `interp create` names a child `interp0`, `interp1` and so on itself.
        let chosen_by_tcl = name
            .strip_prefix("interp")
            .is_some_and(|number| number.parse::<u32>().is_ok())
            && events
                .iter()
                .any(|event| event.kind == InterpEventKind::CreateUnnamed);
        if chosen_by_tcl || !mentions(&analyser.source, name).all(read) {
            return None;
        }
        let mut child = Self {
            analyser,
            module,
            registry,
            events: events
                .iter()
                .filter(|event| event.creates(key) || event.deletes(key))
                .collect(),
            creators: FxHashSet::default(),
            calls: HashMap::new(),
        };
        if child.creations().next().is_none() {
            return Some(child);
        }
        if analyser.result.has_dynamic_providers
            || !analyser.result.source_targets.is_empty()
            || child.runs_unreadable_code()
        {
            return None;
        }
        child.creators = child.find_creators()?;
        Some(child)
    }

    fn creations(&self) -> impl Iterator<Item = &'a InterpEvent> + '_ {
        self.events
            .iter()
            .copied()
            .filter(|event| event.kind == InterpEventKind::Create)
    }

    /// Whether a coroutine may leave a body half run, or a command runs a
    /// script it builds, which may define or create anything.
    fn runs_unreadable_code(&self) -> bool {
        self.analyser.result.command_invocations.iter().any(|call| {
            let traits = self.registry.invocation_traits(&call.name, &[], None);
            traits.contains(Traits::COROUTINE_PRIMITIVE)
                || traits.contains(Traits::EVALUATES_CODE)
                    && self
                        .analyser
                        .source
                        .get(call.range.end() as usize..)
                        .and_then(|rest| rest.lines().next())
                        .is_some_and(|rest| {
                            !rest.trim_start().starts_with('{') && rest.contains(['$', '[', '\\'])
                        })
        })
    }

    /// The creating procedures and all that call them, or `None` where a
    /// creation, or a use of such a procedure, has no readable place.
    fn find_creators(&self) -> Option<FxHashSet<&'a str>> {
        let mut creators = FxHashSet::default();
        let mut pending = Vec::new();
        for creation in self.creations() {
            self.note_owner(creation.span.start(), &mut pending)?;
        }
        while let Some(name) = pending.pop() {
            if !creators.insert(name) {
                continue;
            }
            if !self.only_called(name) || self.is_unknown_handler(name) {
                return None;
            }
            for call in self.analyser.calls_of(name) {
                self.note_owner(call.range.start(), &mut pending)?;
            }
        }
        Some(creators)
    }

    /// Add the procedure that runs the command at `at`, if one does, or `None`
    /// where the command does not run in the course of its script.
    fn note_owner(&self, at: u32, owners: &mut Vec<&'a str>) -> Option<()> {
        let (owner, script) = self.frame(at)?;
        self.runs_in_place(script, at).then(|| owners.extend(owner))
    }

    /// The script of the procedure or top level that holds `at`, or `None`
    /// for a method or class body.
    fn frame(&self, at: u32) -> Option<(Option<&'a str>, &'a Script)> {
        let result = &self.analyser.result;
        match self.owner(at) {
            Some(owner) => Some((Some(owner), self.body(owner)?)),
            None if result.offset_is_inside_any_definition_body(at) => None,
            None => Some((None, &self.module.top_level)),
        }
    }

    /// Tcl may run the handler for any command it cannot find.
    fn is_unknown_handler(&self, name: &str) -> bool {
        self.registry
            .invocation_traits(tcl_syntax::naming::key_tail(name), &[], None)
            .contains(Traits::UNRESOLVED_COMMAND_HANDLER)
    }

    /// The procedure whose body holds `at`.
    fn owner(&self, at: u32) -> Option<&'a str> {
        let name = self
            .analyser
            .result
            .enclosing_definition_qualified_name(at)?;
        self.analyser
            .result
            .all_procs
            .contains_key(name)
            .then_some(name)
    }

    fn body(&self, name: &str) -> Option<&'a Script> {
        let definition = self.analyser.result.all_procs.get(name)?;
        let mut bodies = self
            .module
            .procedures
            .iter()
            .map(|(_, procedure)| procedure)
            .filter(|procedure| holds(procedure.span, definition.name_span.start()))
            .filter(|procedure| procedure.name == definition.name);
        let body = &bodies.next()?.body;
        bodies.next().is_none().then_some(body)
    }

    /// Whether the source writes `name` only in one definition and in calls,
    /// which no import or namespace path sends elsewhere.
    fn only_called(&self, name: &str) -> bool {
        let result = &self.analyser.result;
        let Some(definition) = result.all_procs.get(name) else {
            return false;
        };
        result.namespace_paths.is_empty()
            && result.namespace_path_computed.is_empty()
            && result.namespace_imports.is_empty()
            && !self.module.redefined_procedures.contains(name)
            && mentions(&self.analyser.source, tcl_syntax::naming::key_tail(name)).all(|at| {
                holds(definition.name_span, at) || self.analyser.calls_at(at).next().is_some()
            })
    }

    /// Why the child is missing when `site` runs, if it surely is.
    fn missing_at(&mut self, site: &InterpEvent) -> Option<&'static str> {
        const NEVER: &str = "is never created in this file";
        const DELETED: &str = "is deleted before this call";
        if self.creations().next().is_none() {
            return Some(NEVER);
        }
        let at = site.span.start();
        let (owner, script) = self.frame(at)?;
        // Its arguments run before it does.
        if self.may_create_in(site.span) {
            return None;
        }
        match self.before(script, at)? {
            Step::Removes => Some(DELETED),
            Step::Keeps if owner.is_none() => Some("is not created before this call"),
            Step::Keeps | Step::Unknown => None,
        }
    }

    /// What the statements of `script` that run before `at` leave, or `None`
    /// where it is not certain that `at` runs after them.
    fn before(&mut self, script: &'a Script, at: u32) -> Option<Step> {
        let index = script
            .statements
            .iter()
            .position(|statement| holds(statement.span(), at))?;
        let mut step = Step::Keeps;
        for statement in &script.statements[..index] {
            step = step.then(self.statement(statement));
        }
        let statement = &script.statements[index];
        if let Some(body) = self.body_at(statement, at) {
            if !self.is_entered(statement, body) || is_loop(statement) && self.may_create(statement)
            {
                return None;
            }
            return Some(step.then(self.before(body, at)?));
        }
        (self.substituted_in_place(statement, at)
            || self.starts_a_body(statement, at)
            || self.starts_a_substituted_body(statement, at))
        .then(|| step.then(self.words(statement, at)))
    }

    fn body_at(&self, statement: &'a Statement, at: u32) -> Option<&'a Script> {
        statement
            .child_scripts()
            .into_iter()
            .chain(self.namespace_body(statement))
            .find(|script| {
                script
                    .statements
                    .iter()
                    .any(|statement| holds(statement.span(), at))
            })
    }

    /// Whether `body` surely starts when `statement` runs.
    fn is_entered(&self, statement: &'a Statement, body: &Script) -> bool {
        match statement {
            Statement::If { clauses, .. } => clauses.first().is_some_and(|clause| {
                std::ptr::eq(&raw const clause.body, body) && self.is_true(clause.condition_span)
            }),
            Statement::While { condition_span, .. } => self.is_true(*condition_span),
            Statement::For {
                init,
                condition_span,
                ..
            } => std::ptr::eq(init, body) || self.is_true(*condition_span),
            Statement::Foreach { iterators, .. } => iterators.iter().all(|iterator| {
                let list = iterator.list_arg.trim();
                !list.is_empty() && !tcl_syntax::naming::is_dynamic_word(list)
            }),
            Statement::Try {
                body: tried,
                finally_body,
                ..
            } => {
                std::ptr::eq(tried, body)
                    || finally_body
                        .as_ref()
                        .is_some_and(|last| std::ptr::eq(last, body))
            }
            Statement::Switch { .. } => {
                selected_arm(statement).is_some_and(|arm| std::ptr::eq(arm, body))
            }
            _ => true,
        }
    }

    fn is_true(&self, condition: Span) -> bool {
        self.analyser
            .source
            .get(condition.start() as usize..condition.end() as usize)
            .and_then(|text| condition_constant(text.trim_start_matches('{').trim_end_matches('}')))
            == Some(true)
    }

    /// The body a `namespace eval` runs, which lowering keeps as a unit.
    fn namespace_body(&self, statement: &Statement) -> Option<&'a Script> {
        if !matches!(
            statement,
            Statement::Barrier { .. } | Statement::Call { .. }
        ) {
            return None;
        }
        let span = statement.span();
        self.module
            .body_lowerings()
            .filter(|(_, unit)| {
                span.start() < unit.span.start()
                    && unit.span.end() <= span.end()
                    && unit.body_kind == ProcedureBodyKind::NamespaceScript
            })
            .max_by_key(|(_, unit)| unit.span.end() - unit.span.start())
            .map(|(_, unit)| &unit.body)
    }

    /// Whether the command at `at` is the first of a braced body that
    /// `statement` surely enters, where lowering kept the body as a word.
    fn starts_a_body(&self, statement: &Statement, at: u32) -> bool {
        let (Statement::Call {
            command,
            args,
            tokens: Some(tokens),
            ..
        }
        | Statement::Barrier {
            command,
            args,
            tokens: Some(tokens),
            ..
        }) = statement
        else {
            return false;
        };
        let source = self.analyser.source.as_bytes();
        let body = (0..args.len()).find(|&index| {
            tokens.argv.get(index + 1).is_some_and(|span| {
                source.get(span.start() as usize) == Some(&b'{')
                    && source
                        .get(span.start() as usize + 1..at as usize)
                        .is_some_and(|before| before.iter().all(u8::is_ascii_whitespace))
            })
        });
        let Some(body) = body else {
            return false;
        };
        let texts: Vec<&str> = args.iter().map(String::as_str).collect();
        let first_of = |role| {
            let indices = self.registry.arg_indices_for_role(command, &texts, role);
            indices.into_iter().min()
        };
        let traits = self.registry.invocation_traits(command, &texts, None);
        let condition = first_of(ArgRole::Expr).filter(|&index| index < body);
        first_of(ArgRole::Body) == Some(body)
            && traits.contains(Traits::CONTROL_FLOW)
            && (condition.is_some() || body == 0 || !traits.contains(Traits::BRANCH_SELECTED_BODY))
            && condition.is_none_or(|index| condition_constant(texts[index]) == Some(true))
            && texts[..body]
                .iter()
                .all(|text| !text.trim().is_empty() && !tcl_syntax::naming::is_dynamic_word(text))
            && !self.may_create(statement)
    }

    /// Whether the command at `at` is the first of a braced body that heads a
    /// command `statement` substitutes, as in `set code [catch {...}]`.
    fn starts_a_substituted_body(&self, statement: &Statement, at: u32) -> bool {
        let source = &self.analyser.source;
        self.analyser.invocations_in(statement.span()).any(|call| {
            source
                .get(call.range.end() as usize..at as usize)
                .is_some_and(|between| between.trim() == "{")
                && self
                    .registry
                    .arg_indices_for_role(&call.name, &[""], ArgRole::Body)
                    .contains(&0)
                && self
                    .registry
                    .invocation_traits(&call.name, &[""], None)
                    .contains(Traits::CONTROL_FLOW)
                && self.substituted_in_place(statement, call.range.start())
        })
    }

    /// Whether the command at `at` runs in the course of `script`, not later.
    fn runs_in_place(&self, script: &'a Script, at: u32) -> bool {
        script
            .statements
            .iter()
            .find(|statement| holds(statement.span(), at))
            .is_some_and(|statement| match self.body_at(statement, at) {
                Some(body) => self.runs_in_place(body, at),
                None => self.substituted_in_place(statement, at),
            })
    }

    /// Whether the command at `at` is `statement` itself, or one its words
    /// substitute.
    fn substituted_in_place(&self, statement: &Statement, at: u32) -> bool {
        let start = statement.span().start();
        if start == at || self.opens_the_condition(statement, at) {
            return true;
        }
        if is_compound(statement)
            || matches!(
                statement,
                Statement::AssignExpr { .. } | Statement::ExprEval { .. }
            )
        {
            return false;
        }
        let source = &self.analyser.source;
        // A statement's span can leave out the closing byte of its last word.
        let end = statement.span().end() as usize;
        source
            .get(start as usize..end + 1)
            .or_else(|| source.get(start as usize..end))
            .is_some_and(|script| {
                substitutes_at(script, start, at, self.analyser.file_lexer_config())
            })
    }

    /// Whether the command at `at` is what an `if` runs first, as the operand
    /// that opens its condition.
    fn opens_the_condition(&self, statement: &Statement, at: u32) -> bool {
        let Statement::If { clauses, .. } = statement else {
            return false;
        };
        clauses.first().is_some_and(|clause| {
            self.analyser
                .source
                .get(clause.condition_span.start() as usize..at as usize)
                .is_some_and(|before| {
                    before.ends_with('[')
                        && before.matches('[').count() == 1
                        && before
                            .trim_start_matches('{')
                            .trim_end_matches('[')
                            .chars()
                            .all(|c| c == '!' || c.is_ascii_whitespace())
                })
        })
    }

    /// What the whole of `statement` leaves.
    fn statement(&mut self, statement: &'a Statement) -> Step {
        let sure = match statement {
            Statement::Block { body, .. } | Statement::UpFrame { body, .. } => {
                Some(self.script(body))
            }
            Statement::If { clauses, .. } => clauses
                .first()
                .filter(|clause| self.is_true(clause.condition_span))
                .map(|clause| self.script(&clause.body)),
            Statement::Catch { body, .. } => self.fails_only_without_child(body),
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                let last = finally_body
                    .as_ref()
                    .map_or(Step::Keeps, |last| self.script(last));
                if last != Step::Keeps {
                    Some(last)
                } else if handlers.is_empty() {
                    Some(self.script(body))
                } else if handlers
                    .iter()
                    .any(|next| self.script_may_create(&next.body))
                {
                    None
                } else {
                    self.fails_only_without_child(body)
                }
            }
            _ => self.namespace_body(statement).map(|body| self.script(body)),
        };
        let deletes_first = self.events.iter().any(|event| {
            event.kind == InterpEventKind::Delete { first: true }
                && self.starts_a_body(statement, event.span.start())
        });
        if sure == Some(Step::Removes) || deletes_first {
            return Step::Removes;
        }
        if is_compound(statement) || sure.is_some() {
            return if self.may_create(statement) {
                Step::Unknown
            } else {
                Step::Keeps
            };
        }
        self.words(statement, statement.span().end())
    }

    fn script(&mut self, script: &'a Script) -> Step {
        script
            .statements
            .iter()
            .fold(Step::Keeps, |step, next| step.then(self.statement(next)))
    }

    /// A protected body removes the child where its first command does: that
    /// command fails only when there is no child.
    fn fails_only_without_child(&self, body: &Script) -> Option<Step> {
        let first = body.statements.first()?.span().start();
        let deletes = self.events.iter().any(|event| {
            event.span.start() == first && event.kind == InterpEventKind::Delete { first: true }
        });
        (deletes && !self.script_may_create(body)).then_some(Step::Removes)
    }

    fn script_may_create(&self, script: &Script) -> bool {
        script.statements.iter().any(|next| self.may_create(next))
    }

    fn may_create(&self, statement: &Statement) -> bool {
        self.may_create_in(statement.span())
    }

    fn may_create_in(&self, span: Span) -> bool {
        self.creations()
            .any(|event| holds(span, event.span.start()))
            || self
                .calls_in(span)
                .any(|(_, callee)| self.creators.contains(callee))
    }

    /// The calls of the module's procedures that `span` holds.
    fn calls_in(&self, span: Span) -> impl Iterator<Item = (u32, &'a str)> + '_ {
        self.analyser.invocations_in(span).filter_map(|call| {
            let name = call.resolved_qualified_name.as_deref()?;
            let (name, _) = self.analyser.result.all_procs.get_key_value(name)?;
            Some((call.range.start(), name.as_str()))
        })
    }

    /// What the commands in the words of `statement` leave, up to `end`.
    fn words(&mut self, statement: &Statement, end: u32) -> Step {
        enum Run<'a> {
            Event(&'a InterpEvent),
            Call(&'a str),
        }
        let span = statement.span();
        let mut runs: Vec<(u32, Run<'a>)> = self
            .events
            .iter()
            .map(|event| (event.span.start(), Run::Event(event)))
            .filter(|(at, _)| holds(span, *at))
            .chain(self.calls_in(span).map(|(at, name)| (at, Run::Call(name))))
            .filter(|(at, _)| *at < end)
            .collect();
        // A word runs before the command it belongs to.
        runs.sort_by_key(|(at, _)| (*at == span.start(), *at));
        let mut step = Step::Keeps;
        for (at, run) in runs {
            let sure = self.substituted_in_place(statement, at)
                || matches!(
                    run,
                    Run::Event(event) if event.kind == InterpEventKind::Delete { first: true }
                ) && self.starts_a_substituted_body(statement, at);
            let next = match run {
                Run::Event(event) if event.kind == InterpEventKind::Create => Step::Unknown,
                Run::Event(_) => Step::Removes,
                Run::Call(name) => self.call(name),
            };
            step = match next {
                Step::Removes if !sure => step,
                next => step.then(next),
            };
        }
        step
    }

    /// What a call of `name` leaves when it returns.
    fn call(&mut self, name: &'a str) -> Step {
        if let Some(&known) = self.calls.get(name) {
            return known;
        }
        let unsure = if self.creators.contains(name) {
            Step::Unknown
        } else {
            Step::Keeps
        };
        self.calls.insert(name, unsure);
        let step = self
            .body(name)
            .filter(|_| self.only_called(name))
            .map_or(unsure, |body| self.returned(body, unsure));
        self.calls.insert(name, step);
        step
    }

    /// What `body` leaves on every return, or `unsure` where it may return
    /// before the statement that removes the child.
    fn returned(&mut self, body: &'a Script, unsure: Step) -> Step {
        let mut step = Step::Keeps;
        let mut returns = false;
        for statement in &body.statements {
            let next = self.statement(statement);
            if next == Step::Removes && returns {
                return unsure;
            }
            step = step.then(next);
            returns |= next != Step::Removes && self.may_return(statement);
        }
        step
    }

    fn may_return(&self, statement: &Statement) -> bool {
        is_compound(statement)
            || matches!(statement, Statement::Return { .. })
            || self.analyser.invocations_in(statement.span()).any(|call| {
                let ends = Traits::TERMINATES_BLOCK
                    | Traits::REPLACES_FRAME
                    | Traits::EVALUATES_CODE
                    | Traits::EVALUATES_IN_SHIFTED_FRAME;
                self.registry.get(&call.name).is_none()
                    || self
                        .registry
                        .invocation_traits(&call.name, &[], None)
                        .intersects(ends)
            })
    }
}

impl Analyser {
    fn invocations_in(&self, span: Span) -> impl Iterator<Item = &SignatureCommandInvocation> {
        self.result.command_invocations.iter().filter(move |call| {
            call.lookup == SignatureCommandLookup::InvocationHead && holds(span, call.range.start())
        })
    }

    fn calls_at(&self, at: u32) -> impl Iterator<Item = &SignatureCommandInvocation> {
        self.result.command_invocations.iter().filter(move |call| {
            call.lookup == SignatureCommandLookup::InvocationHead && holds(call.range, at)
        })
    }

    fn calls_of<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a SignatureCommandInvocation> {
        self.result.command_invocations.iter().filter(move |call| {
            call.lookup == SignatureCommandLookup::InvocationHead
                && call.resolved_qualified_name.as_deref() == Some(name)
        })
    }
}

/// Whether the statement runs scripts of its own words.
fn is_compound(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::If { .. }
            | Statement::For { .. }
            | Statement::While { .. }
            | Statement::Foreach { .. }
            | Statement::Catch { .. }
            | Statement::Try { .. }
            | Statement::Switch { .. }
            | Statement::Block { .. }
            | Statement::UpFrame { .. }
    )
}

/// The body that a `switch` on a constant runs, where no pattern can match
/// more than its own spelling.
fn selected_arm(statement: &Statement) -> Option<&Script> {
    let Statement::Switch {
        subject,
        arms,
        default_body,
        mode,
        ..
    } = statement
    else {
        return None;
    };
    let plain = |word: &str| {
        !word.is_empty()
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    };
    if *mode == SwitchMode::Regexp || !plain(subject) || !arms.iter().all(|arm| plain(&arm.pattern))
    {
        return None;
    }
    let Some(first) = arms
        .iter()
        .position(|arm| arm.pattern.eq_ignore_ascii_case(subject))
    else {
        return default_body.as_ref();
    };
    (arms[first].pattern == *subject)
        .then(|| arms[first..].iter().find_map(|arm| arm.body.as_ref()))
        .flatten()
}

const fn is_loop(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::For { .. } | Statement::While { .. } | Statement::Foreach { .. }
    )
}

const fn holds(span: Span, at: u32) -> bool {
    span.start() <= at && at < span.end()
}

/// Whether running `script`, written at `base`, runs the command at `at` as one
/// of its own or as one that a word substitutes.
fn substitutes_at(script: &str, base: u32, at: u32, config: LexerConfig) -> bool {
    segment_commands_with_offset_and_config(script, base, config.nested())
        .iter()
        .any(|command| {
            command.span.start() == at
                || command
                    .all_tokens
                    .iter()
                    .filter(|token| holds(token.span, at))
                    .any(|token| {
                        let start = (token.span.start() - base) as usize;
                        let end = (token.span.end() - base) as usize;
                        let written = script.get(start..end).unwrap_or_default();
                        let inner = match token.kind {
                            TokenType::Cmd => 1,
                            // An array index substitutes, except in `${a(i)}`.
                            TokenType::Var if !written.starts_with("${") => {
                                written.find('(').map_or(written.len(), |open| open + 1)
                            }
                            _ => return false,
                        };
                        let offset = token.span.start() + u32::try_from(inner).unwrap_or(u32::MAX);
                        written
                            .get(inner..)
                            .is_some_and(|script| substitutes_at(script, offset, at, config))
                    })
        })
}

/// The last name of an interpreter path in canonical list form.
fn last_name(key: &str) -> &str {
    key.rsplit(' ').next().unwrap_or(key)
}

/// Each place outside a comment line where `source` writes `name` as a word.
fn mentions<'s>(source: &'s str, name: &'s str) -> impl Iterator<Item = u32> + 's {
    let joins = |c: char| c.is_alphanumeric() || c == '_';
    source
        .match_indices(name)
        .filter(move |(at, _)| {
            let line = source[..*at].rfind('\n').map_or(0, |end| end + 1);
            !source[..*at].ends_with(joins)
                && !source[at + name.len()..].starts_with(joins)
                && !source[line..].trim_start().starts_with('#')
        })
        .filter_map(|(at, _)| u32::try_from(at).ok())
}
