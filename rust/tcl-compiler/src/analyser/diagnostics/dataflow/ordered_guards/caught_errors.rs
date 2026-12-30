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

//! Where a script may have caught an error, which gives `errorInfo` and
//! `errorCode` a value: `catch {open $f} fd; puts $errorInfo` (#3663).
//!
//! The answer is lexical. An error caught in a script holds for the rest of
//! it, and past it where the script runs whenever its command does.

use super::{
    ArgRole, Call, Certain, ClauseTiming, CompletionCode, ExactInvocationCompletion, FxHashMap,
    Guards, InvocationArguments, LoweringHookId, Role, SegmentedCommand, Span, base, is_braced,
    unbraced, word_spans,
};
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::tcl_expr_eval::{Env, FoldPolicy, evaluate_expr_with_constants};
use std::ops::ControlFlow;
use tcl_registry::spec::CommandSpec;
use tcl_registry::value_transfer::{Budget, CompletionOutcome, EvalAnswer, LiteralInputs};
use tcl_registry::{InterpreterScope, ScriptTiming};

/// Where the document has caught an error, and what unset the variables.
#[derive(Default)]
pub(super) struct CaughtErrors {
    /// From after the script that may fail to where that is no longer certain
    /// to have run.
    after: Vec<Span>,
    /// Each variable a command unsets, and where the command ends.
    unset: Vec<(String, u32)>,
}

/// Whether each procedure, by its place in the index, always catches an error.
pub(super) type Catching = FxHashMap<usize, bool>;

impl Guards<'_> {
    /// Whether an error may have been caught on every path to the read of the
    /// global `name` in `read`, and nothing since has unset the variable.
    pub(in super::super) fn error_was_caught(&self, name: &str, read: Span) -> bool {
        if !self.frame.initial_global || !self.registry.records_errors(name) {
            return false;
        }
        let spelled = self.analyser.source.get(read.as_range());
        let within = spelled.and_then(|text| u32::try_from(text.find(name)?).ok());
        let at = read.start() + within.unwrap_or_default();
        let caught = self.cache.caught.get_or_init(|| {
            let mut caught = CaughtErrors::default();
            let end = u32::try_from(self.analyser.source.len()).unwrap_or(0);
            self.catches_in(Span::new(0, end), u32::MAX, 0, &mut caught);
            caught
        });
        caught.after.iter().any(|after| {
            let unset =
                |(unset, end): &(String, u32)| unset == name && (after.start()..=at).contains(end);
            (after.start()..after.end()).contains(&at) && !caught.unset.iter().any(unset)
        })
    }

    /// Record the errors `script` may catch. What is certain to run in it is
    /// certain to have run until `until`.
    fn catches_in(&self, script: Span, until: u32, depth: u32, out: &mut CaughtErrors) {
        let Some(text) = self.analyser.source.get(script.as_range()) else {
            return;
        };
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        for command in self.commands(text, script.start()) {
            let end = command.span.end().min(script.end());
            let words = word_spans(&command, end);
            let Some(at) = words.first().map(|head| head.start()) else {
                continue;
            };
            let spec = self.builtin(&command.texts[0], at);
            self.command_catches((spec, &command, &words), (end, until), depth, out);
            if self.leaves(&command, at, depth).is_some() {
                break;
            }
        }
    }

    fn command_catches(
        &self,
        (spec, command, words): (Option<&CommandSpec>, &SegmentedCommand, &[Span]),
        (end, until): (u32, u32),
        depth: u32,
        out: &mut CaughtErrors,
    ) {
        let head = command.texts[0].as_str();
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let (parts, stopped) = self.parts(spec, command, words, depth);
        for &(_, script, runs) in &parts {
            let until = match runs {
                Some(Certain::All | Certain::First | Certain::Eager) => until,
                Some(Certain::Chosen | Certain::Nothing) => end,
                None => continue,
            };
            self.catches_in(script, until, depth + 1, out);
        }
        if stopped {
            return;
        }
        let Some(spec) = spec else {
            let at = words[0].start();
            let call = (self.namespace_at(at), head.to_owned());
            if self.call_catches(&call, at) {
                out.after.push(Span::new(end, until));
            }
            return;
        };
        let role = self.role(Some(spec), head, &words[1..], &args);
        if role == Role::Procedure || self.runs_in_a_child(head, &args) {
            return;
        }
        if role == Role::Destroyer {
            let unset = self.defined_variables(role, true, command).into_iter();
            out.unset
                .extend(unset.map(|(name, _)| (base(&name).trim_start_matches(':').into(), end)));
        }
        for (word, script, runs) in parts {
            let index = word - 1;
            if runs.is_none() && self.runs_now(head, &args, index) {
                let certain = self.script_certainty(Some(spec), head, &args, index);
                let until = match self.timing(head, &args, index) {
                    _ if certain == Certain::All => until,
                    Some(ClauseTiming::Selected | ClauseTiming::PerIteration) => script.end(),
                    None if self.case_list(head, &args).is_some() => script.end(),
                    _ => until,
                };
                self.catches_in(script, until, depth + 1, out);
            }
        }
        let handles = spec.lowering_hook != Some(LoweringHookId::Try)
            || self.registry.clause_plan(head, &args).is_some_and(|plan| {
                let mut clauses = plan.clauses.iter();
                clauses.any(|clause| clause.timing == ClauseTiming::Selected)
            });
        for index in self.protected(Some(spec), head, &args) {
            let (text, literal) = self.name_word(command, index + 1);
            if !literal || self.may_fail(&text, words[0].start(), depth + 1) {
                let from = words.get(index + 2).map_or(end, |next| next.start());
                out.after
                    .push(Span::new(from, if handles { until } else { end }));
            }
        }
        self.ordered_scripts_catch(spec, (command, words), (end, until), depth, out);
    }

    /// Record the errors a test's scripts may catch. They hold past the test
    /// if nothing may skip it. An error that ends a script is the test's.
    fn ordered_scripts_catch(
        &self,
        spec: &CommandSpec,
        (command, words): (&SegmentedCommand, &[Span]),
        (end, until): (u32, u32),
        depth: u32,
        out: &mut CaughtErrors,
    ) {
        let arguments = super::segmented_command_arguments(command);
        let Some(phases) = spec
            .ordered_caller_scripts
            .and_then(|select| select(InvocationArguments::structured(&arguments)))
        else {
            return;
        };
        let until = if phases.guard.is_some() { end } else { until };
        for index in [phases.setup, phases.body, phases.cleanup]
            .into_iter()
            .flatten()
            .filter(|index| is_braced(command, index + 1))
        {
            let word = words[index + 1];
            let start = word.start() + 1;
            let length = u32::try_from(unbraced(self.slice(word)).len()).unwrap_or(0);
            self.catches_in(Span::new(start, start + length), until, depth + 1, out);
        }
    }

    /// Whether a procedure `call` may run at `at` always catches an error.
    fn call_catches(&self, call: &Call, at: u32) -> bool {
        self.index().called_at(call, at).into_iter().any(|id| {
            if let Some(&catches) = self.cache.catching.borrow().get(&id) {
                return catches;
            }
            // A recursion says nothing of its own.
            self.cache.catching.borrow_mut().insert(id, false);
            let command = self.index().definers[id].command;
            let mut caught = CaughtErrors::default();
            for definer in self.commands(self.slice(command), command.start()) {
                let words = word_spans(&definer, command.end());
                if let Some(&body) = words
                    .last()
                    .filter(|_| is_braced(&definer, words.len() - 1))
                {
                    let length = u32::try_from(unbraced(self.slice(body)).len()).unwrap_or(0);
                    let start = body.start() + 1;
                    self.catches_in(Span::new(start, start + length), u32::MAX, 0, &mut caught);
                }
            }
            let catches = caught.after.iter().any(|after| after.end() == u32::MAX);
            self.cache.catching.borrow_mut().insert(id, catches);
            catches
        })
    }

    /// When the clause of `head args` with the script `index` runs it.
    fn timing(&self, head: &str, args: &[&str], index: usize) -> Option<ClauseTiming> {
        let plan = self.registry.clause_plan(head, args)?;
        let mut clauses = plan.clauses.iter();
        clauses
            .find(|clause| clause.operand(ArgRole::Body) == Some(index))
            .map(|clause| clause.timing)
    }

    /// Whether `head args` runs its script `index` before it completes.
    fn runs_now(&self, head: &str, args: &[&str], index: usize) -> bool {
        self.registry
            .script_timing(head, args, index, self.registry.own_surface_query())
            .is_none_or(|timing| timing == ScriptTiming::SameInvocation)
    }

    fn runs_in_a_child(&self, head: &str, args: &[&str]) -> bool {
        let interpreter = self.registry.body_interpreter(head, args);
        let scope = interpreter.resolve_with(|index| args.get(index).copied());
        matches!(scope, InterpreterScope::Named(_))
    }

    /// Whether an error may end `script`, which is at `at`.
    pub(super) fn may_fail(&self, script: &str, at: u32, depth: u32) -> bool {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return true;
        }
        for command in self.commands(script, 0) {
            if self.words_may_fail(&command, at, depth) {
                return true;
            }
            if let ControlFlow::Break(fails) = self.command_may_fail(&command, at) {
                return fails;
            }
        }
        false
    }

    /// Whether an error may end the command at `command` once its words are read.
    pub(in super::super) fn may_fail_itself(&self, command: Span) -> bool {
        let commands = self.commands(self.slice(command), 0);
        commands.first().is_some_and(|found| {
            self.command_may_fail(found, command.start()).break_value() == Some(true)
        })
    }

    /// Breaks where the script may end at `command`, with whether an error may
    /// end it.
    pub(super) fn command_may_fail(
        &self,
        command: &SegmentedCommand,
        at: u32,
    ) -> ControlFlow<bool> {
        match self.exact_completion(command) {
            Some(ExactInvocationCompletion::Tcl(CompletionCode::Error)) => {
                return ControlFlow::Break(true);
            }
            Some(ExactInvocationCompletion::Tcl(CompletionCode::Ok)) | None => {}
            Some(_) => return ControlFlow::Break(false),
        }
        let head = command.texts.first();
        let Some(spec) = head.and_then(|head| self.builtin(head, at)) else {
            return ControlFlow::Break(true);
        };
        match spec.lowering_hook {
            Some(LoweringHookId::Catch) => ControlFlow::Continue(()),
            Some(LoweringHookId::Set) if command.texts.len() == 3 => ControlFlow::Continue(()),
            Some(LoweringHookId::Return) => ControlFlow::Break(false),
            Some(LoweringHookId::Expr) if self.is_constant(command) => ControlFlow::Continue(()),
            _ if self.evaluates_normally(command) => ControlFlow::Continue(()),
            _ => ControlFlow::Break(true),
        }
    }

    /// Whether a substitution in the words of `command` may fail.
    pub(super) fn words_may_fail(&self, command: &SegmentedCommand, at: u32, depth: u32) -> bool {
        let words = 0..command.texts.len();
        words
            .filter(|&index| !is_braced(command, index))
            .any(|index| command.texts[index].contains('$'))
            || self
                .brackets(command, at)
                .iter()
                .any(|(script, _)| self.may_fail(script, at, depth + 1))
    }

    /// Whether the registry can evaluate `command` as written, and it completes.
    fn evaluates_normally(&self, command: &SegmentedCommand) -> bool {
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let surface = self.registry.own_surface_query();
        let call = self
            .registry
            .resolve_invocation(&command.texts[0], &args, surface);
        let Some(call) = call else {
            return false;
        };
        let profile = self.registry.profile();
        let inputs = LiteralInputs::new(call.canonical_command, None, &args, profile);
        let answer = (call.semantics.value.semantics())
            .map(|semantics| semantics.evaluate(&inputs, &mut Budget::evaluation()));
        matches!(answer, Some(EvalAnswer::Evaluated(outcome))
            if matches!(outcome.completion, CompletionOutcome::Normal))
    }

    /// Whether the expression of `command` folds as it is written.
    fn is_constant(&self, command: &SegmentedCommand) -> bool {
        let expr =
            crate::parse_expr_for_profile(&command.args().join(" "), self.registry.profile());
        let policy = FoldPolicy::from_registry(self.registry);
        evaluate_expr_with_constants(&expr, &Env::new(), policy).is_some()
    }

    fn exact_completion(&self, command: &SegmentedCommand) -> Option<ExactInvocationCompletion> {
        let words = super::segmented_command_arguments(command);
        self.registry.exact_invocation_completion_words(
            command.texts.first()?,
            InvocationArguments::structured(&words),
            None,
        )
    }
}
