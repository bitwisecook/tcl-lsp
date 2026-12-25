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

//! The names a script writes on every path that completes it.
//!
//! A `[…]` in a statement's words may hold an `if`, a `switch` or a loop, whose
//! body need not run. [`certain_writes`] tells the writes that nothing can
//! skip from those that may leave the name as it was.

use std::collections::BTreeSet;

use tcl_registry::{CommandRegistry, InterpreterScope, ScriptTiming};

use crate::command_binding::ReboundBuiltins;
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::expr_ast::ExprNode;
use crate::ir::{ForeachIterator, IfClause, Script, Statement, SwitchArm, SwitchMode};
use crate::ir_helpers::{WordStep, expression_word_steps, statement_word_steps};

type Names = BTreeSet<String>;

/// What a script has written where it ends.
#[derive(Default)]
struct Outcome {
    /// Where it completes, or as far as it gets where it never does.
    names: Names,
    /// Where it leaves early (`break`, `return`), when some path does.
    left: Option<Names>,
    /// It never completes normally.
    stops: bool,
}

impl Outcome {
    /// Run `next` after this.
    fn then(&mut self, next: Self) {
        let written = &self.names;
        let left = next
            .left
            .map(|names| names.union(written).cloned().collect());
        self.left = both(self.left.take(), left);
        self.names.extend(next.names);
        self.stops = next.stops;
    }

    /// What is written however it ends.
    fn anyhow(self) -> Names {
        let ends = if self.stops {
            None
        } else {
            Some(self.names.clone())
        };
        both(ends, self.left).unwrap_or(self.names)
    }
}

/// The names in both, of the two that there are.
fn both(one: Option<Names>, other: Option<Names>) -> Option<Names> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.intersection(&other).cloned().collect()),
        (one, other) => one.or(other),
    }
}

/// The names the scripts among `steps` write on every path on. A command that
/// may be a replaced builtin is taken to write nothing.
pub(crate) fn certain_writes(
    steps: &[WordStep],
    rebound: &ReboundBuiltins,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let walk = Walk {
        registry,
        rebound,
        source: "",
        depth: 0,
    };
    with_arrays(walk.steps(steps).names)
}

/// The names the scripts among `steps` may write.
pub(crate) fn possible_writes(steps: &[WordStep], registry: &CommandRegistry) -> BTreeSet<String> {
    let names = scripts(steps).flat_map(|text| {
        let script = format!("[{text}]");
        let embedded = crate::ir_helpers::text_command_substitutions(&script, registry);
        let commands = embedded.all_commands();
        crate::ir_helpers::variable_write_effects_from_commands(commands, registry).names
    });
    with_arrays(names.collect())
}

fn scripts(steps: &[WordStep]) -> impl Iterator<Item = &str> {
    steps.iter().filter_map(|step| match step {
        WordStep::Script { text, .. } => Some(text.as_str()),
        WordStep::Read(_) => None,
    })
}

/// A write of an element is one of its array too.
fn with_arrays(mut names: Names) -> Names {
    let arrays = names.iter().filter_map(|name| name.split_once('('));
    let arrays: Vec<String> = arrays.map(|(array, _)| array.to_owned()).collect();
    names.extend(arrays);
    names
}

#[derive(Clone, Copy)]
struct Walk<'a> {
    registry: &'a CommandRegistry,
    rebound: &'a ReboundBuiltins,
    /// The text the spans of the statements are of.
    source: &'a str,
    depth: u32,
}

impl Walk<'_> {
    fn steps(self, steps: &[WordStep]) -> Outcome {
        let mut outcome = Outcome::default();
        for step in steps {
            if let WordStep::Script {
                text,
                may_skip: false,
            } = step
            {
                outcome.then(self.text(text));
            }
        }
        outcome
    }

    fn text(self, text: &str) -> Outcome {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(self.depth) {
            return Outcome::default();
        }
        let dialect = self.registry.profile();
        let config = tcl_lexer::LexerConfig::for_profile(dialect);
        let module =
            crate::lowering::lower_to_ir_with_dialect(text, self.registry, config, dialect);
        let inner = Walk {
            source: text,
            depth: self.depth + 1,
            ..self
        };
        inner.script(&module.top_level)
    }

    fn script(self, script: &Script) -> Outcome {
        let mut outcome = Outcome::default();
        for statement in &script.statements {
            outcome.then(self.statement(statement));
            if outcome.stops {
                break;
            }
        }
        outcome
    }

    fn condition(self, condition: &ExprNode) -> (Outcome, Option<bool>) {
        let policy = crate::tcl_expr_eval::FoldPolicy::from_registry(self.registry);
        (
            self.steps(&expression_word_steps(condition, self.registry)),
            crate::tcl_expr_eval::constant_condition(condition, policy),
        )
    }

    /// Whether the statement's first word names a replaced builtin.
    fn is_replaced(self, statement: &Statement) -> bool {
        let start = statement.span().start() as usize;
        self.source
            .get(start..)
            .and_then(|text| text.split(|c: char| c.is_whitespace() || c == ';').next())
            .is_some_and(|head| self.rebound.names(head))
    }

    /// What a command that is no known builtin does: its words are evaluated,
    /// and a script or a condition in braces may not run.
    fn unknown(self, statement: &Statement) -> Outcome {
        match statement {
            Statement::Call { .. }
            | Statement::Barrier { .. }
            | Statement::AssignValue { .. }
            | Statement::Incr { .. }
            | Statement::Return { .. } => {
                self.steps(&statement_word_steps(statement, self.registry))
            }
            _ => Outcome::default(),
        }
    }

    fn statement(self, statement: &Statement) -> Outcome {
        if self.is_replaced(statement) {
            return self.unknown(statement);
        }
        match statement {
            Statement::If {
                clauses, else_body, ..
            } => self.branches(clauses, else_body.as_ref()),
            Statement::Switch {
                subject,
                arms,
                default_body,
                mode,
                nocase,
                ..
            } => {
                let mut outcome = self.steps(&statement_word_steps(statement, self.registry));
                let exact = *mode == SwitchMode::Exact && !nocase;
                outcome.then(any_of(match literal_arm(subject, arms, exact) {
                    Some(body) => vec![self.script(body)],
                    None => arms
                        .iter()
                        .filter_map(|arm| arm.body.as_ref())
                        .map(|body| self.script(body))
                        .chain([default_body
                            .as_ref()
                            .map_or_default(|body| self.script(body))])
                        .collect(),
                }));
                outcome
            }
            Statement::Foreach {
                iterators, body, ..
            } => {
                let mut outcome = self.steps(&statement_word_steps(statement, self.registry));
                if iterators.iter().any(runs_once) {
                    let vars = iterators.iter().flat_map(|group| &group.vars);
                    outcome.names.extend(vars.cloned());
                    outcome.names.extend(self.script(body).anyhow());
                }
                outcome
            }
            Statement::While {
                condition, body, ..
            } => self.repeated(condition, body),
            Statement::For {
                init,
                condition,
                body,
                ..
            } => {
                let mut outcome = self.script(init);
                outcome.then(self.repeated(condition, body));
                outcome
            }
            Statement::Catch {
                body,
                result_var,
                options_var,
                ..
            } => {
                let mut names = self.script(body).anyhow();
                names.extend(result_var.iter().chain(options_var).cloned());
                Outcome {
                    names,
                    ..Outcome::default()
                }
            }
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                let bodies = std::iter::once(body).chain(handlers.iter().map(|on| &on.body));
                let mut outcome = any_of(bodies.map(|body| self.script(body)).collect());
                if let Some(body) = finally_body {
                    outcome.then(self.script(body));
                }
                outcome
            }
            Statement::Block { body, .. }
            | Statement::UpFrame {
                frame_shift: 0,
                absolute: false,
                body,
                ..
            } => self.script(body),
            Statement::UpFrame { .. } => Outcome::default(),
            _ => self.command(statement),
        }
    }

    fn branches(self, clauses: &[IfClause], else_body: Option<&Script>) -> Outcome {
        let mut arms = Vec::new();
        let mut tests = Outcome::default();
        for clause in clauses {
            let (test, truth) = self.condition(&clause.condition);
            tests.then(test);
            if truth == Some(false) {
                continue;
            }
            let mut arm = Outcome {
                names: tests.names.clone(),
                ..Outcome::default()
            };
            arm.then(self.script(&clause.body));
            arms.push(arm);
            if truth == Some(true) {
                return any_of(arms);
            }
        }
        if let Some(body) = else_body {
            tests.then(self.script(body));
        }
        arms.push(tests);
        any_of(arms)
    }

    /// The first pass of a loop, where its condition is constant.
    fn repeated(self, condition: &ExprNode, body: &Script) -> Outcome {
        let (mut outcome, truth) = self.condition(condition);
        if truth == Some(true) {
            let body = self.script(body);
            outcome.names.extend(body.left.unwrap_or(body.names));
        }
        outcome
    }

    fn command(self, statement: &Statement) -> Outcome {
        let mut outcome = self.steps(&statement_word_steps(statement, self.registry));
        let defs = crate::ssa::defs_of_with_registry(statement, Some(self.registry));
        outcome.names.extend(defs);
        let (Statement::Call { args, tokens, .. } | Statement::Barrier { args, tokens, .. }) =
            statement
        else {
            outcome.stops |= matches!(statement, Statement::Return { .. });
            if outcome.stops {
                outcome.left = Some(outcome.names.clone());
            }
            return outcome;
        };
        let command = statement.canonical_command_or_source();
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let braced = |index: usize| {
            tokens
                .as_ref()
                .is_some_and(|tokens| tokens.arg_is_braced_literal(index))
        };
        let interpreter = self
            .registry
            .body_interpreter(command, &refs)
            .resolve_with(|index| {
                let word = refs.get(index).copied()?;
                (braced(index) || !word.contains(['$', '[', '\\'])).then_some(word)
            });
        let bodies = self.registry.plain_body_arg_indices(command, &refs);
        for index in bodies
            .into_iter()
            .filter(|_| interpreter == InterpreterScope::Current)
        {
            let timing = self
                .registry
                .script_timing_with_reachability(command, &refs, index, None);
            if braced(index) && timing == Some(ScriptTiming::SameInvocation) {
                outcome.names.extend(self.text(refs[index]).anyhow());
            }
        }
        let completion = self.registry.exact_invocation_completion(
            command,
            &refs,
            self.registry.own_surface_query(),
        );
        if completion.is_some_and(|completion| completion != OK) {
            outcome.stops = true;
            outcome.left = Some(outcome.names.clone());
        }
        outcome
    }
}

const OK: tcl_registry::registry::ExactInvocationCompletion =
    tcl_registry::registry::ExactInvocationCompletion::Tcl(tcl_core_types::Code::Ok);

/// What is written whichever of `arms` runs.
fn any_of(arms: Vec<Outcome>) -> Outcome {
    let stops = arms.iter().all(|arm| arm.stops);
    let mut names = None;
    let mut left = None;
    for arm in arms {
        if stops || !arm.stops {
            names = both(names, Some(arm.names));
        }
        left = both(left, arm.left);
    }
    Outcome {
        names: names.unwrap_or_default(),
        left,
        stops,
    }
}

/// The body that a literal subject selects by an equal literal pattern.
fn literal_arm<'a>(subject: &str, arms: &'a [SwitchArm], exact: bool) -> Option<&'a Script> {
    let literal = |text: &str| !text.contains(['$', '[', '\\']);
    if !exact || !literal(subject) || !arms.iter().all(|arm| literal(&arm.pattern)) {
        return None;
    }
    let at = arms.iter().position(|arm| arm.pattern == subject)?;
    arms[at..].iter().find_map(|arm| arm.body.as_ref())
}

/// Whether the list is a literal with an element.
fn runs_once(group: &ForeachIterator) -> bool {
    let literal = group.list_braced || !group.list_arg.contains(['$', '[', '\\']);
    literal && !group.list_arg.trim().is_empty()
}
