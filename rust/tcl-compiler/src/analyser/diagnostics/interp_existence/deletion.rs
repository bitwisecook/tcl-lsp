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
//! removed the child on every normal return. A statement that may create the
//! child, or may run code no name shows, ends the proof. Every answer short
//! of that proof leaves the eval alone. So does a question about the child
//! between the two, since the eval may then run only where one exists.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use tcl_lexer::Span;
use tcl_registry::CommandRegistry;

use crate::analyser::Analyser;
use crate::analyser::state::{InterpEvent, InterpreterExecution, PendingInterpEval};
use crate::interprocedural::{Reach, RunWindow};
use crate::ir::{ExecutionNamespace, Module, Script, Statement};

pub(super) struct Deletions<'a> {
    analyser: &'a Analyser,
    module: &'a Module,
    registry: &'a CommandRegistry,
    window: RunWindow<'a>,
}

/// A script whose statements run in order in one frame.
struct Frame<'a> {
    script: &'a Script,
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

/// The proof for one child.
struct Child<'a, 'd> {
    deletions: &'d Deletions<'a>,
    key: &'d str,
    events: Vec<&'d InterpEvent>,
    /// The procedures whose own bodies may create the child or ask about it.
    creators: HashSet<&'a str>,
    /// Whether each procedure leaves no child on return; `false` while the
    /// proof of a recursive one is open.
    removers: RefCell<HashMap<String, bool>>,
}

impl<'a> Deletions<'a> {
    pub(super) fn of(
        analyser: &'a Analyser,
        module: &'a Module,
        registry: &'a CommandRegistry,
    ) -> Self {
        Self {
            analyser,
            module,
            registry,
            window: RunWindow::of(module, registry),
        }
    }

    pub(super) fn precede(&self, site: &PendingInterpEval) -> bool {
        !site.deferred
            && self
                .child(&site.key)
                .is_some_and(|child| child.absent_at(site))
    }

    /// `None` where a creation may run at a time the module does not show.
    fn child<'d>(&'d self, key: &'d str) -> Option<Child<'a, 'd>> {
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
            && (stored.unnamed || creators.iter().any(|&name| stored.named.contains(name)))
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
            deletions: self,
            key,
            events,
            creators,
            removers: RefCell::default(),
        })
    }

    /// Whether a `namespace import` may give `callee`'s name another command.
    fn import_may_replace(&self, callee: &str) -> bool {
        let name = callee.rsplit("::").next().unwrap_or(callee);
        self.analyser.result.namespace_imports.iter().any(|import| {
            tcl_cmd_core::namespace::imported_command_candidate(&import.pattern, name).is_some()
        })
    }

    /// The scripts that hold `site`, innermost first, out to the start of the
    /// procedure or load that runs it.
    fn frames(&self, site: &PendingInterpEval) -> Vec<Frame<'a>> {
        let at = site.span;
        let holds = |span: Span| span.start() <= at.start() && at.end() <= span.end();
        let procedures = self.module.procedures.iter().map(|(name, procedure)| {
            let namespace = ExecutionNamespace::exact(procedure.execution_namespace.as_str());
            let frame = Frame {
                script: &procedure.body,
                namespace,
                owner: Some(name.as_str()),
                in_body: true,
            };
            (procedure.span, frame, true)
        });
        let methods = self.module.methods.values().filter_map(|method| {
            let frame = Frame {
                script: &method.body,
                namespace: method.execution_namespace.clone(),
                owner: None,
                in_body: true,
            };
            Some((method.span?, frame, true))
        });
        let units = self.module.body_units.iter().map(|(name, unit)| {
            let owner = self.window.owner(unit.span);
            let frame = Frame {
                script: &unit.body,
                namespace: ExecutionNamespace::exact(unit.execution_namespace.as_str()),
                owner,
                in_body: site.in_body,
            };
            let starts = self.module.lambda_body_units.contains(name);
            (unit.span, frame, starts)
        });
        let mut holding: Vec<_> = procedures
            .chain(methods)
            .chain(units)
            .filter(|(span, ..)| holds(*span))
            .collect();
        holding.sort_by_key(|(span, ..)| span.end() - span.start());
        let mut frames = Vec::new();
        for (_, frame, starts) in holding {
            frames.push(frame);
            if starts {
                return frames;
            }
        }
        if !site.in_body {
            frames.push(Frame {
                script: &self.module.top_level,
                namespace: ExecutionNamespace::exact(self.module.top_level_command_namespace()),
                owner: None,
                in_body: false,
            });
        }
        frames
    }
}

impl<'a> Child<'a, '_> {
    fn absent_at(&self, site: &PendingInterpEval) -> bool {
        for frame in self.deletions.frames(site) {
            if frame.in_body != site.in_body {
                return false;
            }
            let statements = &frame.script.statements;
            let Some(index) = statements
                .iter()
                .position(|statement| holds(statement.span(), site.span.start()))
            else {
                return false;
            };
            match self.step_to(&statements[index], &frame, site.span.start()) {
                Step::Removes => return true,
                Step::Unknown => return false,
                Step::Keeps => {}
            }
            for statement in statements[..index].iter().rev() {
                match self.step(statement, &frame) {
                    Step::Removes => return true,
                    Step::Unknown => return false,
                    Step::Keeps => {}
                }
            }
        }
        false
    }

    /// What `statement` does to the child before it reaches the eval at `at`.
    /// A loop may run what it holds after the eval first, so only a creation
    /// that surely runs once, after the eval, is set aside.
    fn step_to(&self, statement: &Statement, frame: &Frame<'a>, at: u32) -> Step {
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

    fn step(&self, statement: &Statement, frame: &Frame<'a>) -> Step {
        let deleted = self
            .events_in(statement, frame)
            .filter(|event| event.deletes(self.key))
            .map(|event| event.offset)
            .max();
        let events = self.after(deleted, self.events_in(statement, frame));
        let own = self.deletions.window.statement(statement, &frame.namespace);
        if events == Step::Keeps
            && !own.unnamed
            && own.named.len() == 1
            && self
                .sure_call(statement, frame)
                .is_some_and(|callee| own.named.contains(&callee) && self.removed_by(&callee))
        {
            return Step::Removes;
        }
        if self.may_create_by_call(&self.deletions.window.closed(own)) {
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
        if let Some(&known) = self.removers.borrow().get(callee) {
            return known;
        }
        self.removers.borrow_mut().insert(callee.to_owned(), false);
        let removes = self.prove_removal(callee);
        self.removers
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
                .filter(|callee| !self.deletions.import_may_replace(callee))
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

    fn reach(&self, statement: &Statement, frame: &Frame<'a>) -> Reach {
        let window = &self.deletions.window;
        window.closed(window.statement(statement, &frame.namespace))
    }

    fn may_create_by_call(&self, reach: &Reach) -> bool {
        reach.unnamed || self.creators.iter().any(|&name| reach.named.contains(name))
    }

    /// The child's events `statement` runs itself.
    fn events_in<'e>(
        &'e self,
        statement: &Statement,
        frame: &'e Frame<'a>,
    ) -> impl Iterator<Item = &'e InterpEvent> + 'e {
        let span = statement.span();
        self.events.iter().copied().filter(move |event| {
            holds(span, event.offset)
                && event.in_body == frame.in_body
                && self.deletions.window.owner(point(event.offset)) == frame.owner
        })
    }
}

const fn holds(span: Span, at: u32) -> bool {
    span.start() <= at && at < span.end()
}

const fn point(at: u32) -> Span {
    Span::new(at, at)
}
