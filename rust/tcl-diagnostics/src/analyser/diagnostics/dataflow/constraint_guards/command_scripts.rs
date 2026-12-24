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

//! The scripts one command runs or substitutes, and how certain each is to run.

use super::conditions::{Operands, Reached};
use super::{Certain, Guards, is_braced, shape, unbraced};
use rustc_hash::FxHashMap;
use tcl_binding::registry_invocation::segmented_command_arguments;
use tcl_binding::var_refs::command_subst_texts_with_config;
use tcl_expr::ast::{ExprNode, quoted_string_body};
use tcl_lexer::Span;
use tcl_registry::body_execution::BodyExecutionSpec;
use tcl_registry::clause_grammar::{ClauseTiming, LoopPhase};
use tcl_registry::completion::CompletionCode;
use tcl_registry::invocation_words::InvocationArguments;
use tcl_registry::registry::ExactInvocationCompletion;
use tcl_registry::spec::{CaseListSpec, CommandSpec};
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::{SegmentedCommand, flatten_case_list_clauses};
use tcl_syntax::word_rules::WordValueRules;
use tcl_values::expr::{FoldPolicy, constant_condition};

impl Guards<'_> {
    /// The scripts of `head args` a constant condition keeps from running.
    pub(super) fn never_run(
        &self,
        spec: Option<&CommandSpec>,
        head: &str,
        args: &[&str],
    ) -> Vec<usize> {
        self.settled(spec, head, args).0
    }

    /// The scripts and conditions of `head args` a constant condition keeps
    /// from running, and those it selects. One that tests existence is not
    /// constant: what it finds is in question.
    pub(super) fn settled(
        &self,
        spec: Option<&CommandSpec>,
        head: &str,
        args: &[&str],
    ) -> (Vec<usize>, Vec<usize>) {
        let Some(plan) = spec
            .and_then(|_| self.registry.clause_plan(head, args))
            .filter(|plan| plan.defect.is_none())
        else {
            return (Vec::new(), Vec::new());
        };
        let policy = FoldPolicy::from_registry(self.registry);
        let (mut never, mut always) = (Vec::new(), Vec::new());
        // Whether every condition so far is false, once there is one.
        let mut refused = None;
        let (mut selected, mut looping) = (false, None);
        let rules = WordValueRules::of_profile(self.registry.profile());
        let mut lists = plan
            .clauses
            .iter()
            .filter(|clause| clause.operand(ArgRole::LoopVarList).is_some())
            .filter_map(|clause| args.get(clause.operand(ArgRole::Value)?))
            .peekable();
        let empty =
            lists.peek().is_some() && lists.all(|list| rules.split_list_tolerant(list).is_empty());
        for clause in &plan.clauses {
            let condition = clause
                .operand(ArgRole::Expr)
                .and_then(|index| args.get(index))
                .and_then(|text| {
                    let expr = tcl_expr::expr::parser::parse_expr_for_profile(
                        &self.with_flags(text),
                        self.registry.profile(),
                    );
                    constant_condition(&expr, policy)
                });
            let runs = match clause.timing {
                ClauseTiming::Selected => !selected && condition != Some(false),
                ClauseTiming::PerIteration | ClauseTiming::LoopFixture(LoopPhase::Next) => {
                    !empty && condition.or(looping) != Some(false)
                }
                _ => true,
            };
            if clause.timing == ClauseTiming::Selected {
                let test = clause.operand(ArgRole::Expr);
                let tested = test.is_some();
                never.extend(test.filter(|_| selected));
                always.extend(test.filter(|_| refused != Some(false)));
                let taken = if tested {
                    refused != Some(false) && condition == Some(true)
                } else {
                    refused == Some(true)
                };
                always.extend(clause.operand(ArgRole::Body).filter(|_| taken));
                refused = Some(refused != Some(false) && tested && condition == Some(false));
            }
            selected |= clause.timing == ClauseTiming::Selected && condition == Some(true);
            match clause.operand(ArgRole::Body) {
                Some(body) if !runs => never.push(body),
                None => looping = looping.or(condition),
                _ => {}
            }
        }
        (never, always)
    }

    /// The expression `text` with the value of each flag it reads.
    fn with_flags<'t>(&self, text: &'t str) -> std::borrow::Cow<'t, str> {
        let flags = self.flags();
        if flags.is_empty() || !text.contains('$') {
            return text.into();
        }
        let config = self.analyser.lexer_config();
        let mut spelled = String::new();
        let mut from = 0;
        while let Some(at) = text[from..].find('$').map(|at| from + at) {
            spelled.push_str(&text[from..at]);
            let read = tcl_lexer::scan_var_ref(text.as_bytes(), at, config)
                .ok()
                .flatten();
            let end = read.as_ref().map_or(at + 1, |read| read.next);
            let value = read
                .and_then(|read| std::str::from_utf8(read.name).ok())
                .and_then(|name| flags.get(name));
            spelled.push_str(value.map_or(&text[at..end], String::as_str));
            from = end;
        }
        spelled.push_str(&text[from..]);
        spelled.into()
    }

    /// The variables the document sets once, to a plain word before anything
    /// can branch, and otherwise only substitutes.
    fn flags(&self) -> &FxHashMap<String, String> {
        self.cache.flags.get_or_init(|| {
            let source = &*self.analyser.source;
            let is_word = |c: char| c.is_alphanumeric() || c == '_';
            let mentions = |name: &str| {
                source
                    .match_indices(name)
                    .filter(|(at, _)| {
                        let before = source[..*at].chars().next_back();
                        let after = source[at + name.len()..].chars().next();
                        !before.is_some_and(is_word)
                            && !after.is_some_and(is_word)
                            && before != Some('$')
                            && !source[..*at].ends_with("${")
                    })
                    .count()
            };
            self.commands(source, 0)
                .iter()
                .filter_map(|command| {
                    let [head, name, value] = command.texts.as_slice() else {
                        return None;
                    };
                    let spec = self.builtin(head, command.span.start());
                    (self.overwrites(spec, head, &[name, value])
                        && self.written(head, &[name, value]) == [0]
                        && tcl_syntax::naming::is_bare_var_name(name)
                        && value.chars().all(is_word)
                        && mentions(name) == 1)
                        .then(|| (name.clone(), value.clone()))
                })
                .collect()
        })
    }

    /// The words of `head args` it evaluates though braces quote them, other
    /// than its scripts.
    pub(super) fn evaluated(
        &self,
        spec: Option<&CommandSpec>,
        head: &str,
        args: &[&str],
    ) -> Vec<usize> {
        if spec.is_none() {
            return Vec::new();
        }
        [ArgRole::Expr, ArgRole::CommandPrefix, ArgRole::OpaqueScript]
            .into_iter()
            .flat_map(|role| self.registry.arg_indices_for_role(head, args, role))
            .collect()
    }

    /// The first of `brackets` that is certain to run and never completes.
    pub(super) fn stopping(
        &self,
        brackets: &[(String, bool)],
        at: u32,
        depth: u32,
    ) -> Option<usize> {
        brackets.iter().position(|(script, certain)| {
            *certain && self.script_leaves(script, at, depth + 1).is_some()
        })
    }

    /// How `command` completes if that is certain not to be normally: as a
    /// script does that it is certain to run and does not catch.
    pub(super) fn leaves(
        &self,
        command: &SegmentedCommand,
        at: u32,
        depth: u32,
    ) -> Option<ExactInvocationCompletion> {
        let head = command.texts.first()?;
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return None;
        }
        let brackets = self.brackets(command, at);
        if let Some(index) = self.stopping(&brackets, at, depth) {
            return self.script_leaves(&brackets[index].0, at, depth + 1);
        }
        let spec = self.builtin(head, at)?;
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        if self.is_template(Some(spec), command)
            && (1..command.texts.len()).all(|index| self.name_word(command, index).1)
        {
            let (text, _) = self.name_word(command, command.texts.len() - 1);
            let ended = self.template_end(&text, at, depth);
            // One before it might `break`.
            return ended.filter(|end| end.0 == 0).and_then(|end| end.1);
        }
        let traits = self.registry.call_traits(head, &args);
        if traits.contains(Traits::REPLACES_FRAME) {
            return Some(ExactInvocationCompletion::Tcl(CompletionCode::Return));
        }
        let bodies = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body);
        // A command that runs scripts completes as they do.
        if bodies.is_empty() {
            let words = segmented_command_arguments(command);
            let words = InvocationArguments::structured(&words);
            return self
                .registry
                .exact_invocation_completion_words(head, words, None)
                .filter(|leaves| *leaves != ExactInvocationCompletion::Tcl(CompletionCode::Ok));
        }
        let runs = if traits.contains(Traits::DECLARES_NAMESPACE) {
            bodies.clone()
        } else {
            self.settled(Some(spec), head, &args).1
        };
        bodies
            .iter()
            .filter(|&index| runs.contains(index) && self.is_verbatim(command, index + 1))
            .find_map(|&index| self.script_leaves(args[index], at, depth + 1))
    }

    pub(super) fn script_leaves(
        &self,
        script: &str,
        at: u32,
        depth: u32,
    ) -> Option<ExactInvocationCompletion> {
        self.commands(script, 0)
            .iter()
            .find_map(|command| self.leaves(command, at, depth))
    }

    /// Whether `command` substitutes the brackets in a braced word.
    pub(super) fn is_template(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
    ) -> bool {
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        spec.and_then(|_| {
            self.registry
                .substitutions_performed(&command.texts[0], &args)
        })
        .is_some_and(|kinds| kinds.commands)
            && command
                .texts
                .len()
                .checked_sub(1)
                .is_some_and(|last| self.name_word(command, last).1)
    }

    /// The bracket that ends the template `text`, and how the command given it
    /// then completes: not normally only after an error. A `break` ends it, and
    /// any other completion only gives the bracket its value.
    pub(super) fn template_end(
        &self,
        text: &str,
        at: u32,
        depth: u32,
    ) -> Option<(usize, Option<ExactInvocationCompletion>)> {
        let scripts = command_subst_texts_with_config(text, self.analyser.lexer_config());
        let leaves = scripts
            .iter()
            .map(|script| self.script_leaves(script, at, depth + 1));
        leaves
            .enumerate()
            .find_map(|(index, leaves)| match leaves? {
                ExactInvocationCompletion::Tcl(CompletionCode::Break) => Some((index, None)),
                leaves @ (ExactInvocationCompletion::Tcl(CompletionCode::Error)
                | ExactInvocationCompletion::ProcessExit) => Some((index, Some(leaves))),
                ExactInvocationCompletion::Tcl(_) => None,
            })
    }

    /// The scripts of `head args` that run whatever becomes of them.
    pub(super) fn protected(
        &self,
        spec: Option<&CommandSpec>,
        head: &str,
        args: &[&str],
    ) -> Vec<usize> {
        let plan = spec.and_then(|_| self.registry.clause_plan(head, args));
        let clauses = plan.map_or_default(|plan| plan.clauses);
        let protected = clauses
            .iter()
            .filter(|clause| clause.timing == ClauseTiming::Protected);
        protected
            .filter_map(|clause| clause.operand(ArgRole::Body))
            .collect()
    }

    /// The scripts of `command`, each with the word it is in and, if it is in
    /// brackets, how much of it is certain to run where `command` is, and
    /// whether one never completes. Neither the command nor a later bracket
    /// runs then.
    pub(super) fn parts(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        words: &[Span],
        depth: u32,
    ) -> (Vec<(usize, Span, Option<Certain>)>, bool) {
        let at = words[0].start();
        let mut substituted = self.substitutions(spec, command, words);
        // A command substitutes its unbraced words before it does anything.
        let literal = |word: usize| self.name_word(command, word).1;
        substituted.sort_by_key(|part| literal(part.0));
        let template = self.is_template(spec, command);
        if template {
            let last = words.len() - 1;
            let end = self.template_end(&self.name_word(command, last).0, at, depth);
            let before = substituted.iter().filter(|part| part.0 < last).count();
            if let Some((end, _)) = end {
                substituted.truncate(before + end + 1);
            }
        }
        let stop = substituted.iter().position(|&(word, script, runs)| {
            runs == Certain::Eager
                && !(template && literal(word))
                && self.script_leaves(self.slice(script), at, depth).is_some()
        });
        let mut parts = Vec::new();
        if let Some(stop) = stop {
            substituted.truncate(stop + 1);
        } else {
            let scripts = self.scripts(spec, command, words).into_iter();
            parts.extend(scripts.map(|(word, script)| (word, script, None)));
        }
        let substituted = substituted.into_iter();
        parts.extend(substituted.map(|(word, script, runs)| (word, script, Some(runs))));
        parts.sort_by_key(|part| {
            let own = part.2.is_none() || literal(part.0);
            (own, if own { part.0 } else { 0 })
        });
        (parts, stop.is_some())
    }

    /// The bracketed scripts `command` substitutes, each with the word it is in
    /// and how much of it is certain to run where `command` is.
    pub(super) fn substitutions(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        words: &[Span],
    ) -> Vec<(usize, Span, Certain)> {
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let expressions = spec.map_or_default(|_| {
            self.registry
                .arg_indices_for_role(head, &args, ArgRole::Expr)
        });
        let template = spec
            .and_then(|_| self.registry.substitutions_performed(head, &args))
            .is_some_and(|kinds| kinds.commands);
        let config = self.analyser.lexer_config();
        let (never, always) = self.settled(spec, head, &args);
        let mut scripts = Vec::new();
        for (index, &word) in words.iter().enumerate().skip(1) {
            let spelled = self.slice(word);
            let expression = expressions.contains(&(index - 1));
            let (constant, literal) = self.name_word(command, index);
            // One in quotes is read as in braces if it substitutes nothing.
            let braced = spelled.starts_with('{') || (literal && (expression || template));
            if !spelled.contains('[')
                || (braced && !expression && !template)
                || (braced && never.contains(&(index - 1)))
            {
                continue;
            }
            let text = if spelled.starts_with('{') || !braced {
                unbraced(spelled)
            } else {
                &constant
            };
            let texts = command_subst_texts_with_config(text, config);
            let mut reached = Vec::new();
            // One may end a template early, and a computed option may keep it
            // from running any.
            let certain = if !braced {
                texts.len()
            } else if expression {
                let first = expressions.first() == Some(&(index - 1));
                let runs = if first || always.contains(&(index - 1)) {
                    Reached::Always
                } else {
                    Reached::Maybe
                };
                let expr =
                    tcl_expr::expr::parser::parse_expr_for_profile(text, self.registry.profile());
                for (operand, runs) in Operands::of(&expr, runs, self.registry).found {
                    let text = match operand {
                        ExprNode::Command { text, .. } => Some(text.as_str()),
                        ExprNode::String { text, .. } => quoted_string_body(text),
                        _ => None,
                    };
                    let texts =
                        text.map_or_default(|text| command_subst_texts_with_config(text, config));
                    reached.extend(texts.into_iter().map(|text| (text, runs)));
                }
                0
            } else {
                usize::from((1..index).all(|index| self.name_word(command, index).1))
            };
            let mut reached = reached.into_iter().peekable();
            let mut from = 0;
            for (nth, script) in texts.into_iter().enumerate() {
                let runs = match reached.next_if(|(text, _)| *text == script) {
                    Some((_, Reached::Never)) => None,
                    Some((_, Reached::Always)) => Some(Certain::Eager),
                    _ if nth < certain => Some(Certain::Eager),
                    _ if braced && expression => Some(Certain::Chosen),
                    _ => Some(Certain::Nothing),
                };
                let rest = &spelled[from..];
                let Some(at) = rest
                    .find(&format!("[{script}]"))
                    .or_else(|| rest.find(&format!("[{script}\\]")))
                else {
                    continue;
                };
                let start = from + at + 1;
                from = start + script.len();
                if let (Some(runs), Ok(start), Ok(end)) =
                    (runs, u32::try_from(start), u32::try_from(from))
                {
                    let span = Span::new(word.start() + start, word.start() + end);
                    scripts.push((index, span, runs));
                }
            }
        }
        scripts
    }

    /// The braced scripts of `command`, each with the word it is in: any
    /// braced word, for a command of the document's own.
    pub(super) fn scripts(
        &self,
        spec: Option<&CommandSpec>,
        command: &SegmentedCommand,
        words: &[Span],
    ) -> Vec<(usize, Span)> {
        // A test's scripts are lowered with it: only its words run here.
        if spec.is_some_and(|spec| {
            matches!(
                spec.body_execution,
                Some(BodyExecutionSpec::CapturedLifecycle(_))
            )
        }) {
            return Vec::new();
        }
        let head = &command.texts[0];
        let args: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let list = spec.and_then(|_| self.case_list(head, &args));
        let bodies = self
            .registry
            .arg_indices_for_role(head, &args, ArgRole::Body);
        let never = self.never_run(spec, head, &args);
        let mut scripts = Vec::new();
        for (index, &word) in words.iter().enumerate().skip(1) {
            let spelled = self.slice(word);
            if never.contains(&(index - 1))
                || (spec.is_some() && !bodies.contains(&(index - 1)))
                || !(is_braced(command, index)
                    || spec.is_some() && self.is_verbatim(command, index))
            {
                continue;
            }
            if let Some((_, case)) = list.filter(|&(list, _)| list == index - 1) {
                let clauses = flatten_case_list_clauses(
                    &self.analyser.source,
                    &command.texts[index],
                    command.argv[index],
                    &shape(&case),
                    self.analyser.lexer_config(),
                );
                scripts.extend(clauses.iter().filter_map(|(_, (text, token))| {
                    let start = token.span.start() + u32::from(token.content_offset);
                    let script = Span::new(start, start + u32::try_from(text.len()).ok()?);
                    let verbatim = self.analyser.source.get(script.as_range()) == Some(text);
                    verbatim.then_some((index, script))
                }));
                continue;
            }
            let text = command.texts[index].as_str();
            let at = spelled.find(text).map(u32::try_from);
            if let (Some(Ok(at)), Ok(length)) = (at, u32::try_from(text.len())) {
                let start = word.start() + at;
                scripts.push((index, Span::new(start, start + length)));
            }
        }
        scripts
    }

    /// The argument of `head args` that lists patterns and their scripts.
    pub(super) fn case_list(&self, head: &str, args: &[&str]) -> Option<(usize, CaseListSpec)> {
        let (case, invocation) = self.registry.case_invocation(head, args, None)?;
        Some((invocation.clause_list_index?, case))
    }
}
