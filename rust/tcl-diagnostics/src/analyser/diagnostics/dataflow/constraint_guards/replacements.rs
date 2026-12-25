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

//! Which registration of a constraint is certain to have replaced the earlier ones.

use super::conditions::{Operands, Reached};
use super::{Call, Certain, Definer, Guards, Index, Registration, Role, Sure, is_braced};
use rustc_hash::FxHashSet;
use std::rc::Rc;
use tcl_expr::ast::ExprNode;
use tcl_lexer::Span;
use tcl_registry::ArgRole;
use tcl_registry::body_execution::{BodyExecutionSelection, BodyExecutionSpec};
use tcl_registry::invocation_words::InvocationArguments;
use tcl_registry::spec::CommandSpec;
use tcl_source::segment::SegmentedCommand;

/// A call of a command of the document's own that is certain to run, and
/// ends the document if it fails.
pub(super) struct SureCall {
    pub(super) call: Call,
    pub(super) span: Span,
    /// How many commands had been given their order when it ran.
    pub(super) order: usize,
}

impl<'a> Guards<'a> {
    /// Drop from `found` what one of them is certain to have replaced by `at`,
    /// outside any procedure. The names of those in `unsure` may be others.
    pub(super) fn drop_replaced(
        &self,
        found: &mut Vec<Registration<'a>>,
        unsure: &FxHashSet<usize>,
        at: u32,
    ) {
        let index = self.index();
        // Where each was made for certain, in the order they were.
        let made = |id: usize| {
            let definer = &index.definers[id];
            if definer.is_sure() {
                Some(((definer.order, 0), definer.command.end()))
            } else {
                let call = self.sure_call_of(id, at)?;
                Some(((call.order, definer.order), call.span.end()))
            }
        };
        let last = found
            .iter()
            .filter(|(id, value)| value.is_some() && !unsure.contains(id))
            .filter_map(|&(id, _)| made(id).map(|(order, end)| (order, id, end)))
            .max();
        let Some(((order, _), last, replaced)) = last else {
            return;
        };
        let called = !index.definers[last].is_sure();
        let procedure = |id: usize| index.procedure_of(index.definers[id].scope);
        found.retain(|&(id, _)| {
            let definer = &index.definers[id];
            if index.is_deferred(definer.scope) {
                (called
                    && procedure(id) == procedure(last)
                    && definer.order >= index.definers[last].order)
                    || self.may_be_called(definer.scope, replaced, at)
            } else {
                definer.order > order || (!called && definer.order == order)
            }
        });
    }

    /// The last call before `at` certain to make registration `id`, which a
    /// procedure does before anything could make it return.
    fn sure_call_of(&self, id: usize, at: u32) -> Option<&SureCall> {
        let index = self.index();
        let definer = &index.definers[id];
        let scope = &index.scopes[definer.scope?];
        let procedure = scope.procedure?;
        if !definer.leads
            || !definer.is_sure_there()
            || scope.command != index.definers[procedure].command
        {
            return None;
        }
        index
            .calls
            .iter()
            .filter(|call| {
                call.span.end() <= at
                    && index.called_at(&call.call, call.span.start()) == [procedure]
            })
            .max_by_key(|call| call.order)
    }

    /// Index what `command` does in scripts that are not scopes of their own:
    /// the registrations in a test's body, and in an expression written with
    /// escapes, or the call it is of one of the document's own commands.
    /// `definer` is what `command` is.
    pub(super) fn define_within(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        words: &[Span],
        definer: &Definer,
        out: &mut Index,
    ) {
        let Some(spec) = spec else {
            if definer.is_sure() {
                let call = (Rc::clone(&definer.namespace), command.texts[0].clone());
                out.record_call(definer.scope, call, definer.command);
            }
            return;
        };
        let from = out.definers.len();
        if let Some(BodyExecutionSpec::CapturedLifecycle(contract)) = spec.body_execution {
            let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
            let arguments = InvocationArguments::literals(&args);
            if let BodyExecutionSelection::CapturedLifecycle(phases) = contract.select(arguments)
                && let Some(body) = phases.body.filter(|body| body.list_element.is_none())
                && is_braced(command, body.argument + 1)
            {
                let sure = definer.is_sure()
                    && phases.setup.is_none()
                    && contract.constraint_argument(arguments).is_none();
                let start = words[body.argument + 1].start() + 1;
                self.define_in_body(args[body.argument], start, sure, definer, out);
            }
        } else {
            self.define_in_expression(command, words, definer, out);
        }
        out.order(from..out.definers.len());
    }

    fn define_in_body(
        &self,
        body: &str,
        start: u32,
        mut sure: bool,
        around: &Definer,
        out: &mut Index,
    ) {
        for command in self.commands(body, start) {
            let end = self.command_end(&command);
            let words = super::word_spans(&command, end);
            let found = words
                .split_first()
                .and_then(|(head, args)| self.registration(&command, args, head.start()));
            let Some((spec, role)) = found else {
                // It may fail, and end the body.
                sure = false;
                continue;
            };
            let mut definer = around.clone();
            definer.command = Span::new(command.span.start(), end);
            definer.role = role;
            definer.sure = if sure { Sure::Always } else { Sure::No };
            self.define(Some(spec), &command, definer, out);
        }
    }

    /// The commands of a quoted expression, as its escapes leave them.
    fn define_in_expression(
        &self,
        command: &SegmentedCommand,
        words: &[Span],
        around: &Definer,
        out: &mut Index,
    ) {
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let expressions =
            self.registry
                .arg_indices_for_role(&command.texts[0], &args, ArgRole::Expr);
        let Some(&first) = expressions.first().filter(|&&index| index < args.len()) else {
            return;
        };
        let (text, literal) = self.name_word(command, first + 1);
        if !literal || is_braced(command, first + 1) || !args[first].contains('\\') {
            return;
        }
        let word = words[first + 1];
        let spelled = self.slice(word);
        let expr = tcl_expr::expr::parser::parse_expr_for_profile(&text, self.registry.profile());
        for (operand, reached) in Operands::of(&expr, Reached::Always, self.registry).found {
            let ExprNode::Command { text, .. } = operand else {
                continue;
            };
            let Some(inner) = self.bracketed_command(text) else {
                continue;
            };
            // A value the escapes change has no span of its own.
            let spans: Vec<_> = inner
                .args()
                .iter()
                .map_while(|arg| {
                    let at = u32::try_from(spelled.rfind(arg.as_str())?).ok()?;
                    let end = at + u32::try_from(arg.len()).ok()?;
                    Some(Span::new(word.start() + at, word.start() + end))
                })
                .collect();
            let Some((spec, role)) = self.registration(&inner, &spans, word.start()) else {
                continue;
            };
            let mut definer = around.clone();
            definer.role = role;
            if reached != Reached::Always {
                definer.sure = Sure::No;
            }
            self.define(Some(spec), &inner, definer, out);
        }
    }

    /// What `command` is if it registers a constraint, given its `args`' spans.
    fn registration(
        &self,
        command: &SegmentedCommand,
        args: &[Span],
        at: u32,
    ) -> Option<(&'a CommandSpec, Role)> {
        let head = command.texts.first()?;
        let spec = self.builtin(head, at)?;
        let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let role = self.role(Some(spec), head, args, &texts);
        matches!(role, Role::Constraint(Some(_))).then_some((spec, role))
    }
}

impl Index {
    /// Record that `call` runs in `scope`, if nothing there would catch its
    /// failure.
    pub(super) fn record_call(&mut self, scope: Option<usize>, call: Call, span: Span) {
        let uncaught = self
            .scopes_of(scope)
            .all(|scope| matches!(self.scopes[scope].certain, Certain::All | Certain::Eager));
        if uncaught {
            let order = self.ran;
            self.calls.push(SureCall { call, span, order });
        }
    }
}
