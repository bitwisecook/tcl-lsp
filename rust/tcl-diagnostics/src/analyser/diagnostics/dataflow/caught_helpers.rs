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

//! Variables a procedure names for a helper that fails before it sets them.
//!
//! A call in a caught script counts as setting what the helper links to, so
//! the read after it looks fine. Where the helper is sure to fail first, or
//! the call is, the text says the variable is still unset (#3470).
//!
//! A helper that evaluates its arguments sets what they name in its own frame,
//! so they leave the caller's variable unset too (#3142).

use std::collections::{HashMap, HashSet};

use tcl_registry::{ArgRole, FRAME_REACH_TRAITS, Traits};
use tcl_syntax::formal_params::is_variadic_formal_name;

use super::super::helpers::body_slice;
use super::ReadBeforeSetCtx;
use super::spelled_reads::{
    Setting, SpelledReads, calls_of, commands, names_given_to, scripts_in_frame, set_names,
};
use crate::analyser::Analyser;

impl Analyser {
    pub(super) fn collect_failed_helper_reads(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: Option<&tcl_binding::command_binding::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
        reads: &mut HashMap<String, tcl_lexer::Span>,
    ) {
        let (body, at) = match procedure {
            Some(procedure) => match &procedure.body_source {
                Some(body) => (body.as_str(), procedure.body_offset),
                None => return,
            },
            None if ctx.initial_global => (&*self.source, 0),
            None => return,
        };
        let registry = self.profile_registry();
        let registry = registry.facts();
        let own = |head: &str| self.own_command_ending(head).is_some();
        let at = fu.abs_span(tcl_lexer::Span::new(at, at)).start();
        let (evaluators, set) = self.names_set_by_evaluators(body);
        let mut names = names_given_to(body, registry, self.lexer_config(), &own);
        names.extend(set);
        for name in names {
            if reads.contains_key(&name)
                || ctx.scope_aliases.contains(&name)
                || ctx.supp.suppresses(&name)
                || procedure.is_some_and(|procedure| {
                    procedure.params.contains(&name)
                        || self.declares_static(fu.abs_span(procedure.span), &name)
                })
            {
                continue;
            }
            let sets_by_name = |head: &str, naming| {
                if evaluators.contains(head) {
                    Setting::No
                } else {
                    self.setting_in_caller(head, naming, &name)
                }
            };
            let read = SpelledReads::new(&name, registry, self.lexer_config(), false)
                .with_procedures(&sets_by_name)
                .with_imports(ctx.constrained.shipped.as_ref())
                .first_unset(body, at);
            if let Some(read) = read {
                reads.insert(name, read);
            }
        }
    }

    /// The procedures that evaluate in their own frame what every call in
    /// `body` gives them, and the names those calls have them set there.
    fn names_set_by_evaluators(&self, body: &str) -> (HashSet<String>, Vec<String>) {
        let registry = self.profile_registry();
        let registry = registry.facts();
        let config = self.lexer_config();
        let mut scripts: HashMap<String, Option<Vec<String>>> = HashMap::new();
        for (command, _) in calls_of(body, registry, config, &|head| {
            self.own_command_ending(head).is_some()
        }) {
            let Some((head, args)) = command.texts.split_first() else {
                continue;
            };
            let script = self
                .script_evaluated_by(head, args)
                .filter(|script| self.stays_in_its_frame(script));
            let known = scripts
                .entry(head.clone())
                .or_insert_with(|| Some(Vec::new()));
            match (known.as_mut(), script) {
                (Some(known), Some(script)) => known.push(script),
                _ => *known = None,
            }
        }
        let mut names = Vec::new();
        let mut evaluators = HashSet::new();
        for (head, scripts) in scripts {
            let substituted = body.match_indices(&head).any(|(at, _)| {
                body[..at]
                    .trim_end_matches([' ', '\t', '\n'])
                    .ends_with('[')
            });
            let Some(scripts) = scripts.filter(|_| !substituted) else {
                continue;
            };
            for script in scripts {
                names.extend(set_names(&script, registry, config));
            }
            evaluators.insert(head);
        }
        (evaluators, names)
    }

    /// What a call of `head` has it run, where all it does is to evaluate its
    /// arguments.
    fn script_evaluated_by(&self, head: &str, args: &[String]) -> Option<String> {
        if args.iter().any(|word| word.contains(['$', '[', '\\'])) {
            return None;
        }
        let mut answers = self.procedures_called(head).peekable();
        answers.peek()?;
        answers
            .all(|procedure| {
                let ([formal], Some(body)) = (
                    procedure.params.as_slice(),
                    body_slice(&self.source, procedure.body_span),
                ) else {
                    return false;
                };
                (is_variadic_formal_name(&formal.name) || args.len() == 1)
                    && self.only_evaluates(&body, &formal.name)
            })
            .then(|| args.join(" "))
    }

    /// Whether `body` is one command that evaluates `$formal` where it is.
    fn only_evaluates(&self, body: &str, formal: &str) -> bool {
        let registry = self.profile_registry();
        let own = commands(body, self.lexer_config());
        let [command] = own.as_slice() else {
            return false;
        };
        let Some((head, args)) = command.texts.split_first() else {
            return false;
        };
        let is_formal = |word: &str| {
            word.starts_with('$')
                && tcl_syntax::naming::var_reference_for_style(word, self.lexer_config().braced_var)
                    == formal
        };
        if args.is_empty() {
            let expanded = command.expand_word.as_ref();
            return expanded.is_some_and(|expand| expand.first() == Some(&true)) && is_formal(head);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        matches!(args.as_slice(), [script] if is_formal(script))
            && scripts_in_frame(registry.facts(), head, &args) == [0]
    }

    /// Whether `script` is made of shipped commands that reach no other frame
    /// and define nothing.
    fn stays_in_its_frame(&self, script: &str) -> bool {
        let registry = self.profile_registry();
        let registry = registry.facts();
        commands(script, self.lexer_config()).iter().all(|command| {
            command.texts.split_first().is_some_and(|(head, args)| {
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                registry
                    .get(head)
                    .is_some_and(|spec| spec.procedure_definition.is_none())
                    && self.procedures_called(head).next().is_none()
                    && registry.frame_effect(head).is_none()
                    && !registry.call_traits(head, &args).intersects(
                        FRAME_REACH_TRAITS
                            | Traits::PERFORMS_SUBSTITUTION
                            | Traits::CREATES_SCOPE_ALIAS,
                    )
                    && registry
                        .arg_indices_for_role(head, &args, ArgRole::Body)
                        .is_empty()
            })
        })
    }
}
