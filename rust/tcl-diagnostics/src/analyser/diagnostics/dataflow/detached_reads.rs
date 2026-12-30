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

//! Reads in a script that another script catches and that runs elsewhere or
//! later (W210, #3590).
//!
//! `catch {after 0 {puts $x}}` hides nothing: the event loop runs `puts $x` in
//! the global frame, with no `catch` around it. The SSA form follows no script
//! that a caught one hands over, nor one that a procedure runs for its caller,
//! so the text answers, for names that the document only reads.

use tcl_binding::var_refs::command_subst_texts_with_config;
use tcl_lexer::{Span, TokenType};
use tcl_registry::facts::FactView;
use tcl_registry::hover::ScriptTiming;
use tcl_registry::registry::ControlArmSemantics;
use tcl_registry::special_vars::SpecialVarSpec;
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::naming::{is_qualified, var_reference_for_style};

use super::handed_scripts::words_of;
use super::method_reads::is_computed;
use super::relayed_scripts::{NeverRun, Relayed};
use super::spelled_reads::{
    SpelledReads, commands, scripts_in_frame, spelled_names, variable_base,
};
use crate::analyser::Analyser;

/// A read in a script that the SSA form does not follow.
struct Read {
    name: String,
    span: Span,
    /// How often the call that runs the script spells the name in arguments it
    /// makes no use of.
    ignored: usize,
    /// Whether the script runs in place, after whatever came before.
    in_place: bool,
}

/// Where a script stands.
#[derive(Clone, Copy)]
struct Place {
    at: u32,
    depth: u32,
    caught: bool,
}

impl Analyser {
    /// Reports the names that no text of the document sets, read in a script
    /// that a caught one runs in another frame or later.
    pub(in crate::analyser) fn emit_reads_in_detached_scripts(
        &mut self,
        cu: &tcl_unit::api::CompilationUnit,
    ) {
        let mut reads = Vec::new();
        let source = std::sync::Arc::clone(&self.source);
        let top = Place {
            at: 0,
            depth: 0,
            caught: false,
        };
        self.collect_detached(&source, top, &NeverRun::of(cu), &mut reads);
        if reads.is_empty() || self.sets_an_unspelled_name() {
            return;
        }
        for Read {
            name,
            span: read,
            ignored,
            in_place,
        } in reads
        {
            let known = |span: Span| span.start() <= read.start() && read.end() <= span.end();
            if !self.is_only_read(&name, ignored)
                || in_place && !self.shows_every_command(&source, 0)
                || self.result.diagnostics.iter().any(|diagnostic| {
                    diagnostic.code == tcl_core_types::DiagCode::W210 && known(diagnostic.span)
                })
            {
                continue;
            }
            self.report_unset_read(&name, read, &std::collections::HashSet::new());
        }
    }

    /// Whether each command `script` runs, outside the bodies of procedures, is
    /// a shipped one or the document's own.
    fn shows_every_command(&self, script: &str, depth: u32) -> bool {
        let registry = self.profile_registry();
        let registry = registry.facts();
        let config = self.lexer_config();
        let nested = |text: &str| {
            command_subst_texts_with_config(text, config)
                .iter()
                .all(|inner| self.shows_every_command(inner, depth + 1))
        };
        !MAX_BRACKET_TEXT_DEPTH.exceeded(depth)
            && commands(script, config).iter().all(|command| {
                let Some((head, words)) = words_of(command) else {
                    return true;
                };
                let traits = registry.call_traits(head, &words);
                let runs = |role, of: &dyn Fn(&str) -> bool| {
                    registry
                        .arg_indices_for_role(head, &words, role)
                        .into_iter()
                        .filter_map(|index| words.get(index))
                        .all(|word| of(word))
                };
                (self.procedures_called(head).next().is_some()
                    || registry
                        .get_for_surface(head, registry.own_surface_query())
                        .is_some())
                    && !traits.contains(Traits::SOURCES_FILE)
                    && (traits.contains(Traits::DEFINES_PROCEDURE)
                        || command.texts.iter().all(|word| nested(word))
                            && runs(ArgRole::Expr, &nested)
                            && runs(ArgRole::Body, &|word| {
                                !word.starts_with(['$', '['])
                                    && self.shows_every_command(word, depth + 1)
                            }))
            })
    }

    /// Whether the document spells `name` only to read it, but for `ignored`
    /// words, and loads no file that may set it.
    fn is_only_read(&self, name: &str, ignored: usize) -> bool {
        let profile_registry = self.profile_registry();
        let registry = profile_registry.facts();
        let context = self.analysis_context();
        let query = context.context().authoring_query();
        let words = || {
            self.source
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .filter(|word| !word.is_empty())
        };
        let base = |name: &str| variable_base(name).to_owned();
        let reads = spelled_names(&self.source, self.lexer_config());
        // `bind` runs only where Tk has made its variables.
        let from_a_package = profile_registry
            .special_var(name)
            .is_some_and(SpecialVarSpec::comes_with_a_package);
        !from_a_package
            && registry.special_var_in_dialect(name, Some(query)).is_none()
            && words().filter(|word| *word == name).count()
                == reads.iter().filter(|read| base(read) == name).count() + ignored
            && !words().any(|word| {
                registry
                    .get_for_surface(word, registry.own_surface_query())
                    .is_some_and(|spec| spec.traits.contains(Traits::SOURCES_FILE))
            })
    }

    /// Whether the document may set a variable that it does not spell. Where a
    /// procedure links its own arguments, the calls to it spell them.
    fn sets_an_unspelled_name(&self) -> bool {
        let links_arguments = std::cell::Cell::new(false);
        let writes = self.any_command(&self.source, true, 0, &|command| {
            let links = self.links_its_arguments(command);
            links_arguments.set(links_arguments.get() || links);
            !links && self.writes_computed_name(command)
        });
        writes
            || links_arguments.get()
                && (self.any_command(&self.source, false, 0, &|command| {
                    self.calls_a_procedure_with(command, &is_computed)
                }) || self.any_command(&self.source, true, 0, &|command| {
                    self.calls_a_procedure_with(command, &|word| {
                        is_computed(word) && !self.is_an_argument(word)
                    })
                }))
    }

    /// Whether every name that the call links and does not spell is an argument
    /// of the procedure around it.
    fn links_its_arguments(&self, command: &SegmentedCommand) -> bool {
        let registry = self.profile_registry();
        words_of(command).is_some_and(|(head, words)| {
            registry
                .facts()
                .call_traits(head, &words)
                .contains(Traits::CREATES_SCOPE_ALIAS)
                && words
                    .iter()
                    .all(|word| !is_computed(word) || self.is_an_argument(word))
        })
    }

    /// Whether `word` is `$name`, with the name of some procedure's argument.
    fn is_an_argument(&self, word: &str) -> bool {
        let name = var_reference_for_style(word, self.lexer_config().braced_var);
        // drift-ok: compares the names of arguments, and resolves no command
        let mut procedures = self.result.all_procs.values();
        word.starts_with('$')
            && procedures.any(|it| it.params.iter().any(|formal| formal.name == name))
    }

    fn calls_a_procedure_with(
        &self,
        command: &SegmentedCommand,
        holds: &dyn Fn(&str) -> bool,
    ) -> bool {
        command
            .texts
            .first()
            .is_some_and(|head| self.procedures_called(head).next().is_some())
            && command
                .argv
                .iter()
                .zip(&command.texts)
                .skip(1)
                .any(|(token, text)| token.kind != TokenType::Str && holds(text))
    }

    fn collect_detached(
        &self,
        script: &str,
        place: Place,
        never_run: &NeverRun,
        reads: &mut Vec<Read>,
    ) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(place.depth) {
            return;
        }
        let registry = self.profile_registry();
        let registry = registry.facts();
        for command in commands(script, self.lexer_config()) {
            let Some((head, args)) = command.texts.split_first() else {
                continue;
            };
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            if self.procedures_called(head).next().is_some() {
                if !place.caught {
                    self.reads_relayed(&command, place.at, never_run, reads);
                }
                continue;
            }
            let traits = registry.call_traits(head, &words);
            let defines = traits.contains(Traits::DEFINES_PROCEDURE);
            let in_frame = scripts_in_frame(registry, head, &words);
            for index in registry.arg_indices_for_role(head, &words, ArgRole::Body) {
                let (Some(token), Some(text)) = (command.argv.get(index + 1), words.get(index))
                else {
                    continue;
                };
                if token.kind != TokenType::Str {
                    continue;
                }
                let at = place.at + token.span.start() + u32::from(token.content_offset);
                let catches = registry.control_arm_semantics(head, &words, index)
                    == Some(ControlArmSemantics::CompletionBoundary);
                let detached = !defines && !in_frame.contains(&index);
                if detached && (place.caught || runs_later(registry, head, &words, index)) {
                    self.reads_unset_in(text, at, reads, None);
                    continue;
                }
                let inner = Place {
                    at,
                    depth: place.depth + 1,
                    caught: !defines && !detached && (place.caught || catches),
                };
                self.collect_detached(text, inner, never_run, reads);
            }
        }
    }

    /// The reads in the scripts that a procedure runs for its caller.
    fn reads_relayed(
        &self,
        command: &SegmentedCommand,
        at: u32,
        never_run: &NeverRun,
        reads: &mut Vec<Read>,
    ) {
        let Some((head, args)) = command.texts.split_first() else {
            return;
        };
        let Some(uses) = self.relayed_arguments(head, args.len(), never_run) else {
            return;
        };
        let words = || command.argv[1..].iter().zip(args).zip(&uses);
        let ignored: Vec<&str> = words()
            .filter(|(_, how)| **how == Relayed::Ignored)
            .map(|((_, text), _)| text.as_str())
            .collect();
        for ((token, text), how) in words() {
            if *how == Relayed::AsScript && token.kind == TokenType::Str {
                let at = at + token.span.start() + u32::from(token.content_offset);
                self.reads_unset_in(text, at, reads, Some(&ignored));
            }
        }
    }

    /// The first read of each name in `script` ahead of what sets it. `ignored`
    /// holds the other words of the call that runs it in place.
    fn reads_unset_in(
        &self,
        script: &str,
        at: u32,
        reads: &mut Vec<Read>,
        ignored: Option<&[&str]>,
    ) {
        let registry = self.profile_registry();
        let mut names = spelled_names(script, self.lexer_config());
        names.sort_unstable();
        names.dedup();
        for spelled in names {
            let name = variable_base(&spelled);
            if is_qualified(name.as_bytes()) {
                continue;
            }
            let read = SpelledReads::new(&spelled, registry.facts(), self.lexer_config(), false)
                .first_unset(script, at);
            if let Some(read) = read {
                reads.push(Read {
                    name: name.to_owned(),
                    span: read,
                    ignored: ignored
                        .unwrap_or_default()
                        .iter()
                        .filter(|word| **word == name)
                        .count(),
                    in_place: ignored.is_some(),
                });
            }
        }
    }
}

/// Whether the call only stores the script at `index`.
fn runs_later(registry: FactView<'_>, head: &str, words: &[&str], index: usize) -> bool {
    registry
        .resolve_invocation(head, words, registry.own_surface_query())
        .and_then(|invocation| invocation.script_argument_context(index))
        .is_some_and(|context| context.timing != ScriptTiming::SameInvocation)
}
