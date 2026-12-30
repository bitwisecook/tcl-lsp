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

//! What a registration's value is certain to be, whatever the commands in it find.

use super::{Guards, Says, is_constraint_char, unbraced};
use tcl_binding::existence_query::QueryReading;
use tcl_binding::var_refs::command_subst_texts_with_config;
use tcl_lexer::Span;
use tcl_registry::Traits;
use tcl_registry::completion::{CompletionBoundary, CompletionCode};
use tcl_registry::registry::ExactInvocationCompletion;
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::word_rules::WordValueRules;

impl Guards<'_> {
    /// Whether `guard` is a list of constraints one of which is certain to be
    /// registered as false.
    pub(super) fn never_admits(&self, guard: Span) -> bool {
        let at = guard.start();
        let text = unbraced(self.slice(guard));
        let listed = |c: char| is_constraint_char(c) || c.is_whitespace();
        let rules = WordValueRules::of_profile(self.registry.profile());
        text.chars().all(listed)
            && rules.split_list_tolerant(text).iter().any(|constraint| {
                let made = self.registrations(constraint, at, self.is_deferred(at));
                !made.is_empty()
                    && made.iter().all(|&(id, value)| {
                        let definer = &self.index().definers[id];
                        definer.is_sure()
                            && value.is_some_and(|value| {
                                self.settled_truth(value, definer.start()) == Some(false)
                            })
                    })
            })
    }

    /// Whether the value word `value`, substituted at `at`, is certain to be
    /// true, or false. `None` where that is in question.
    pub(super) fn settled_truth(&self, value: &str, at: u32) -> Option<bool> {
        let Some(command) = self.bracketed_command(value) else {
            return self.settled_condition(unbraced(value));
        };
        let [head, arg] = command.texts.as_slice() else {
            return None;
        };
        let spec = self.builtin(head, at)?;
        let (text, literal) = self.name_word(&command, 1);
        if !literal {
            None
        } else if spec.traits.contains(Traits::EXPR_CONCATENATES_ARGS) {
            self.settled_condition(&text)
        } else if spec
            .completion
            .stated()
            .is_some_and(|completion| completion.body_boundary == Some(CompletionBoundary::CATCH))
        {
            // Any code but the normal one is true.
            matches!(
                self.script_leaves(arg, at, 0),
                Some(ExactInvocationCompletion::Tcl(_))
            )
            .then_some(true)
        } else {
            (self.is_template(Some(spec), &command) && self.template_is_true(&text, at))
                .then_some(true)
        }
    }

    /// The command `value` is the result of, if it is one command's.
    pub(super) fn bracketed_command(&self, value: &str) -> Option<SegmentedCommand> {
        let script = value.strip_prefix('[')?.strip_suffix(']')?;
        let mut commands = self.commands(script, 0).into_iter();
        commands.next().filter(|_| commands.next().is_none())
    }

    fn settled_condition(&self, text: &str) -> Option<bool> {
        let expr = tcl_expr::expr::parser::parse_expr_for_profile(text, self.registry.profile());
        [true, false].into_iter().find(|&truth| {
            self.condition(&expr, !truth, 0, &|_, _| Says::Nothing)
                .is_none()
        })
    }

    /// Whether the template `text` gives a number that is not 0, whatever its
    /// brackets find: digits, the first of them known.
    fn template_is_true(&self, text: &str, at: u32) -> bool {
        let config = self.analyser.lexer_config();
        let queries = QueryReading::for_authored_text(self.registry, config);
        let mut digits = String::new();
        let mut rest = text;
        for script in command_subst_texts_with_config(text, config) {
            let bracket = format!("[{script}]");
            let Some((before, after)) = rest.split_once(&bracket) else {
                return false;
            };
            digits.push_str(before);
            let [command] = &self.commands(&script, 0)[..] else {
                return false;
            };
            let expr =
                tcl_expr::expr::parser::parse_expr_for_profile(&bracket, self.registry.profile());
            let returned = ExactInvocationCompletion::Tcl(CompletionCode::Return);
            if self.builtin(&command.texts[0], at).is_none() {
                return false;
            } else if queries.in_expr(&expr).is_some() {
                digits.push('0');
            } else if self.leaves(command, at, 0) == Some(returned)
                && let [_, value] = command.texts.as_slice()
            {
                digits.push_str(value);
            } else {
                return false;
            }
            rest = after;
        }
        digits.push_str(rest);
        digits.starts_with(|first: char| matches!(first, '1'..='9'))
            && digits.chars().all(|digit| digit.is_ascii_digit())
    }
}
