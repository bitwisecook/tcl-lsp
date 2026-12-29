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

//! What a loop may run before it reaches a load-time `interp eval`.
//!
//! A command written after the eval in the same loop runs before the eval of
//! the next pass. It counts only where the first pass may leave the eval out,
//! because an eval that the first pass runs has already failed. A `continue`
//! before the eval leaves out the commands after it too.

use tcl_lexer::Span;
use tcl_registry::CommandRegistry;

use crate::analyser::state::PendingInterpEval;
use crate::ir::{Module, Script, Statement};
use crate::tcl_expr_eval::{FoldPolicy, constant_condition};

/// The end of the outermost loop that may start another pass before it first
/// reaches the eval. One that deletes the child on the way to the eval keeps
/// nothing an earlier pass created.
pub(super) fn repeated_until(
    module: &Module,
    registry: &CommandRegistry,
    site: &PendingInterpEval,
) -> Option<u32> {
    let at = site.span.start();
    let mut units: Vec<_> = module
        .body_units
        .values()
        .filter(|unit| holds(unit.span, at))
        .collect();
    units.sort_by_key(|unit| unit.span.end() - unit.span.start());
    let mut path = Path {
        registry,
        at,
        deleted_at: site.deleted_in_branch,
        first_pass: true,
        until: None,
    };
    for script in units.iter().map(|unit| &unit.body) {
        path.climb(script);
    }
    path.climb(&module.top_level);
    path.until
}

/// The way out from the eval to the start of the file.
struct Path<'a> {
    registry: &'a CommandRegistry,
    at: u32,
    deleted_at: Option<u32>,
    /// Whether the first pass of a loop around it reaches the eval.
    first_pass: bool,
    until: Option<u32>,
}

impl Path<'_> {
    fn climb(&mut self, script: &Script) {
        let holding = |statement: &&Statement| holds(statement.span(), self.at);
        if let Some(statement) = script.statements.iter().find(holding) {
            self.climb_out_of(statement);
        }
    }

    fn climb_out_of(&mut self, statement: &Statement) {
        match statement {
            Statement::Block { body, .. }
            | Statement::UpFrame { body, .. }
            | Statement::Catch { body, .. } => self.climb(body),
            Statement::While { body, .. } | Statement::Foreach { body, .. } => {
                self.climb(body);
                self.leave_loop(statement);
            }
            Statement::For {
                init,
                next,
                next_span,
                body,
                ..
            } => {
                self.climb(body);
                self.climb(next);
                self.first_pass &= !holds(*next_span, self.at);
                if !init.statements.iter().any(|s| holds(s.span(), self.at)) {
                    self.leave_loop(statement);
                }
            }
            Statement::If {
                clauses, else_body, ..
            } => {
                let policy = FoldPolicy::from_registry(self.registry);
                let mut selected = true;
                for clause in clauses {
                    let value = constant_condition(&clause.condition, policy);
                    if self.holds_it(&clause.body) {
                        self.climb(&clause.body);
                        self.first_pass &= selected && value == Some(true);
                    }
                    selected &= value == Some(false);
                }
                if let Some(body) = else_body.as_ref().filter(|body| self.holds_it(body)) {
                    self.climb(body);
                    self.first_pass &= selected;
                }
            }
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                self.climb(body);
                if let Some(body) = finally_body {
                    self.climb(body);
                }
                for handler in handlers {
                    if self.holds_it(&handler.body) {
                        self.climb(&handler.body);
                        self.first_pass = false;
                    }
                }
            }
            Statement::Switch {
                arms, default_body, ..
            } => {
                let bodies = arms.iter().filter_map(|arm| arm.body.as_ref());
                for body in bodies.chain(default_body) {
                    if self.holds_it(body) {
                        self.climb(body);
                        self.first_pass = false;
                    }
                }
            }
            _ => {}
        }
    }

    fn leave_loop(&mut self, statement: &Statement) {
        let deletes = self
            .deleted_at
            .is_some_and(|at| holds(statement.span(), at));
        if !self.first_pass && !deletes {
            self.until = Some(statement.span().end());
        }
    }

    fn holds_it(&self, script: &Script) -> bool {
        script
            .statements
            .iter()
            .any(|statement| holds(statement.span(), self.at))
    }
}

const fn holds(span: Span, at: u32) -> bool {
    span.start() <= at && at < span.end()
}
