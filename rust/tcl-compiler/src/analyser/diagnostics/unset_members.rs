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

//! **W210** for a variable of a class or an object that nothing ever sets: a
//! `classvariable nope` whose `$nope` a method reads, and `[C new] configure
//! -a` for a property without a value.
//!
//! Who ran before is not known, so a report needs a document in which no word
//! at all could name the variable to set it: nothing but its declarations and
//! reads spells it, and no command computes a variable name (tclsh 9.0.4:
//! `can't read "nope": no such variable`).

use tcl_core_types::DiagCode;
use tcl_lexer::{Span, TokenType};
use tcl_registry::{ArgRole, CommandRegistry, Traits};

use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use crate::naming::{bareword_resolution_candidates, is_dynamic_word};
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};

const MAX_DEPTH: u32 = 32;

impl Analyser {
    pub(in crate::analyser) fn emit_unset_member_reads(&mut self) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        if self.instantiated_classes.is_empty() {
            return;
        }
        let mut found = self.unset_class_variable_reads(registry);
        found.extend(self.unset_property_reads());
        if found.is_empty()
            || self.definitions_may_change_unseen()
            || self.computes_a_variable_name(registry)
        {
            return;
        }
        self.result.diagnostics.extend(found);
    }

    fn whole_file(&self) -> Span {
        Span::new(0, u32::try_from(self.source.len()).unwrap_or(u32::MAX))
    }

    fn commands_at(&self, span: Span) -> Vec<SegmentedCommand> {
        (self.source)
            .get(span.start() as usize..span.end() as usize)
            .map_or_else(Vec::new, |text| {
                segment_commands_with_offset_and_config(text, span.start(), self.lexer_config())
            })
    }

    /// Whether `command` links names to variables of the class.
    fn links_class_variables(registry: &CommandRegistry, command: &SegmentedCommand) -> bool {
        let traits = (command.texts.first())
            .and_then(|head| registry.get(head))
            .map_or(Traits::empty(), |spec| spec.traits);
        traits.contains(Traits::CREATES_SCOPE_ALIAS | Traits::TCLOO_REQUIRES_METHOD_FRAME)
    }

    fn unset_class_variable_reads(&self, registry: &CommandRegistry) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        for (class_q, class) in &self.result.all_classes {
            if !self.is_a_class_of_this_file(class_q) {
                continue;
            }
            for body in class.methods.values().chain(&class.constructors) {
                let mut linked = Vec::new();
                let body = self.script_of(body.body_span);
                self.linked_reads_in(body, registry, &mut linked, &mut found, 0);
            }
        }
        let links = |command: &SegmentedCommand| Self::links_class_variables(registry, command);
        found
            .into_iter()
            .filter(|(name, _)| !self.names_outside(self.whole_file(), name, &links, 0))
            .map(|(name, span)| {
                Diagnostic::new(
                    DiagCode::W210,
                    span,
                    format!("Class variable '{name}' is read, but nothing sets it"),
                    Severity::Warning,
                )
            })
            .collect()
    }

    /// The first read of each class variable that the script links; false when
    /// nothing after it runs.
    fn linked_reads_in(
        &self,
        script: Span,
        registry: &CommandRegistry,
        linked: &mut Vec<String>,
        found: &mut Vec<(String, Span)>,
        depth: u32,
    ) -> bool {
        for command in self.commands_at(script) {
            if command.is_partial || depth > MAX_DEPTH {
                return false;
            }
            if Self::links_class_variables(registry, &command) {
                linked.extend(command.texts.iter().skip(1).cloned());
                continue;
            }
            for token in &command.all_tokens {
                if token.kind == TokenType::Cmd {
                    let inner = Span::new(token.span.start() + 1, token.span.end());
                    if !self.linked_reads_in(inner, registry, linked, found, depth + 1) {
                        return false;
                    }
                } else if token.kind == TokenType::Var
                    && let Some((name, span)) = self.plain_read(token.span)
                    && let Some(at) = linked.iter().position(|linked| linked == name)
                {
                    found.push((name.to_owned(), span));
                    linked.swap_remove(at);
                }
            }
            let ends = (command.texts.first())
                .and_then(|head| registry.get(head))
                .is_some_and(|spec| spec.traits.contains(Traits::TERMINATES_BLOCK));
            if ends {
                return false;
            }
        }
        true
    }

    /// The name in `$name` or `${name}` at `span`, and all of that text.
    fn plain_read(&self, span: Span) -> Option<(&str, Span)> {
        let start = span.start() as usize;
        let written = self.source.get(start..)?.strip_prefix('$')?;
        let (name, end) = if let Some(braced) = written.strip_prefix('{') {
            let name = braced.split_once('}')?.0;
            (name, span.start() + 3 + u32::try_from(name.len()).ok()?)
        } else {
            (self.source.get(start + 1..span.end() as usize)?, span.end())
        };
        let is_plain = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
        is_plain.then(|| (name, Span::new(span.start(), end)))
    }

    /// Whether the file makes objects of the class and no other file is known
    /// to extend it.
    fn is_a_class_of_this_file(&self, class_q: &str) -> bool {
        let is_extended_elsewhere = self
            .workspace_subclass_methods
            .as_ref()
            .is_some_and(|methods| methods.contains_key(class_q));
        !is_extended_elsewhere && self.has_an_object_here(class_q, self.result.class_hierarchy())
    }

    /// `[CLASS new …] configure -name` at the level of the file or of a body.
    fn unset_property_reads(&self) -> Vec<Diagnostic> {
        if (self.result.all_classes.values()).all(|class| class.properties.is_empty())
            || !self.objdefined_vars.is_empty()
            || self.objdefine_unresolved_receiver
        {
            return Vec::new();
        }
        let procedures = self
            .result
            .all_procs
            .values()
            .map(|p| self.script_of(p.body_span));
        let scripts: Vec<Span> = std::iter::once(self.whole_file())
            .chain(procedures)
            .chain(self.method_bodies())
            .collect();
        let mut found = Vec::new();
        for script in scripts {
            self.property_reads_in(script, 0, &mut found);
        }
        found
    }

    fn property_reads_in(&self, script: Span, depth: u32, found: &mut Vec<Diagnostic>) {
        if depth > MAX_DEPTH {
            return;
        }
        for command in self.commands_at(script) {
            for token in command
                .all_tokens
                .iter()
                .filter(|t| t.kind == TokenType::Cmd)
            {
                let inner = Span::new(token.span.start() + 1, token.span.end());
                self.property_reads_in(inner, depth + 1, found);
            }
            let Some((class, name)) = self.property_read(&command) else {
                continue;
            };
            let declares_or_reads = |other: &SegmentedCommand| {
                self.property_read(other)
                    .is_some_and(|(_, read)| read == name)
                    || self.declares_only(other, &class, &name)
            };
            if !self.names_outside(self.whole_file(), &name, &declares_or_reads, 0) {
                found.push(Diagnostic::new(
                    DiagCode::W210,
                    command.argv[2].span,
                    format!("Property '{name}' is read, but nothing sets it"),
                    Severity::Warning,
                ));
            }
        }
    }

    /// The class and the property of `[CLASS new …] configure -name`.
    fn property_read(&self, command: &SegmentedCommand) -> Option<(String, String)> {
        let [_, method, option] = command.texts.as_slice() else {
            return None;
        };
        let receiver = command
            .argv
            .first()
            .filter(|token| token.kind == TokenType::Cmd)?;
        let name = option.strip_prefix('-')?;
        if command.is_partial || command.expand_word.is_some() || is_dynamic_word(name) {
            return None;
        }
        let inner = Span::new(receiver.span.start() + 1, receiver.span.end());
        let making = self.commands_at(inner);
        let [making] = making.as_slice() else {
            return None;
        };
        let [written, word, ..] = making.texts.as_slice() else {
            return None;
        };
        let class = bareword_resolution_candidates("::", written)
            .into_iter()
            .find(|class| self.result.all_classes.contains_key(class))?;
        let hierarchy = self.result.class_hierarchy();
        (self.class_manufacturer_method(&class, word).is_some()
            && self.is_a_class_of_this_file(&class)
            && self.reads_a_plain_property(&class, (method, name), hierarchy))
        .then(|| (class, name.to_owned()))
    }

    /// Whether `command` is the declaration of the property `name`, which
    /// spells it once.
    fn declares_only(&self, command: &SegmentedCommand, class: &str, name: &str) -> bool {
        let hierarchy = self.result.class_hierarchy();
        let declared = (hierarchy.mro_or_self(class).iter())
            .filter_map(|class| self.result.all_classes.get(class)?.properties.get(name))
            .any(|property| {
                (command.argv.iter()).any(|token| token.span.start() == property.name_span.start())
            });
        declared && command.texts.iter().filter(|text| *text == name).count() == 1
    }

    /// Whether a command names a variable with a word that it computes.
    fn computes_a_variable_name(&self, registry: &CommandRegistry) -> bool {
        self.result.command_invocations.iter().any(|call| {
            if registry.get(&call.name).is_none() {
                return false;
            }
            let Some(command) = self.command_written_at(call.range.start()) else {
                return true;
            };
            let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
            let is_computed = |at: usize| {
                let name = args[at].split('(').next().unwrap_or_default();
                command.argv[at + 1].kind != TokenType::Str && is_dynamic_word(name)
            };
            [ArgRole::VarWrite, ArgRole::VarRead, ArgRole::VarCell]
                .into_iter()
                .flat_map(|role| registry.arg_indices_for_role(&call.name, &args, role))
                .any(is_computed)
                || command.expand_word.is_some()
                    && !registry
                        .arg_indices_for_role(&call.name, &args, ArgRole::VarWrite)
                        .is_empty()
        })
    }
}
