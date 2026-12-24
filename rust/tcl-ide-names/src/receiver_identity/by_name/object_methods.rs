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

//! Methods installed on one object: `oo::objdefine one method m`, the block
//! form, and `oo::define C self { method m }`, read by name.
//!
//! Such a method is reached only through its object, so its references are the
//! calls that name the same binding and the `my m` calls in the object's own
//! methods. Another instance of the class is never a call site.

use tcl_binding::declarations::ObjectMethodDef;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::{Span, Token, TokenType};
use tcl_model::class_members::MemberSide;
use tcl_registry::definer::{
    DeclaredMemberVisibility, DefinitionBodyGrammar, MemberRefKind, MethodReach,
};
use tcl_registry::{ArgRole, MethodDispatchKind};
use tcl_source::segment::{
    SegmentedCommand, braced_body_source_region, segment_commands_with_offset_and_config,
};

use super::{NamedScan, sole_token, whole_variable};
use crate::variable_queries::source_frame_extent;

/// What a written receiver names.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ObjectBinding {
    /// A variable of one procedure or method frame.
    Variable(String, Option<(u32, u32)>),
    /// An object command, class commands included.
    Command(String),
}

/// The declarations and the call sites of one per-object method.
#[derive(Debug, Default)]
pub struct ObjectMethodSites {
    /// The name word of each declaration.
    pub declarations: Vec<Span>,
    /// The method word of each call, and of each definition word that names
    /// the method (`filter m`, `deletemethod m`, `forward f my m`).
    pub calls: Vec<Span>,
}

/// The edits of a per-object method rename.
#[derive(Debug, Default)]
pub struct ObjectMethodRename {
    /// The method's current name.
    pub name: String,
    /// Every word that names the method.
    pub sites: Vec<Span>,
    /// Words that spell the name and name another object's method.
    pub others: Vec<Span>,
}

/// The per-object method the cursor names, in its declaration, in a call
/// through the object, or in a `my` call of a sibling method.
#[must_use]
pub fn object_method_sites_at(
    analysis: &AnalysisResult,
    source: &str,
    cursor: u32,
) -> Option<ObjectMethodSites> {
    if analysis.object_methods.is_empty() {
        return None;
    }
    let scan = NamedScan::new(analysis, source)?;
    let (name, bindings) = scan
        .object_method_declared_at(cursor)
        .or_else(|| scan.object_method_called_at(cursor))?;
    Some(scan.object_method_sites(&name, &bindings))
}

/// The rename of the per-object method at `cursor` to `new_name`, or why it
/// would change the program. `None` when the cursor names no such method.
#[must_use]
pub fn object_method_rename_at(
    analysis: &AnalysisResult,
    source: &str,
    cursor: u32,
    new_name: &str,
) -> Option<Result<ObjectMethodRename, String>> {
    if analysis.object_methods.is_empty() {
        return None;
    }
    let scan = NamedScan::new(analysis, source)?;
    let (name, bindings) = scan
        .object_method_declared_at(cursor)
        .or_else(|| scan.object_method_called_at(cursor))?;
    Some(scan.object_method_rename(name, &bindings, new_name))
}

impl NamedScan<'_, '_> {
    fn object_method_rename(
        &self,
        name: String,
        bindings: &[ObjectBinding],
        new_name: &str,
    ) -> Result<ObjectMethodRename, String> {
        let grammar = tcl_registry::definer::tcloo_grammar()
            .ok_or_else(|| format!("`{name}` has no known definition command"))?;
        if grammar.member_default_exported(&name) != grammar.member_default_exported(new_name) {
            return Err(format!(
                "renaming `{name}` to `{new_name}` would change whether the object exports it"
            ));
        }
        for taken in [name.as_str(), new_name] {
            if grammar
                .builtin_object_method(taken, MethodReach::SelfDispatch)
                .is_some()
            {
                return Err(format!("`{taken}` is a method every object has"));
            }
            for binding in bindings {
                if let Some(class) = self.class_method_behind(binding, taken) {
                    return Err(format!(
                        "the object's class `{class}` also has a method `{taken}`"
                    ));
                }
            }
        }
        let clash = self.object_records().any(|(key, record)| {
            record.def.name == new_name && bindings.contains(&self.record_binding(key, record))
        });
        if clash {
            return Err(format!("the object already has a method `{new_name}`"));
        }
        let sites = self.object_method_sites(&name, bindings);
        let mut others: Vec<Span> = self
            .object_records()
            .filter(|(key, record)| {
                record.def.name == name && !bindings.contains(&self.record_binding(key, record))
            })
            .map(|(_, record)| record.def.name_span)
            .collect();
        self.visit_object_calls(&mut |called, selector, receivers| {
            let elsewhere = receivers.iter().all(|receiver| {
                !bindings.contains(receiver)
                    && matches!(receiver, ObjectBinding::Command(command)
                        if self.is_declared(command) || self.has_object_record(receiver))
            });
            if called == name && elsewhere {
                others.push(selector);
            }
            false
        });
        // A variable may hold any object, so only commands are told apart.
        if bindings
            .iter()
            .any(|binding| matches!(binding, ObjectBinding::Variable(..)))
        {
            others.clear();
        }
        Ok(ObjectMethodRename {
            name,
            sites: sites.declarations.into_iter().chain(sites.calls).collect(),
            others,
        })
    }

    /// The class whose method of that name a call reaches when the object has
    /// none of its own.
    fn class_method_behind(&self, binding: &ObjectBinding, name: &str) -> Option<&str> {
        let (class, side) = match binding {
            ObjectBinding::Command(command) if self.analysis.all_classes.contains_key(command) => {
                (command, MemberSide::ClassObject)
            }
            ObjectBinding::Command(command) => (
                &self
                    .analysis
                    .instance_command_bindings
                    .iter()
                    .find(|created| &created.qualified_name == command)?
                    .class_q,
                MemberSide::Instance,
            ),
            ObjectBinding::Variable(variable, _) => (
                self.analysis.instance_classes.get(variable)?,
                MemberSide::Instance,
            ),
        };
        self.analysis
            .class_hierarchy()
            .mro_or_self(class)
            .iter()
            .filter_map(|class| self.analysis.all_classes.get(class))
            .find(|class| match side {
                MemberSide::Instance => class.methods.contains_key(name),
                MemberSide::ClassObject => class.class_methods.contains_key(name),
            })
            .map(|class| class.qualified_name.as_str())
    }

    fn object_records(&self) -> impl Iterator<Item = (&str, &ObjectMethodDef)> {
        self.analysis
            .object_methods
            .iter()
            .flat_map(|(key, records)| records.iter().map(move |record| (key.as_str(), record)))
    }

    fn has_object_record(&self, binding: &ObjectBinding) -> bool {
        self.object_records()
            .any(|(key, record)| self.record_binding(key, record) == *binding)
    }

    /// The binding a record is filed under. A loop that folds its variable
    /// files the record under the variable and under each object command.
    fn record_binding(&self, key: &str, record: &ObjectMethodDef) -> ObjectBinding {
        let offset = record.objdefine_offset;
        let written = self
            .source
            .get(offset as usize..)
            .and_then(|rest| rest.split(char::is_whitespace).next())
            .unwrap_or_default();
        if whole_variable(written, self.config) == Some(key) {
            ObjectBinding::Variable(key.to_owned(), source_frame_extent(self.analysis, offset))
        } else {
            self.command_binding(key, offset)
        }
    }

    fn command_binding(&self, word: &str, offset: u32) -> ObjectBinding {
        ObjectBinding::Command(self.command_name(word, offset).unwrap_or_else(|| {
            tcl_syntax::naming::qualify(
                &crate::call_resolution::namespace_context_at(
                    &self.analysis.global_scope,
                    offset,
                    &self.analysis.namespace_overrides,
                ),
                word,
            )
        }))
    }

    fn receiver_binding(&self, token: Token) -> Option<ObjectBinding> {
        let offset = token.span.start();
        match token.kind {
            TokenType::Var => {
                let name = whole_variable(self.text(token)?, self.config)?;
                Some(ObjectBinding::Variable(
                    name.to_owned(),
                    source_frame_extent(self.analysis, offset),
                ))
            }
            TokenType::Esc => Some(self.command_binding(self.text(token)?, offset)),
            TokenType::Cmd => {
                let object = self.receiver(token)?;
                (object.side == MemberSide::ClassObject)
                    .then(|| ObjectBinding::Command(object.class.qualified_name.clone()))
            }
            _ => None,
        }
    }

    /// Whether a call of `name` through `token` reaches a per-object method
    /// rather than the class chain.
    pub(super) fn object_overrides(&self, token: Token, name: &str) -> bool {
        if self.analysis.object_methods.is_empty() {
            return false;
        }
        self.receiver_binding(token).is_some_and(|binding| {
            self.object_records().any(|(key, record)| {
                record.def.name == name && self.record_binding(key, record) == binding
            })
        })
    }

    fn object_method_declared_at(&self, cursor: u32) -> Option<(String, Vec<ObjectBinding>)> {
        let on_name = |record: &ObjectMethodDef| {
            let span = record.def.name_span;
            !span.is_empty() && span.start() <= cursor && cursor <= span.end()
        };
        let name = self
            .object_records()
            .find(|(_, record)| on_name(record))?
            .1
            .def
            .name
            .clone();
        let bindings = self
            .object_records()
            .filter(|(_, record)| on_name(record))
            .map(|(key, record)| self.record_binding(key, record))
            .collect();
        Some((name, bindings))
    }

    fn object_method_called_at(&self, cursor: u32) -> Option<(String, Vec<ObjectBinding>)> {
        let mut found = None;
        self.visit_object_calls(&mut |name, selector, bindings| {
            if selector.start() <= cursor && cursor <= selector.end() {
                found = Some((name.to_owned(), bindings.to_vec()));
            }
            found.is_some()
        });
        let (name, bindings) = found?;
        // One declaration in a loop installs the method on several objects.
        let declarations: Vec<Span> = self
            .object_records()
            .filter(|(key, record)| {
                record.def.name == name && bindings.contains(&self.record_binding(key, record))
            })
            .map(|(_, record)| record.def.name_span)
            .collect();
        let owners: Vec<_> = self
            .object_records()
            .filter(|(_, record)| declarations.contains(&record.def.name_span))
            .map(|(key, record)| self.record_binding(key, record))
            .collect();
        (!owners.is_empty()).then_some((name, owners))
    }

    fn object_method_sites(&self, name: &str, bindings: &[ObjectBinding]) -> ObjectMethodSites {
        let mut sites = ObjectMethodSites::default();
        for (key, record) in self.object_records() {
            if record.def.name == name && bindings.contains(&self.record_binding(key, record)) {
                sites.declarations.push(record.def.name_span);
            }
        }
        self.visit_object_calls(&mut |called, selector, receivers| {
            if called == name && receivers.iter().any(|binding| bindings.contains(binding)) {
                sites.calls.push(selector);
            }
            false
        });
        for spans in [&mut sites.declarations, &mut sites.calls] {
            spans.sort_unstable_by_key(|span| (span.start(), span.end()));
            spans.dedup();
        }
        sites
    }

    /// Every written `RECEIVER method` whose receiver names an object, with
    /// the bindings it stands for; `accept` returns `true` to stop.
    fn visit_object_calls(&self, accept: &mut dyn FnMut(&str, Span, &[ObjectBinding]) -> bool) {
        tcl_ide_model::executable_regions::visit_analysis_executable_commands(
            self.source,
            self.analysis,
            &mut |command, _, _| {
                self.object_call(command, 0)
                    .into_iter()
                    .chain(
                        self.callback_prefixes(command)
                            .iter()
                            .filter_map(|(prefix, receiver)| self.object_call(prefix, *receiver)),
                    )
                    .chain(self.definition_words(command))
                    .any(|(name, selector, bindings)| accept(&name, selector, &bindings))
            },
        );
    }

    fn object_call(
        &self,
        command: &SegmentedCommand,
        receiver: usize,
    ) -> Option<(String, Span, Vec<ObjectBinding>)> {
        let selector = sole_token(command, receiver + 1)?;
        if !matches!(selector.kind, TokenType::Esc | TokenType::Str) {
            return None;
        }
        let name = command.texts.get(receiver + 1)?;
        let token = sole_token(command, receiver)?;
        let internal = self.text(token).is_some_and(|word| {
            self.registry.method_dispatch_keyword(word) == Some(MethodDispatchKind::SelfDispatch)
        });
        let bindings = if internal {
            self.owners_at(token.span.start())
        } else {
            let binding = self.receiver_binding(token)?;
            let hidden = self.object_records().any(|(key, record)| {
                &record.def.name == name
                    && record.def.visibility != DeclaredMemberVisibility::Public.as_str()
                    && self.record_binding(key, record) == binding
            });
            if hidden { Vec::new() } else { vec![binding] }
        };
        (!bindings.is_empty()).then(|| (name.clone(), selector.span, bindings))
    }

    /// The words of `oo::objdefine OBJ …` that name a method of `OBJ` without
    /// declaring it.
    fn definition_words(
        &self,
        command: &SegmentedCommand,
    ) -> Vec<(String, Span, Vec<ObjectBinding>)> {
        let words = || {
            let grammar = self
                .registry
                .object_definition_grammar(command.texts.first()?)?;
            let binding = self.receiver_binding(sole_token(command, 1)?)?;
            let words = self.defined_member_words(grammar, command)?;
            Some((binding, words))
        };
        let Some((binding, words)) = words() else {
            return Vec::new();
        };
        words
            .into_iter()
            .map(|(name, span)| (name, span, vec![binding.clone()]))
            .collect()
    }

    /// The method words of a definition command, in its one-member form or in
    /// a body.
    pub(super) fn defined_member_words(
        &self,
        grammar: &DefinitionBodyGrammar,
        command: &SegmentedCommand,
    ) -> Option<Vec<(String, Span)>> {
        let mut words = Vec::new();
        if grammar.is_member(command.texts.get(2)?) {
            self.member_method_words(grammar, command, 2, &mut words);
        } else if let Some(body) = sole_token(command, 2)
            && let Some((start, text)) = self.braced_text(body, command.texts.get(2)?)
        {
            for member in segment_commands_with_offset_and_config(text, start, self.config.nested())
            {
                self.member_method_words(grammar, &member, 0, &mut words);
            }
        }
        Some(words)
    }

    fn member_method_words(
        &self,
        grammar: &DefinitionBodyGrammar,
        command: &SegmentedCommand,
        keyword: usize,
        out: &mut Vec<(String, Span)>,
    ) {
        let Some(member) = command
            .texts
            .get(keyword)
            .and_then(|word| grammar.member(word))
        else {
            return;
        };
        let args: Vec<&str> = command.texts[keyword + 1..]
            .iter()
            .map(String::as_str)
            .collect();
        let mut named = match grammar.member_ref_indices_in(member.keyword, &args, None) {
            Some((MemberRefKind::Method, indices)) => indices,
            _ => Vec::new(),
        };
        if let Some(retraction) = member.retraction {
            named.extend(retraction.argument_indices(args.len()).0);
        }
        named.extend(
            grammar
                .member_arg_indices_for_role_in(member.keyword, &args, None, ArgRole::CommandName)
                .into_iter()
                .filter(|&index| {
                    self.registry.method_dispatch_keyword(args[index])
                        == Some(MethodDispatchKind::SelfDispatch)
                })
                .map(|index| index + 1),
        );
        for index in named {
            let word = keyword + 1 + index;
            if let (Some(name), Some(token)) = (command.texts.get(word), sole_token(command, word))
                && token.kind == TokenType::Esc
            {
                out.push((name.clone(), token.span));
            }
        }
    }

    pub(super) fn braced_text<'t>(&'t self, token: Token, text: &'t str) -> Option<(u32, &'t str)> {
        let start = token.span.start() + u32::from(token.content_offset);
        let close = (token.span.end() as usize).checked_sub(1)?;
        (token.kind == TokenType::Str).then(|| {
            let body = braced_body_source_region(self.source, start as usize, close, text);
            (start, body)
        })
    }

    /// The objects whose own method body holds `offset`.
    fn owners_at(&self, offset: u32) -> Vec<ObjectBinding> {
        let holds = |record: &ObjectMethodDef| {
            let body = record.def.body_span;
            !body.is_empty() && body.start() <= offset && offset <= body.end()
        };
        self.object_records()
            .filter(|(_, record)| holds(record))
            .map(|(key, record)| self.record_binding(key, record))
            .collect()
    }
}
