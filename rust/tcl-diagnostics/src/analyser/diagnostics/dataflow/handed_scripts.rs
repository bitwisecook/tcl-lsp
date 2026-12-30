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

//! Variables that only a script handed to another command sets, and that
//! nothing uses (W211).
//!
//! The SSA form holds no assignment of `eval [list set x 5]`, nor of the
//! script in `h {set x 5}` where `h` runs its argument in its caller. Both run
//! in the procedure that spells them, so its text says whether `x` is used
//! (#3476).

use std::collections::{HashMap, HashSet};

use tcl_binding::var_refs::command_subst_texts_with_config;
use tcl_lexer::{LexerConfig, Span, TokenType, word_span_at};
use tcl_registry::evaluation_context::ScriptFrame;
use tcl_registry::facts::FactView;
use tcl_registry::frame_effect::{FrameArgLayout, FrameLevel};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::{ArgRole, FRAME_REACH_TRAITS, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::case_list::split_case_list;
use tcl_syntax::naming::{
    is_bare_var_name, is_qualified, key_holder_and_tail, split_element_ref, var_reference_for_style,
};

use super::super::helpers::body_slice;
use super::spelled_reads::{Naming, Setting, commands, scripts_in_frame};
use crate::analyser::Analyser;
use crate::script_arg::list_quoted_script_command;

/// What a procedure's text assigns out of the SSA form's sight.
#[derive(Default)]
struct Handed {
    /// Each name, and where to report it.
    assigned: Vec<(String, Span)>,
    /// Whether to collect the assignments that no script handed over makes.
    answers_for_all: bool,
    /// The commands it calls.
    calls: Vec<String>,
    /// Whether something may read a variable whose name the text does not show,
    /// as a command from elsewhere may.
    hides_reads: bool,
}

pub(super) fn words_of(command: &SegmentedCommand) -> Option<(&str, Vec<&str>)> {
    let (head, args) = command.texts.split_first()?;
    Some((head, args.iter().map(String::as_str).collect()))
}

fn words_in(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
}

pub(super) fn mentions(text: &str, name: &str) -> usize {
    words_in(text).filter(|word| *word == name).count()
}

/// Whether a call may read a variable whose name it does not show.
fn may_read_unseen(registry: FactView<'_>, head: &str, args: &[&str]) -> bool {
    registry
        .call_traits(head, args)
        .intersects(FRAME_REACH_TRAITS | Traits::PERFORMS_SUBSTITUTION | Traits::SOURCES_FILE)
        || [ArgRole::VarRead, ArgRole::VarCell]
            .into_iter()
            .flat_map(|role| registry.arg_indices_for_role(head, args, role))
            .filter_map(|index| args.get(index))
            // `h($i)` can only be an element of `h`.
            .map(|name| split_element_ref(name).map_or(*name, |(array, _)| array))
            .any(|name| name.contains(['$', '[']))
}

/// Adds the words of the scripts in `script` that may run in the global frame,
/// in whichever procedure they are written.
fn collect_global_words(
    script: &str,
    registry: FactView<'_>,
    config: LexerConfig,
    depth: u32,
    words: &mut HashSet<String>,
) {
    if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
        return;
    }
    for command in commands(script, config) {
        let Some((head, args)) = words_of(&command) else {
            continue;
        };
        for (token, text) in command.argv.iter().zip(&command.texts) {
            if token.kind != TokenType::Str {
                for inner in command_subst_texts_with_config(text, config) {
                    collect_global_words(&inner, registry, config, depth + 1, words);
                }
            }
        }
        let bodies = registry.arg_indices_for_role(head, &args, ArgRole::Body);
        if bodies.is_empty() {
            continue;
        }
        let invocation = registry.resolve_invocation(head, &args, registry.own_surface_query());
        for index in bodies {
            let Some(text) = args.get(index) else {
                continue;
            };
            let frame = invocation
                .as_ref()
                .and_then(|invocation| invocation.script_argument_context(index))
                .map(|context| context.frame);
            if frame == Some(ScriptFrame::Global) {
                words.extend(words_in(text).map(str::to_owned));
            } else {
                collect_global_words(text, registry, config, depth + 1, words);
            }
        }
    }
}

/// Whether a script is an argument a command runs, not text in plain sight.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HandedOver {
    No,
    InPlace,
    /// The call to report, as the script has no place of its own.
    From(Span),
    /// The word to report scripts handed over in, as `script` is text of its
    /// brackets. The brackets use the value of an assignment.
    Substituted(Span),
}

impl HandedOver {
    /// The place to report for a script that has none of its own.
    const fn outer(self) -> Option<Span> {
        match self {
            Self::From(span) | Self::Substituted(span) => Some(span),
            Self::No | Self::InPlace => None,
        }
    }
}

impl Analyser {
    /// The names that scripts run in the global frame (`after 0 {…}`,
    /// `uplevel #0 {…}`) may read.
    pub(in super::super) fn names_in_global_scripts(&self) -> HashSet<String> {
        let mut words = HashSet::new();
        let registry = self.profile_registry();
        collect_global_words(
            &self.source,
            registry.facts(),
            self.lexer_config(),
            0,
            &mut words,
        );
        words
    }

    pub(in super::super) fn emit_unused_in_handed_scripts(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        procedure: Option<&tcl_binding::command_binding::ir::Procedure>,
        scope_aliases: &HashSet<String>,
        defined_vars: &HashSet<String>,
    ) {
        // Where the SSA form cannot tell what reads a variable, or defines
        // none, as where a computed procedure name may replace any command
        // (#3568), the text also answers for the assignments in plain sight.
        let defines = |chain: &tcl_lowering::def_use::DefUseChain| {
            chain.definition.kind == tcl_lowering::def_use::DefKind::Statement
        };
        let mut handed = Handed {
            answers_for_all: fu.dynamic_names.reads || !fu.def_use.chains.values().any(defines),
            ..Handed::default()
        };
        let source = std::sync::Arc::clone(&self.source);
        let (body, at) = match procedure {
            Some(procedure) => {
                let at = Span::new(procedure.body_offset, procedure.body_offset);
                (procedure.body_source.as_deref(), fu.abs_span(at).start())
            }
            None if handed.answers_for_all => (Some(&*source), 0),
            None => (None, 0),
        };
        let Some(body) = body else {
            return;
        };
        self.collect_handed(body, at, HandedOver::No, 0, &mut handed);
        if handed.hides_reads {
            return;
        }
        let mut unused = HashMap::new();
        for (name, span) in &handed.assigned {
            let assigned = handed.assigned.iter().filter(|(other, _)| other == name);
            if mentions(body, name) > assigned.count()
                || procedure.is_some_and(|procedure| procedure.params.contains(name))
                || procedure.is_none() && self.is_read_outside_the_file(name)
                || scope_aliases.contains(name)
                || handed
                    .calls
                    .iter()
                    .any(|head| self.may_use_in_caller(head, name))
            {
                continue;
            }
            unused.entry(name.clone()).or_insert(*span);
        }
        if !unused.is_empty() {
            self.emit_unused_variable_spans(unused, defined_vars);
        }
    }

    /// Whether the interpreter itself reads the global `name`.
    fn is_read_outside_the_file(&self, name: &str) -> bool {
        let context = self.analysis_context();
        self.profile_registry()
            .facts()
            .is_externally_read(name, Some(context.context().authoring_query()))
    }

    /// Whether the procedure quotes `$name` only in values it assigns, and
    /// evaluates none: `set s {$a}` stores two characters.
    pub(super) fn quotes_only_in_values(
        &self,
        procedure: &tcl_binding::command_binding::ir::Procedure,
        name: &str,
    ) -> bool {
        let Some(body) = procedure.body_source.as_deref() else {
            return false;
        };
        let mut handed = Handed::default();
        self.collect_handed(body, 0, HandedOver::No, 0, &mut handed);
        let own = |head: &String| self.procedures_called(head).next().is_some();
        !handed.hides_reads
            && !handed.calls.iter().any(own)
            && commands(body, self.lexer_config()).iter().all(|command| {
                let Some((head, args)) = words_of(command) else {
                    return true;
                };
                let assigns = self.assigned_name(head, &args, false).is_some();
                command
                    .argv
                    .iter()
                    .zip(&command.texts)
                    .skip(1)
                    .all(|(token, text)| {
                        token.kind != TokenType::Str || assigns || mentions(text, name) == 0
                    })
            })
    }

    /// Collects from `script`, at `at`.
    fn collect_handed(
        &self,
        script: &str,
        at: u32,
        handed_over: HandedOver,
        depth: u32,
        found: &mut Handed,
    ) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            found.hides_reads = true;
            return;
        }
        for command in commands(script, self.lexer_config()) {
            self.collect_command(&command, at, handed_over, depth, found);
        }
    }

    fn collect_command(
        &self,
        command: &SegmentedCommand,
        at: u32,
        handed_over: HandedOver,
        depth: u32,
        found: &mut Handed,
    ) {
        let Some((head, args)) = words_of(command) else {
            return;
        };
        found.calls.push(head.to_owned());
        let place = |span: Span| Span::new(at + span.start(), at + span.end());
        let updates = handed_over != HandedOver::No;
        if (updates || found.answers_for_all)
            && !matches!(handed_over, HandedOver::Substituted(_))
            && self.procedures_called(head).next().is_none()
            && let Some(name) = self.assigned_name(head, &args, updates)
        {
            let word = command.argv.get(1).map(|word| place(word.span));
            if let Some(span) = handed_over.outer().or(word) {
                found.assigned.push((name.to_owned(), span));
            }
        }
        for (token, text) in command.argv.iter().zip(&command.texts) {
            if token.kind != TokenType::Str {
                let whole = || word_span_at(&*self.source, place(token.span));
                let word = handed_over.outer().unwrap_or_else(whole);
                let within = HandedOver::Substituted(word);
                for inner in command_subst_texts_with_config(text, self.lexer_config()) {
                    self.collect_handed(&inner, 0, within, depth + 1, found);
                }
            }
        }
        let registry = self.profile_registry();
        let registry = registry.facts();
        let in_place = registry.frame_effect(head).is_some_and(|frame| {
            frame.layout == FrameArgLayout::ScriptInSelectedFrame
                && frame.resolve(&args).0 == FrameLevel::Relative(0)
        });
        found.hides_reads |= !in_place && may_read_unseen(registry, head, &args)
            || registry
                .get_for_surface(head, registry.own_surface_query())
                .is_none()
                && self.procedures_called(head).next().is_none();
        self.collect_expressions(command, (head, &args), at, handed_over, depth, found);
        let runs = self.runs_its_argument(head, &args);
        let scripts = if in_place || runs {
            vec![args.len().saturating_sub(1)]
        } else {
            scripts_in_frame(registry, head, &args)
        };
        for index in scripts {
            let (Some(token), Some(text)) = (command.argv.get(index + 1), args.get(index)) else {
                continue;
            };
            if token.kind == TokenType::Str {
                let content = place(token.span).start() + u32::from(token.content_offset);
                let handed = match handed_over.outer() {
                    _ if !runs => handed_over,
                    Some(word) => HandedOver::From(word),
                    None => HandedOver::InPlace,
                };
                self.collect_handed(text, content, handed, depth + 1, found);
            } else if let Some(list) = list_quoted_script_command(registry, *token, text) {
                let call = handed_over.outer().unwrap_or_else(|| place(command.span));
                let caller = HandedOver::From(call);
                self.collect_command(&list, 0, caller, depth + 1, found);
            } else {
                found.hides_reads |= text.contains(['$', '[']);
            }
        }
        self.collect_case_list(command, (head, &args), at, handed_over, depth, found);
    }

    /// Collects from the commands that braced expressions substitute. An
    /// expression that is one computed value may read any variable.
    fn collect_expressions(
        &self,
        command: &SegmentedCommand,
        (head, args): (&str, &[&str]),
        at: u32,
        handed_over: HandedOver,
        depth: u32,
        found: &mut Handed,
    ) {
        let registry = self.profile_registry();
        for index in registry
            .facts()
            .arg_indices_for_role(head, args, ArgRole::Expr)
        {
            let (Some(token), Some(text)) = (command.argv.get(index + 1), args.get(index)) else {
                continue;
            };
            if token.kind != TokenType::Str {
                // `$x + 1` computes with the value, where `$x` may hold it all.
                let is_joined = command
                    .argv
                    .get(index + 2)
                    .is_some_and(|next| next.kind != TokenType::Str);
                found.hides_reads |= !is_joined
                    && command.single_token_word.get(index + 1) == Some(&true)
                    && matches!(token.kind, TokenType::Var | TokenType::Cmd);
                continue;
            }
            let span = Span::new(at + token.span.start(), at + token.span.end());
            let word = handed_over
                .outer()
                .unwrap_or_else(|| word_span_at(&*self.source, span));
            for inner in command_subst_texts_with_config(text, self.lexer_config()) {
                self.collect_handed(&inner, 0, HandedOver::Substituted(word), depth + 1, found);
            }
        }
    }

    /// Collects from the scripts of a case list in one word.
    fn collect_case_list(
        &self,
        command: &SegmentedCommand,
        (head, args): (&str, &[&str]),
        at: u32,
        handed_over: HandedOver,
        depth: u32,
        found: &mut Handed,
    ) {
        let registry = self.profile_registry();
        let registry = registry.facts();
        let surface = registry.own_surface_query();
        let Some((case, layout)) = registry.case_invocation(head, args, surface) else {
            // Computed words may leave open which one holds the scripts.
            found.hides_reads |= registry
                .get_for_surface(head, surface)
                .is_some_and(|spec| spec.case_list.is_some());
            return;
        };
        let Some(index) = layout.clause_list_index else {
            return;
        };
        let (Some(token), Some(list)) = (command.argv.get(index + 1), args.get(index)) else {
            return;
        };
        if token.kind != TokenType::Str {
            found.hides_reads |= list.contains(['$', '[']);
            return;
        }
        let start = at + token.span.start() + u32::from(token.content_offset);
        for clause in split_case_list(list, &case.shape()) {
            if let Some(body) = clause
                .body
                .map(tcl_syntax::case_list::Element::content_range)
                && let Some(script) = list.get(body.clone())
                && let Ok(offset) = u32::try_from(body.start)
            {
                self.collect_handed(script, start + offset, handed_over, depth + 1, found);
            }
        }
    }

    /// The variable a plain assignment sets, or `incr` where `updates` counts.
    fn assigned_name<'a>(&self, head: &str, args: &[&'a str], updates: bool) -> Option<&'a str> {
        let registry = self.profile_registry();
        let registry = registry.facts();
        let hook = registry
            .resolve_invocation(head, args, registry.own_surface_query())?
            .facts()
            .lowering_hook;
        let assigns = hook == Some(LoweringHookId::Set) && args.len() == 2
            || updates && hook == Some(LoweringHookId::Incr);
        args.first()
            .copied()
            .filter(|name| assigns && is_bare_var_name(name) && !is_qualified(name.as_bytes()))
    }

    /// Whether `head` is a procedure of the document that sets or names
    /// `name`, which it may do in its caller.
    fn may_use_in_caller(&self, head: &str, name: &str) -> bool {
        self.setting_in_caller(head, Naming::No, name) != Setting::No
            || self
                .procedures_called(head)
                .filter_map(|procedure| body_slice(&self.source, procedure.body_span))
                .any(|body| mentions(&body, name) > 0)
    }

    /// The document's procedures that a call of `head` may reach.
    pub(in super::super) fn procedures_called(
        &self,
        head: &str,
    ) -> impl Iterator<Item = &tcl_binding::declarations::ProcDef> {
        let wanted = key_holder_and_tail(head).1.to_owned();
        self.result
            .all_procs
            .values()
            .filter(move |procedure| key_holder_and_tail(&procedure.name).1 == wanted)
    }

    /// Whether `head` is a procedure of the document that only runs its one
    /// argument in its caller.
    fn runs_its_argument(&self, head: &str, args: &[&str]) -> bool {
        let mut answers = self.procedures_called(head).peekable();
        if args.len() != 1 || answers.peek().is_none() {
            return false;
        }
        let grammar = self.lexer_config().braced_var;
        let registry = self.profile_registry();
        answers.all(|procedure| {
            let [formal] = procedure.params.as_slice() else {
                return false;
            };
            let Some(body) = body_slice(&self.source, procedure.body_span) else {
                return false;
            };
            let own = commands(&body, self.lexer_config());
            let [command] = own.as_slice() else {
                return false;
            };
            words_of(command).is_some_and(|(head, args)| {
                registry.facts().frame_effect(head).is_some_and(|frame| {
                    let (level, scripts) = frame.resolve(&args);
                    frame.layout == FrameArgLayout::ScriptInSelectedFrame
                        && level == FrameLevel::Relative(1)
                        && matches!(scripts, [script] if script.starts_with('$')
                            && var_reference_for_style(script, grammar) == formal.name)
                })
            })
        })
    }
}
