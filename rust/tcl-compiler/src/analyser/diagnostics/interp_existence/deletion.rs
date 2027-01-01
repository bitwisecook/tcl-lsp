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

//! Whether a deletion in a procedure body surely runs before an `interp eval`
//! of the same child, with nothing that may create the child in between.
//!
//! The proof reads the statements before the eval backwards, in the script
//! that holds it. A statement removes the child where the walk recorded a
//! deletion its script surely reaches, or where it calls a procedure that has
//! removed the child on every normal return.
//!
//! The proof is narrow, and every answer short of it leaves the eval alone:
//!
//! - From the deletion to the eval, only plain commands run. A condition, a
//!   loop or a `catch` may ask whether the child exists, in ways no fact here
//!   lists, and an earlier eval of the child has already failed.
//! - The eval may stand in the script of another command that surely starts it
//!   ([`Deletions::entered_body`], [`Deletions::catches_first`]). The proof then
//!   goes on before that command.
//! - The source names the child only where the walk read the name. Anywhere
//!   else, an alias, a trace or a quoted script may create it.
//! - A called procedure is the one the module shows: its name is written only
//!   in its definition and in calls, and no unseen code may replace it.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use tcl_lexer::{Span, TokenType};
use tcl_registry::hooks::AnalyserHookId;
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use crate::analyser::Analyser;
use crate::analyser::state::{InterpEvent, InterpreterExecution, PendingInterpEval};
use crate::expr_ast::ExprNode;
use crate::interprocedural::{Reach, RunWindow};
use crate::ir::{ExecutionNamespace, Module, Script, Statement};
use crate::segmenter::SegmentedCommand;
use crate::tcl_expr_eval::{FoldPolicy, constant_condition};
use crate::value_transfer::statement_selection;

pub(super) struct Deletions<'a> {
    analyser: &'a Analyser,
    module: &'a Module,
    registry: &'a CommandRegistry,
    window: RunWindow<'a>,
    /// The child and path word of every eval.
    sites: &'a [(String, Span)],
    /// Each child's proof, `None` where there can be none.
    children: RefCell<HashMap<String, Option<Rc<Child<'a>>>>>,
    /// What each statement may run, by its address in the module.
    reaches: RefCell<HashMap<*const Statement, Rc<Reach>>>,
    /// What may run through a procedure named where no call can be read.
    hidden: OnceCell<Reach>,
}

/// A script whose statements run in order in one frame.
#[derive(Clone)]
struct Frame<'a> {
    script: &'a Script,
    /// Where a `namespace eval` holds the script, which runs in its place.
    in_place: Option<Span>,
    /// The `namespace eval` script inside this one that holds the eval.
    holds: Option<Span>,
    namespace: ExecutionNamespace,
    /// The procedure the script belongs to.
    owner: Option<&'a str>,
    in_body: bool,
}

/// What one statement does to the child.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Removes,
    Keeps,
    /// It may create the child or ask whether one exists, or run code the
    /// module does not show.
    Unknown,
}

/// What the module shows of one child.
struct Child<'a> {
    events: Vec<&'a InterpEvent>,
    /// The procedures whose own bodies may create the child or ask about it.
    creators: HashSet<&'a str>,
    /// Whether each procedure leaves no child on return; `false` while the
    /// proof of a recursive one is open.
    removers: RefCell<HashMap<String, bool>>,
}

/// The proof for one child.
struct Proof<'a, 'd> {
    deletions: &'d Deletions<'a>,
    key: &'d str,
    child: &'d Child<'a>,
}

impl<'a> Frame<'a> {
    /// The frame of `body`, a script of `statement`.
    fn within(&self, statement: &Statement, body: &'a Script) -> Self {
        let namespace = match statement {
            Statement::Block { namespace, .. } => ExecutionNamespace::exact(namespace.as_str()),
            _ => self.namespace.clone(),
        };
        Self {
            script: body,
            namespace,
            ..self.clone()
        }
    }
}

impl<'a> Deletions<'a> {
    pub(super) fn of(
        analyser: &'a Analyser,
        module: &'a Module,
        registry: &'a CommandRegistry,
        sites: &'a [(String, Span)],
    ) -> Self {
        Self {
            analyser,
            module,
            registry,
            window: RunWindow::of(module, registry),
            sites,
            children: RefCell::default(),
            reaches: RefCell::default(),
            hidden: OnceCell::new(),
        }
    }

    pub(super) fn precede(&self, site: &PendingInterpEval) -> bool {
        if site.deferred {
            return false;
        }
        let known = self.children.borrow().get(&site.key).cloned();
        let child = known.unwrap_or_else(|| {
            let child = self.child(&site.key).map(Rc::new);
            self.children
                .borrow_mut()
                .insert(site.key.clone(), child.clone());
            child
        });
        child.is_some_and(|child| {
            Proof {
                deletions: self,
                key: &site.key,
                child: &child,
            }
            .absent_at(site)
        })
    }

    /// `None` where a creation may run at a time the module does not show.
    fn child(&self, key: &str) -> Option<Child<'a>> {
        if !self.reads_every_mention(super::last_name(key)) {
            return None;
        }
        let events: Vec<&InterpEvent> = self
            .analyser
            .deferred_diagnostics
            .interp_events
            .iter()
            .filter(|event| {
                event.deletes(key) || event.creates(key).is_some() || event.asks_about(key)
            })
            .collect();
        let mut creators = HashSet::new();
        for event in &events {
            match event.creates(key) {
                Some(InterpreterExecution::Deferred) => return None,
                Some(_) if event.in_body => {
                    creators.insert(self.window.owner(point(event.offset))?);
                }
                _ => {}
            }
        }
        let stored = self.window.stored();
        if !creators.is_empty()
            && (stored.unnamed
                || creators.iter().any(|&name| stored.named.contains(name))
                || !self.shows_every_run_of(&creators))
        {
            return None;
        }
        creators.extend(
            events
                .iter()
                .filter(|event| event.in_body && event.asks_about(key))
                .filter_map(|event| self.window.owner(point(event.offset))),
        );
        Some(Child {
            events,
            creators,
            removers: RefCell::default(),
        })
    }

    /// Whether the walk read each place the source writes the child's `name`:
    /// as the path of an interpreter operation, or as a command.
    fn reads_every_mention(&self, name: &str) -> bool {
        let events = &self.analyser.deferred_diagnostics.interp_events;
        mentions(&self.module.source, name).all(|at| {
            events
                .iter()
                .any(|event| holds(Span::new(event.offset, event.end), at))
                || self.sites.iter().any(|(_, span)| holds(*span, at))
                || self.names_a_command(at)
        })
    }

    fn names_a_command(&self, at: u32) -> bool {
        self.analyser
            .result
            .command_invocations
            .iter()
            .any(|invocation| holds(invocation.range, at))
    }

    /// Whether the source names each procedure that may run one of `creators`
    /// only where a call of it can be read.
    fn shows_every_run_of(&self, creators: &HashSet<&str>) -> bool {
        let hidden = self.hidden.get_or_init(|| {
            let mut hidden = Reach::default();
            hidden.named.extend(
                self.module
                    .procedures
                    .keys()
                    .filter(|name| !self.is_only_called(name))
                    .cloned(),
            );
            self.window.closed(hidden)
        });
        !creators.iter().any(|&name| hidden.named.contains(name))
    }

    /// Whether `callee` is the procedure the module shows, whenever it runs.
    fn stays_defined(&self, callee: &str) -> bool {
        !self.window.opaque()
            && !self.module.redefined_procedures.contains(callee)
            && self.is_only_called(callee)
    }

    /// Whether the source writes the name of `callee` only in its definition
    /// and in calls, which no `namespace path` or import sends elsewhere.
    fn is_only_called(&self, callee: &str) -> bool {
        let result = &self.analyser.result;
        let name = callee.rsplit("::").next().unwrap_or(callee);
        let definition = result.all_procs.get(callee).map(|proc| proc.name_span);
        result.namespace_paths.is_empty()
            && result.namespace_path_computed.is_empty()
            && !result.namespace_imports.iter().any(|import| {
                tcl_cmd_core::namespace::imported_command_candidate(&import.pattern, name).is_some()
            })
            && mentions(&self.module.source, name).all(|at| {
                definition.is_some_and(|span| holds(span, at)) || self.names_a_command(at)
            })
    }

    /// The innermost script that holds `site`.
    fn frame(&self, site: &PendingInterpEval) -> Frame<'a> {
        self.frame_around(site.span, site.in_body)
    }

    /// The innermost script that holds `at` and more, and runs in a body where
    /// `in_body` says so.
    fn frame_around(&self, at: Span, in_body: bool) -> Frame<'a> {
        let procedures = self.module.procedures.iter().map(|(name, procedure)| {
            let namespace = ExecutionNamespace::exact(procedure.execution_namespace.as_str());
            let frame = Frame {
                script: &procedure.body,
                in_place: None,
                holds: None,
                namespace,
                owner: Some(name.as_str()),
                in_body: true,
            };
            (procedure.span, frame)
        });
        let methods = self.module.methods.values().filter_map(|method| {
            let frame = Frame {
                script: &method.body,
                in_place: None,
                holds: None,
                namespace: method.execution_namespace.clone(),
                owner: None,
                in_body: true,
            };
            Some((method.span?, frame))
        });
        let units = self.module.body_units.iter().map(|(name, unit)| {
            let lambda = self.module.lambda_body_units.contains(name);
            let frame = Frame {
                script: &unit.body,
                in_place: (!lambda).then_some(unit.span),
                holds: None,
                namespace: ExecutionNamespace::exact(unit.execution_namespace.as_str()),
                owner: self.window.owner(unit.span),
                in_body,
            };
            (unit.span, frame)
        });
        procedures
            .chain(methods)
            .chain(units)
            .filter(|(span, _)| *span != at && span.start() <= at.start() && at.end() <= span.end())
            .min_by_key(|(span, _)| span.end() - span.start())
            .map_or_else(
                || Frame {
                    script: &self.module.top_level,
                    in_place: None,
                    holds: None,
                    namespace: ExecutionNamespace::exact(self.module.top_level_command_namespace()),
                    owner: None,
                    in_body: false,
                },
                |(_, frame)| frame,
            )
    }

    /// The script of `statement` that holds the command at `at`, where the
    /// statement surely starts it with nothing before it but constants.
    fn entered_body(&self, statement: &'a Statement, at: u32) -> Option<&'a Script> {
        let holding = |script: &&'a Script| {
            script
                .statements
                .iter()
                .any(|inner| holds(inner.span(), at))
        };
        match statement {
            Statement::Block { body, .. } => Some(body),
            Statement::If {
                clauses, else_body, ..
            } => {
                for clause in clauses {
                    if self.is_constant(&clause.condition)? {
                        return Some(&clause.body).filter(holding);
                    }
                }
                else_body.as_ref()
            }
            Statement::While {
                condition, body, ..
            } if self.is_constant(condition) == Some(true) => Some(body),
            Statement::For {
                init,
                condition,
                body,
                ..
            } => (init.statements.is_empty() && self.is_constant(condition) == Some(true))
                .then_some(body),
            Statement::Foreach {
                iterators,
                body,
                is_array_iteration: false,
                is_file_iteration: false,
                ..
            } => iterators
                .iter()
                .all(|iterator| {
                    let list = iterator.list_arg.trim();
                    !list.is_empty() && (iterator.list_braced || !list.contains(['$', '[', '\\']))
                })
                .then_some(body),
            Statement::Catch { body, raw_args, .. } => raw_args
                .iter()
                .skip(1)
                .all(|word| !word.contains('['))
                .then_some(body),
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => handlers
                .iter()
                .all(|handler| !handler.match_arg.contains('['))
                .then(|| finally_body.as_ref().filter(holding).unwrap_or(body)),
            Statement::Switch { .. } => self.selected_arm(statement),
            _ => None,
        }
        .filter(holding)
    }

    /// The script that a `switch` on a constant runs.
    fn selected_arm(&self, statement: &'a Statement) -> Option<&'a Script> {
        let Statement::Switch {
            subject,
            subject_braced,
            arms,
            default_body,
            ..
        } = statement
        else {
            return None;
        };
        if !subject_braced && subject.contains(['$', '[', '\\']) {
            return None;
        }
        let selection = statement_selection(self.registry, statement, subject)?;
        let &[Some(arm)] = selection.bodies.as_slice() else {
            return None;
        };
        arms.get(arm)
            .map_or(default_body.as_ref(), |arm| arm.body.as_ref())
    }

    /// Whether `statement` first runs a substituted `catch` whose script starts
    /// with the eval that names its child at `at`: `set r [catch {…}]`, or
    /// `if {[catch {…}]}`.
    fn catches_first(&self, statement: &Statement, at: u32) -> bool {
        let start = match statement {
            Statement::AssignValue { span, .. } => self
                .analyser
                .command_written_at(span.start())
                .filter(|command| command.texts.len() == 3 && !command.texts[1].contains('['))
                .and_then(|command| command.argv.get(2).copied())
                .filter(|value| value.kind == TokenType::Cmd)
                .map(|value| value.span.start()),
            Statement::If { clauses, .. } => clauses.first().and_then(|clause| {
                Some(clause.condition_base? + first_substitution(&clause.condition)?)
            }),
            _ => None,
        };
        start
            .filter(|&start| self.module.source.as_bytes().get(start as usize) == Some(&b'['))
            .and_then(|start| self.caught_script(start + 1))
            .and_then(|script| self.hooked_command(script, AnalyserHookId::InterpEval))
            .is_some_and(|eval| {
                // `[catch {interp eval c {}}]` only asks whether `c` exists.
                let asks = eval
                    .texts
                    .last()
                    .is_none_or(|script| script.trim().is_empty());
                !asks && eval.argv.iter().any(|word| word.span.start() == at)
            })
    }

    /// Where the script of the `catch` at `start` begins, when nothing runs
    /// before it.
    fn caught_script(&self, start: u32) -> Option<u32> {
        let catch = self.hooked_command(start, AnalyserHookId::Catch)?;
        let script = catch.argv.get(1).filter(|word| {
            word.kind == TokenType::Str
                && catch.texts.iter().skip(2).all(|word| !word.contains('['))
        })?;
        let body = script.span.start() + 1;
        let text = self.module.source.get(body as usize..)?;
        let indent = text.len() - text.trim_start().len();
        Some(body + u32::try_from(indent).ok()?)
    }

    /// The command at `start`, when the registry gives it `hook`.
    fn hooked_command(&self, start: u32, hook: AnalyserHookId) -> Option<SegmentedCommand> {
        let command = self.analyser.command_written_at(start)?;
        let identities = &self.analyser.head_identities;
        let head = identities.head_words(command.name(), start).resolved;
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        self.registry
            .resolve_call(head, &args, None)
            .is_some_and(|call| call.analyser_hook == Some(hook))
            .then_some(command)
    }

    fn is_constant(&self, condition: &ExprNode) -> Option<bool> {
        constant_condition(condition, FoldPolicy::from_registry(self.registry))
    }

    /// The script `statement` runs, where it is a `namespace eval`.
    fn namespace_script(&self, statement: &Statement) -> Option<Frame<'a>> {
        let (Statement::Call { .. } | Statement::Barrier { .. }) = statement else {
            return None;
        };
        let span = statement.span();
        self.module
            .body_units
            .iter()
            .filter(|(name, _)| !self.module.lambda_body_units.contains(*name))
            .find(|(_, unit)| self.runs_in_its_place(span, unit.span))
            .map(|(_, unit)| Frame {
                script: &unit.body,
                in_place: Some(unit.span),
                holds: None,
                namespace: ExecutionNamespace::exact(unit.execution_namespace.as_str()),
                owner: self.window.owner(unit.span),
                in_body: self.window.owner(unit.span).is_some(),
            })
    }

    /// Whether `statement` is the `namespace eval` that holds the eval.
    fn is_namespace_eval(&self, statement: &Statement, frame: &Frame<'a>) -> bool {
        matches!(
            statement,
            Statement::Call { .. } | Statement::Barrier { .. }
        ) && frame
            .holds
            .is_some_and(|script| self.runs_in_its_place(statement.span(), script))
    }

    /// Whether the command at `command` is the one that takes the script at
    /// `script`, and none of its words is substituted.
    fn runs_in_its_place(&self, command: Span, script: Span) -> bool {
        command.start() <= script.start()
            && script.end() <= command.end() + 1
            && self
                .module
                .source
                .get(command.start() as usize..script.start().saturating_sub(1) as usize)
                .is_some_and(|words| !words.contains(['[', '{']))
    }

    /// What `statement` runs by itself.
    fn reach(&self, statement: &'a Statement, frame: &Frame<'a>) -> Rc<Reach> {
        let address = std::ptr::from_ref(statement);
        if let Some(reach) = self.reaches.borrow().get(&address) {
            return Rc::clone(reach);
        }
        let reach = Rc::new(self.window.statement(statement, &frame.namespace));
        self.reaches.borrow_mut().insert(address, Rc::clone(&reach));
        reach
    }

    /// Whether `statement` only runs commands one after the other, with no
    /// condition, loop or `catch` around any of them.
    fn is_plain(&self, statement: &Statement) -> bool {
        let mut statements = 0;
        crate::ir::for_each_statement(
            &Script {
                statements: vec![statement.clone()],
                ..Script::default()
            },
            &mut |_| statements += 1,
        );
        let own = match statement {
            Statement::Call {
                command,
                canonical_command,
                args,
                foreach_groups: None,
                ..
            }
            | Statement::Barrier {
                command,
                canonical_command,
                args,
                ..
            } => {
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                !self.takes_a_script(canonical_command.as_deref().unwrap_or(command), &args)
            }
            Statement::AssignConst { .. }
            | Statement::AssignValue { .. }
            | Statement::AssignExpr { .. }
            | Statement::ExprEval { .. }
            | Statement::Incr { .. }
            | Statement::Return { .. } => true,
            _ => false,
        };
        own && statements == 1
            && crate::ir_helpers::evaluated_command_substitutions(statement, self.registry)
                .all_commands_flagging_in_frame()
                .all(|(words, in_frame)| {
                    let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
                    !in_frame
                        && texts
                            .split_first()
                            .is_none_or(|(head, args)| !self.takes_a_script(head, args))
                })
    }

    /// Whether the command runs a script of its words in this interpreter.
    fn takes_a_script(&self, head: &str, args: &[&str]) -> bool {
        let defines = self
            .registry
            .invocation_traits(head, args, None)
            .contains(Traits::DEFINES_PROCEDURE);
        let enters_a_child = self
            .registry
            .resolve_call(head, args, None)
            .is_some_and(|call| call.analyser_hook == Some(AnalyserHookId::InterpEval));
        !defines
            && !enters_a_child
            && [
                ArgRole::Body,
                ArgRole::CommandPrefix,
                ArgRole::LambdaLiteral,
            ]
            .into_iter()
            .any(|role| {
                !self
                    .registry
                    .arg_indices_for_role(head, args, role)
                    .is_empty()
            })
    }
}

impl<'a> Proof<'a, '_> {
    fn absent_at(&self, site: &PendingInterpEval) -> bool {
        let mut frame = self.deletions.frame(site);
        let mut at = site.span.start();
        if frame.in_body != site.in_body {
            return false;
        }
        loop {
            match self.removed_before(frame.script, &frame, at) {
                Some(false) => {}
                known => return known == Some(true),
            }
            let Some(span) = frame.in_place else {
                return false;
            };
            at = span.start();
            frame = self.deletions.frame_around(span, frame.in_body);
            frame.holds = Some(span);
        }
    }

    /// Whether `script`, from its start to the command at `at`, removes the
    /// child. `None` leaves the eval alone.
    fn removed_before(&self, script: &'a Script, frame: &Frame<'a>, at: u32) -> Option<bool> {
        let index = script
            .statements
            .iter()
            .position(|statement| holds(statement.span(), at))?;
        let statement = &script.statements[index];
        if self.deletions.is_plain(statement) || self.deletions.catches_first(statement, at) {
            match self.step_to(statement, frame, at) {
                Step::Removes => return Some(true),
                Step::Unknown => return None,
                Step::Keeps => {}
            }
        } else if let Some(body) = self.deletions.entered_body(statement, at) {
            if self.may_create_around(statement, body, frame)
                || self.may_create_before_finally(statement, body, frame)
            {
                return None;
            }
            let inner = frame.within(statement, body);
            if self.removed_before(body, &inner, at)? {
                return Some(true);
            }
        } else if !self.deletions.is_namespace_eval(statement, frame) {
            return None;
        }
        self.removed_by_all(&script.statements[..index], frame)
    }

    /// Whether `statements` leave no child. `None` leaves the eval alone.
    fn removed_by_all(&self, statements: &'a [Statement], frame: &Frame<'a>) -> Option<bool> {
        for statement in statements.iter().rev() {
            if self.evaluates_child(statement) {
                return None;
            }
            match self.step(statement, frame) {
                Step::Removes => return Some(true),
                Step::Keeps if self.deletions.is_plain(statement) => {}
                _ => return None,
            }
        }
        Some(false)
    }

    /// Whether `statement` may create the child, or ask about it, before it
    /// starts `body` or, in a loop, before it starts it again.
    fn may_create_around(
        &self,
        statement: &'a Statement,
        body: &Script,
        frame: &Frame<'a>,
    ) -> bool {
        if is_loop(statement) {
            return self.may_create_by_call(&self.reach(statement, frame))
                || self
                    .events_in(statement, frame)
                    .any(|event| !event.deletes(self.key));
        }
        let held = |at| body.statements.iter().any(|inner| holds(inner.span(), at));
        self.events_in(statement, frame)
            .any(|event| !event.deletes(self.key) && !held(event.offset))
    }

    /// Whether `body` is the `finally` script of `statement`, and a script that
    /// runs before it may create the child by a call or has met its absence.
    fn may_create_before_finally(
        &self,
        statement: &'a Statement,
        body: &Script,
        frame: &Frame<'a>,
    ) -> bool {
        let Statement::Try {
            body: tried,
            handlers,
            finally_body: Some(finally),
            ..
        } = statement
        else {
            return false;
        };
        std::ptr::eq(finally, body)
            && std::iter::once(tried)
                .chain(handlers.iter().map(|handler| &handler.body))
                .flat_map(|script| &script.statements)
                .any(|earlier| {
                    self.evaluates_child(earlier)
                        || self.may_create_by_call(&self.reach(earlier, frame))
                })
    }

    /// Whether `statement` surely runs a script that leaves no child: the first
    /// branch of a constant `if`, or the script of a `namespace eval`.
    fn removes_in_a_body(&self, statement: &'a Statement, frame: &Frame<'a>) -> bool {
        let deletions = self.deletions;
        if let Statement::If { clauses, .. } = statement {
            return clauses.first().is_some_and(|clause| {
                deletions.is_constant(&clause.condition) == Some(true)
                    && self.removed_by_all(&clause.body.statements, frame) == Some(true)
            });
        }
        deletions.namespace_script(statement).is_some_and(|inner| {
            self.removed_by_all(&inner.script.statements, &inner) == Some(true)
        })
    }

    fn evaluates_child(&self, statement: &Statement) -> bool {
        self.deletions
            .sites
            .iter()
            .any(|(key, span)| key == self.key && holds(statement.span(), span.start()))
    }

    /// What `statement` does to the child before it reaches the eval at `at`.
    /// A loop may run what it holds after the eval first, so only a creation
    /// that surely runs once, after the eval, is set aside.
    fn step_to(&self, statement: &'a Statement, frame: &Frame<'a>, at: u32) -> Step {
        if self.may_create_by_call(&self.reach(statement, frame)) {
            return Step::Unknown;
        }
        let deleted = self
            .events_in(statement, frame)
            .filter(|event| event.offset < at && event.deletes(self.key))
            .map(|event| event.offset)
            .max();
        self.after(
            deleted,
            self.events_in(statement, frame).filter(|event| {
                event.offset < at || event.creates(self.key) != Some(InterpreterExecution::Definite)
            }),
        )
    }

    fn step(&self, statement: &'a Statement, frame: &Frame<'a>) -> Step {
        if self.removes_in_a_body(statement, frame) {
            return Step::Removes;
        }
        let deleted = self
            .events_in(statement, frame)
            .filter(|event| event.deletes(self.key))
            .map(|event| event.offset)
            .max();
        let events = self.after(deleted, self.events_in(statement, frame));
        let own = self.deletions.reach(statement, frame);
        if events == Step::Keeps
            && !own.unnamed
            && own.named.len() == 1
            && self
                .sure_call(statement, frame)
                .is_some_and(|callee| own.named.contains(&callee) && self.removed_by(&callee))
        {
            return Step::Removes;
        }
        if self.may_create_by_call(&self.reach(statement, frame)) {
            return Step::Unknown;
        }
        events
    }

    /// What `events` leave of the child, the last deletion at `deleted`.
    fn after<'e>(
        &self,
        deleted: Option<u32>,
        events: impl Iterator<Item = &'e InterpEvent>,
    ) -> Step {
        for event in events {
            if event.asks_about(self.key) && deleted.is_none_or(|at| event.offset > at) {
                return Step::Unknown;
            }
            let Some(execution) = event.creates(self.key) else {
                continue;
            };
            if deleted.is_none_or(|at| event.offset > at || !execution.is_definite()) {
                return Step::Unknown;
            }
        }
        if deleted.is_some() {
            Step::Removes
        } else {
            Step::Keeps
        }
    }

    /// Whether `callee` leaves no child on every normal return: a statement of
    /// its body removes the child, nothing later may create one, and nothing
    /// up to it may return.
    fn removed_by(&self, callee: &str) -> bool {
        if let Some(&known) = self.child.removers.borrow().get(callee) {
            return known;
        }
        self.child
            .removers
            .borrow_mut()
            .insert(callee.to_owned(), false);
        let removes = self.prove_removal(callee);
        self.child
            .removers
            .borrow_mut()
            .insert(callee.to_owned(), removes);
        removes
    }

    fn prove_removal(&self, callee: &str) -> bool {
        let module = self.deletions.module;
        let Some((name, procedure)) = module.procedures.get_key_value(callee) else {
            return false;
        };
        if module.redefined_procedures.contains(callee) {
            return false;
        }
        let frame = Frame {
            script: &procedure.body,
            in_place: None,
            holds: None,
            namespace: ExecutionNamespace::exact(procedure.execution_namespace.as_str()),
            owner: Some(name.as_str()),
            in_body: true,
        };
        let statements = &procedure.body.statements;
        for (index, statement) in statements.iter().enumerate().rev() {
            match self.step(statement, &frame) {
                Step::Keeps => {}
                Step::Unknown => return false,
                Step::Removes => {
                    return statements[..=index].iter().all(|earlier| {
                        let reach = self.reach(earlier, &frame);
                        !reach.returns && !reach.unnamed
                    });
                }
            }
        }
        false
    }

    /// The procedure of the module `statement` surely calls: its own command,
    /// or one a word of it substitutes.
    fn sure_call(&self, statement: &Statement, frame: &Frame<'a>) -> Option<String> {
        let window = &self.deletions.window;
        let named = |head: &str| {
            let at = statement.span().start();
            let identities = &self.deletions.analyser.head_identities;
            (identities.head_words(head, at).resolved == head)
                .then(|| window.target(head, &frame.namespace))
                .flatten()
                .filter(|callee| self.deletions.stays_defined(callee))
        };
        match statement {
            Statement::Call {
                command,
                foreach_groups: None,
                ..
            } if named(command).is_some() => return named(command),
            Statement::Call {
                foreach_groups: None,
                ..
            }
            | Statement::AssignValue { .. }
            | Statement::AssignExpr { .. }
            | Statement::ExprEval { .. }
            | Statement::Return { .. } => {}
            _ => return None,
        }
        crate::ir_helpers::evaluated_command_substitutions(statement, self.deletions.registry)
            .commands
            .iter()
            .filter_map(|words| words.first())
            .filter(|head| !head.substituted && !head.expanded)
            .find_map(|head| named(&head.text))
    }

    fn reach(&self, statement: &'a Statement, frame: &Frame<'a>) -> Reach {
        let own = self.deletions.reach(statement, frame);
        self.deletions.window.closed(Reach::clone(&own))
    }

    fn may_create_by_call(&self, reach: &Reach) -> bool {
        reach.unnamed
            || self
                .child
                .creators
                .iter()
                .any(|&name| reach.named.contains(name))
    }

    /// The child's events `statement` runs itself.
    fn events_in<'e>(
        &'e self,
        statement: &Statement,
        frame: &'e Frame<'a>,
    ) -> impl Iterator<Item = &'e InterpEvent> + 'e {
        let span = statement.span();
        self.child.events.iter().copied().filter(move |event| {
            holds(span, event.offset)
                && event.in_body == frame.in_body
                && self.deletions.window.owner(point(event.offset)) == frame.owner
        })
    }
}

/// Where the command substitution that an expression always runs first begins,
/// in the text of the expression.
fn first_substitution(expression: &ExprNode) -> Option<u32> {
    match expression {
        ExprNode::Command { start, .. } => Some(*start),
        ExprNode::Unary { operand, .. } => first_substitution(operand),
        ExprNode::Binary { left, .. } => first_substitution(left),
        ExprNode::Ternary { condition, .. } => first_substitution(condition),
        _ => None,
    }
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

const fn point(at: u32) -> Span {
    Span::new(at, at)
}

/// Each place `text` writes `name` as a word of its own, outside a line that
/// starts as a comment.
fn mentions<'t>(text: &'t str, name: &'t str) -> impl Iterator<Item = u32> + 't {
    let in_a_name = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name)
        .filter(move |&(at, _)| {
            let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
            !name.is_empty()
                && !text[..at].ends_with(in_a_name)
                && !text[at + name.len()..].starts_with(in_a_name)
                && !text[line..].trim_start().starts_with('#')
        })
        .filter_map(|(at, _)| u32::try_from(at).ok())
}
