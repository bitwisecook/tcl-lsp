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

//! Reads of a variable that nothing sets in a `TclOO` method (#2607).
//!
//! A method runs in a namespace its object selects, so the SSA form gives its
//! variables no version and the method's text decides. Beyond its parameters
//! the frame holds only the variables its own class declares: a superclass's
//! `variable` binds nothing in it. A command the document defines outside the
//! global namespace may stand before the shipped one of that name, and a
//! method called on the object may reach back into the frame.
//!
//! A variable the class declares exists only once something writes it. It is
//! reported where the document shows every way to reach it and none does.

use std::collections::HashSet;

use tcl_binding::command_binding::ModuleCommandMutations;
use tcl_binding::command_binding::ir::OoDefinitionEvidence;
use tcl_lexer::{Span, TokenType};
use tcl_registry::definer::DefinerFamily;
use tcl_registry::script_body_flow::{ScriptBodyFlow, script_body_flow};
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::SegmentedCommand;
use tcl_syntax::naming::{is_bare_var_name, is_qualified, key_holder_and_tail};

use super::super::helpers::{body_slice, source_slice};
use super::spelled_reads::{
    Naming, Setting, SpelledReads, commands, scripts_in_frame, set_names, spelled_names,
    variable_base,
};
use crate::analyser::Analyser;
use tcl_binding::declarations::{ClassDef, MethodDef};

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
}

pub(super) fn is_computed(word: &str) -> bool {
    word.contains(['$', '['])
}

fn methods(class: &ClassDef) -> impl Iterator<Item = &MethodDef> {
    class
        .methods
        .values()
        .chain(class.class_methods.values())
        .chain(&class.constructors)
        .chain(&class.destructor)
}

/// A method's body, and what its frame holds when it is entered.
struct MethodText<'a> {
    params: HashSet<&'a str>,
    /// The variables its class declares.
    declared: &'a [String],
    /// Whether another part of the document may declare more.
    open: bool,
    span: Span,
}

impl<'a> MethodText<'a> {
    fn of(method: &'a MethodDef, declared: &'a [String], open: bool) -> Self {
        Self {
            params: method.params.iter().map(|param| &*param.name).collect(),
            declared,
            open,
            span: method.body_span,
        }
    }
}

impl Analyser {
    pub(in super::super) fn emit_unset_method_reads(
        &mut self,
        evidence: OoDefinitionEvidence,
        mutations: &ModuleCommandMutations,
    ) {
        if evidence.dynamic_target
            || self.any_command(&self.source, true, 0, &|command| {
                self.names_a_computed_command(command)
            })
        {
            return;
        }
        let mut reads: Vec<_> = {
            let methods = self.method_texts();
            let closed = std::cell::OnceCell::new();
            methods
                .iter()
                .flat_map(|method| self.unset_method_reads(method, mutations, &closed))
                .collect()
        };
        reads.sort_by_key(|(_, read, _)| read.start());
        for (name, read, similar) in reads {
            self.report_unset_read(&name, read, &similar);
        }
    }

    fn method_texts(&self) -> Vec<MethodText<'_>> {
        let of_classes = self
            .result
            .all_classes
            .iter()
            .filter(|(name, class)| {
                !class.via_define
                    && self
                        .class_definer_grammar(name)
                        .is_some_and(|grammar| grammar.family == DefinerFamily::TclOo)
            })
            .flat_map(|(_, class)| {
                methods(class).map(move |method| {
                    MethodText::of(method, &class.variables, class.member_set_incomplete)
                })
            });
        let of_objects = self.result.object_methods.values().flatten();
        of_classes
            .chain(of_objects.map(|method| MethodText::of(&method.def, &[], true)))
            .filter(|method| !method.span.is_empty())
            .collect()
    }

    fn unset_method_reads(
        &self,
        method: &MethodText<'_>,
        mutations: &ModuleCommandMutations,
        closed: &std::cell::OnceCell<bool>,
    ) -> Vec<(String, Span, HashSet<String>)> {
        let Some(body) = body_slice(&self.source, method.span) else {
            return Vec::new();
        };
        if self.any_command(&body, false, 0, &|command| {
            self.writes_computed_name(command)
        }) || self.may_run_a_stand_in(&body, mutations)
        {
            return Vec::new();
        }
        let registry = self.profile_registry();
        let registry = registry.facts();
        let config = self.lexer_config();
        let set: HashSet<String> = set_names(&body, registry, config).into_iter().collect();
        let unpacks = self.any_command(&body, false, 0, &|command| {
            self.unpacks_a_dictionary(command)
        });
        let start = method.span.start();
        let braced = self.source.as_bytes().get(start as usize) == Some(&b'{');
        let at = start + u32::from(braced);
        let mut names = spelled_names(&body, config);
        names.sort_unstable();
        names.dedup();
        names.retain(|name| {
            let elsewhere = method.params.contains(&**name)
                || unpacks && !set.contains(name)
                || method.open && self.declared_elsewhere(name);
            is_bare_var_name(name)
                && !is_qualified(name.as_bytes())
                && !elsewhere
                && (!method.declared.contains(name)
                    || self.never_written(name) && *closed.get_or_init(|| self.shows_every_write()))
        });
        let mut missing = Vec::new();
        for name in names {
            let linked = self.a_method_links(&name);
            let sets = |head: &str, naming| self.setting_in_method(head, naming, &name, linked);
            let read = SpelledReads::new(&name, registry, config, false)
                .with_procedures(&sets)
                .with_loops_that_run(true)
                .first_unset(&body, at)
                .filter(|_| !self.is_reported_unset(&name, method.span));
            if let Some(read) = read {
                missing.push((name, read, set.clone()));
            }
        }
        missing
    }

    /// Whether the dataflow of the body at `span` reported `name` already.
    fn is_reported_unset(&self, name: &str, span: Span) -> bool {
        self.result.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == tcl_core_types::DiagCode::W210
                && span.start() <= diagnostic.span.start()
                && diagnostic.span.end() <= span.end()
                && self
                    .source
                    .get(diagnostic.span.as_range())
                    .is_some_and(|read| {
                        let read = read.strip_prefix('$').unwrap_or(read);
                        let braced = read.strip_prefix('{').and_then(|r| r.strip_suffix('}'));
                        braced.unwrap_or(read) == name
                    })
        })
    }

    /// Whether `holds` holds for a command of `text`, or of a script in it. With
    /// `data`, every braced word is taken for a script.
    pub(super) fn any_command(
        &self,
        text: &str,
        data: bool,
        depth: u32,
        holds: &dyn Fn(&SegmentedCommand) -> bool,
    ) -> bool {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return true;
        }
        let config = self.lexer_config();
        let registry = self.profile_registry();
        commands(text, config).iter().any(|command| {
            if holds(command) {
                return true;
            }
            let Some((head, args)) = command.texts.split_first() else {
                return false;
            };
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let of = |role| registry.facts().arg_indices_for_role(head, &args, role);
            let (scripts, expressions) = (
                scripts_in_frame(registry.facts(), head, &args),
                of(ArgRole::Expr),
            );
            command
                .texts
                .iter()
                .zip(&command.argv)
                .enumerate()
                .any(|(word, (text, token))| {
                    let is = |indices: &[usize]| word > 0 && indices.contains(&(word - 1));
                    let braced = token.kind == TokenType::Str;
                    braced
                        && (data || is(&scripts))
                        && self.any_command(text, data, depth + 1, holds)
                        || (data || !braced || is(&expressions))
                            && tcl_binding::var_refs::command_subst_texts_with_config(text, config)
                                .iter()
                                .any(|script| self.any_command(script, data, depth + 1, holds))
                })
        })
    }

    /// Whether the call sets a variable whose name it computes.
    pub(super) fn writes_computed_name(&self, command: &SegmentedCommand) -> bool {
        let Some((head, args)) = command.texts.split_first() else {
            return false;
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let registry = self.profile_registry();
        let registry = registry.facts();
        let links = registry
            .call_traits(head, &args)
            .contains(Traits::CREATES_SCOPE_ALIAS);
        [ArgRole::VarWrite, ArgRole::VarCell, ArgRole::LoopVarList]
            .into_iter()
            .flat_map(|role| registry.arg_indices_for_role(head, &args, role))
            .filter_map(|index| args.get(index))
            .chain(args.last().filter(|_| links))
            .any(|name| is_computed(variable_base(name)))
    }

    /// Whether the call defines, renames or deletes a command whose name the
    /// text does not end.
    fn names_a_computed_command(&self, command: &SegmentedCommand) -> bool {
        let Some((head, args)) = command.texts.split_first() else {
            return false;
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let registry = self.profile_registry();
        let registry = registry.facts();
        registry
            .resolve_invocation(head, &args, registry.own_surface_query())
            .is_some_and(|invocation| invocation.facts().effects.legacy().command_table_mutation)
            && command
                .argv
                .iter()
                .zip(&command.texts)
                .skip(1)
                .any(|(word, text)| {
                    word.kind != TokenType::Str && is_computed(key_holder_and_tail(text).1)
                })
    }

    /// Whether the call binds variables named by a dictionary's keys.
    fn unpacks_a_dictionary(&self, command: &SegmentedCommand) -> bool {
        let Some((head, args)) = command.texts.split_first() else {
            return false;
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let registry = self.profile_registry();
        let registry = registry.facts();
        registry
            .resolve_invocation(head, &args, registry.own_surface_query())
            .is_some_and(|invocation| {
                matches!(
                    script_body_flow(&invocation.facts()),
                    ScriptBodyFlow::DictionaryScope(_)
                )
            })
    }

    /// Whether `body` spells a command that the document defines outside the
    /// global namespace, which the object may find first.
    fn may_run_a_stand_in(&self, body: &str, mutations: &ModuleCommandMutations) -> bool {
        let registry = self.profile_registry();
        let spelled: HashSet<&str> = words(body)
            .filter(|word| registry.get(word).is_some())
            .collect();
        let mut previous = "";
        self.source.split_whitespace().any(|word| {
            let head = previous.trim_start_matches(['{', '[', '"', ';']);
            previous = word;
            let (holder, tail) = key_holder_and_tail(word.trim_end_matches(['}', ']', '"', ';']));
            spelled.contains(tail)
                && (!holder.is_empty()
                    && registry
                        .get(word.trim_start_matches(['{', '[', '"']))
                        .is_none()
                    || registry
                        .get(head)
                        .is_some_and(|spec| spec.traits.contains(Traits::DEFINES_PROCEDURE)))
        }) || spelled
            .iter()
            .any(|word| mutations.rebinds_tail_outside_global(word))
    }

    /// Whether a method of the document spells both `name` and a command that
    /// reaches another frame.
    fn a_method_links(&self, name: &str) -> bool {
        let registry = self.profile_registry();
        self.method_texts()
            .iter()
            .filter_map(|method| source_slice(&self.source, method.span))
            .any(|text| {
                words(&text).any(|word| word == name)
                    && words(&text).any(|word| registry.facts().frame_effect(word).is_some())
            })
    }

    /// What a call spelled `head` in a method may do to its variable `name`: a
    /// command no procedure here answers to may be a method.
    fn setting_in_method(&self, head: &str, naming: Naming, name: &str, linked: bool) -> Setting {
        if self.names_a_procedure(head) {
            self.setting_in_caller(head, naming, name)
        } else if naming != Naming::No || linked {
            Setting::OutOfSight
        } else {
            Setting::No
        }
    }

    fn names_a_procedure(&self, head: &str) -> bool {
        let tail = key_holder_and_tail(head).1;
        let mut procedures = self.result.all_procs.keys();
        procedures.any(|name| key_holder_and_tail(name).1 == tail)
    }

    /// The places the document spells `name` other than to substitute it.
    fn spelled_plainly<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.source.match_indices(name).filter_map(move |(at, _)| {
            let before = &self.source[..at];
            let after = &self.source[at + name.len()..];
            let in_word = |c: char| c.is_alphanumeric() || c == '_';
            let whole = !before.ends_with(in_word) && !after.starts_with(in_word);
            (whole && !before.ends_with('$') && !before.ends_with("${")).then_some(before)
        })
    }

    fn declares(&self, before: &str) -> bool {
        let command = before
            .rsplit(['\n', ';', '{', '['])
            .next()
            .unwrap_or_default();
        let registry = self.profile_registry();
        let commands = commands(command, self.lexer_config());
        let head = commands.first().and_then(|command| command.texts.first());
        head.is_some_and(|head| {
            registry
                .facts()
                .call_traits(head, &[])
                .contains(Traits::CREATES_SCOPE_ALIAS)
        })
    }

    fn declared_elsewhere(&self, name: &str) -> bool {
        self.spelled_plainly(name)
            .any(|before| self.declares(before))
    }

    /// Whether the document only declares and substitutes `name`.
    fn never_written(&self, name: &str) -> bool {
        self.spelled_plainly(name)
            .all(|before| self.declares(before))
    }

    /// Whether every write to an object's variables would name them in this
    /// document: it computes no name or script, runs no command it does not
    /// show, and derives no class from one elsewhere.
    fn shows_every_write(&self) -> bool {
        let registry = self.profile_registry();
        let registry = registry.facts();
        let shown = |name: &str| {
            let tail = key_holder_and_tail(name).1;
            let mut classes = self.result.all_classes.keys();
            classes.any(|class| key_holder_and_tail(class).1 == tail)
        };
        let derived = self.result.all_classes.values().all(|class| {
            !class.inheritance_unknown
                && !class.member_set_incomplete
                && class
                    .superclasses
                    .iter()
                    .chain(&class.mixins)
                    .all(|name| shown(name))
        });
        let hides = |command: &SegmentedCommand| {
            let Some((head, args)) = command.texts.split_first() else {
                return false;
            };
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let runs = registry.arg_indices_for_role(head, &args, ArgRole::Body);
            is_computed(head) && args.iter().any(|word| is_computed(word))
                || self.writes_computed_name(command)
                || self.unpacks_a_dictionary(command)
                || runs.into_iter().any(|index| {
                    command
                        .argv
                        .get(index + 1)
                        .is_some_and(|word| word.kind != TokenType::Str)
                        && args.get(index).is_some_and(|word| is_computed(word))
                })
        };
        let unseen = |command: &SegmentedCommand| {
            let Some((head, args)) = command.texts.split_first() else {
                return false;
            };
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let traits = registry.call_traits(head, &args);
            let known = registry.get(head).is_some() || self.names_a_procedure(head) || shown(head);
            !is_computed(head) && !known || traits.contains(Traits::SOURCES_FILE)
        };
        let procedures = self.result.all_procs.values().map(|own| own.body_span);
        derived
            && self.workspace_classes.is_empty()
            && self.result.package_requires.is_empty()
            && !self.any_command(&self.source, true, 0, &hides)
            && !self.any_command(&self.source, false, 0, &unseen)
            && !procedures
                .chain(self.method_texts().iter().map(|method| method.span))
                .filter_map(|span| body_slice(&self.source, span))
                .any(|body| self.any_command(&body, false, 0, &unseen))
    }
}
