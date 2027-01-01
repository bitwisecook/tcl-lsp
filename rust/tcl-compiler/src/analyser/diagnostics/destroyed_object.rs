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

//! **W128** for a method called through a variable whose object is destroyed:
//! `set o [C new]; $o destroy; $o m`.
//!
//! The three statements have to stand in one script, the file's own or the
//! body of a procedure or method, with nothing between them that can store in
//! the variable or make a command. Everything else ends the search, so a
//! report rests on straight-line code only (tclsh 8.6.18, 9.0.4: `invalid
//! command name "::oo::Obj12"`).

use std::collections::HashMap;

use tcl_core_types::DiagCode;
use tcl_lexer::{Span, TokenType};
use tcl_registry::{CommandRegistry, CommandSpec, Traits};

use super::oo_load::{Call, leaves_commands_alone};
use super::validity::qualify_candidates;
use crate::analyser::scope::inner_of;
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, MethodDef, Severity};
use crate::naming::{is_dynamic_word, key_tail};
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};

const MAX_DEPTH: u32 = 32;

#[derive(Clone, PartialEq, Eq)]
enum Holds {
    /// An object of this class.
    Object(String),
    Destroyed,
}

struct Walk<'a> {
    analyser: &'a Analyser,
    registry: &'a CommandRegistry,
    namespace: String,
    variables: HashMap<String, Holds>,
    found: Vec<(Span, String)>,
}

impl Analyser {
    pub(in crate::analyser) fn emit_destroyed_object_calls(&mut self) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        if self.instantiated_classes.is_empty()
            || !self.objdefined_vars.is_empty()
            || self.objdefine_unresolved_receiver
        {
            return;
        }
        let mut found = Vec::new();
        let file = Span::new(0, u32::try_from(self.source.len()).unwrap_or(u32::MAX));
        for (body, namespace) in std::iter::once((file, "::".to_owned())).chain(self.bodies()) {
            let mut walk = Walk {
                analyser: self,
                registry,
                namespace,
                variables: HashMap::new(),
                found: Vec::new(),
            };
            walk.script(body, 0);
            let is_shared = |name: &str| {
                if body == file {
                    self.bodies().any(|(other, _)| self.names(other, name))
                } else {
                    self.is_declared_by_a_class(name)
                        || self
                            .method_bodies()
                            .any(|other| other != body && self.names(other, name))
                }
            };
            found.extend(walk.found.into_iter().filter(|(_, name)| !is_shared(name)));
        }
        if found.is_empty()
            || self.definitions_may_change_unseen()
            || self
                .result
                .all_procs
                .keys()
                .any(|name| key_tail(name) == "unknown")
            || self.traces_or_runs_events(registry)
        {
            return;
        }
        let diagnostics = found.into_iter().map(|(span, name)| {
            let message = format!(
                "The object in '${name}' was destroyed earlier in this script, and its command \
                 with it; this call falls through to the 'unknown' handler."
            );
            Diagnostic::new(DiagCode::W128, span, message, Severity::Warning)
        });
        self.result.diagnostics.extend(diagnostics);
    }

    pub(super) fn method_bodies(&self) -> impl Iterator<Item = Span> {
        self.result.all_classes.values().flat_map(|class| {
            (class.methods.values())
                .chain(class.class_methods.values())
                .chain(&class.constructors)
                .chain(&class.destructor)
                .map(|method: &MethodDef| self.script_of(method.body_span))
        })
    }

    /// The script of a body word, whose span may begin with its brace.
    pub(super) fn script_of(&self, body: Span) -> Span {
        let braced = self.source.as_bytes().get(body.start() as usize) == Some(&b'{');
        Span::new(body.start() + u32::from(braced), body.end())
    }

    /// Every procedure and method body, with the namespace it runs in.
    fn bodies(&self) -> impl Iterator<Item = (Span, String)> {
        let procedures = self.result.all_procs.iter().map(|(name, procedure)| {
            let namespace = name.rsplit_once("::").map_or("", |(before, _)| before);
            let namespace = if namespace.is_empty() {
                "::"
            } else {
                namespace
            };
            (self.script_of(procedure.body_span), namespace.to_owned())
        });
        procedures.chain(self.method_bodies().map(|body| (body, "::".to_owned())))
    }

    fn is_declared_by_a_class(&self, name: &str) -> bool {
        (self.result.all_classes.values())
            .flat_map(|class| &class.variables)
            .any(|variable| variable == name || is_dynamic_word(variable))
    }

    fn traces_or_runs_events(&self, registry: &CommandRegistry) -> bool {
        self.result.command_invocations.iter().any(|call| {
            registry.get(&call.name).is_some_and(|spec| {
                spec.traits.contains(Traits::RUNS_EVENT_HANDLERS)
                    || spec.state_transitions.is_some_and(|changes| {
                        changes.may_touch(tcl_registry::StateTransitionDomain::VariableTraces)
                    })
            })
        })
    }

    /// Whether a word of the script at `span`, or of a script in one of its
    /// words, spells the variable `name` other than as `$name`.
    fn names(&self, span: Span, name: &str) -> bool {
        self.names_outside(span, name, &|_| false, 0)
    }

    /// [`Self::names`], without the own words of the commands that `skip`
    /// accepts.
    pub(super) fn names_outside(
        &self,
        span: Span,
        name: &str,
        skip: &dyn Fn(&SegmentedCommand) -> bool,
        depth: u32,
    ) -> bool {
        let Some(text) = (self.source).get(span.start() as usize..span.end() as usize) else {
            return true;
        };
        if depth > MAX_DEPTH {
            return true;
        }
        segment_commands_with_offset_and_config(text, span.start(), self.lexer_config())
            .iter()
            .any(|command| command.is_partial || self.command_names(command, name, skip, depth))
    }

    fn command_names(
        &self,
        command: &SegmentedCommand,
        name: &str,
        skip: &dyn Fn(&SegmentedCommand) -> bool,
        depth: u32,
    ) -> bool {
        let substitutions: Vec<Span> = (command.all_tokens.iter())
            .filter(|token| token.kind == TokenType::Cmd)
            .map(|token| Span::new(token.span.start() + 1, token.span.end()))
            .collect();
        let skipped = skip(command);
        let in_a_word = command
            .argv
            .iter()
            .zip(&command.texts)
            .any(|(token, text)| {
                if token.kind == TokenType::Str && text.contains(char::is_whitespace) {
                    return inner_of(&self.source, *token).is_none_or(|(inner, start)| {
                        let end = start + u32::try_from(inner.len()).unwrap_or(0);
                        self.names_outside(Span::new(start, end), name, skip, depth + 1)
                    });
                }
                let mut text = text.clone();
                for inner in &substitutions {
                    let inner = &self.source[inner.start() as usize..inner.end() as usize];
                    text = text.replacen(inner.trim_end_matches(']'), "", 1);
                }
                !skipped && spells_variable(&text, name)
            });
        in_a_word
            || (substitutions.into_iter())
                .any(|inner| self.names_outside(inner, name, skip, depth + 1))
    }
}

/// Whether `text` holds the word `name`, `::name` or `ns::name` without a `$`.
fn spells_variable(text: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_' || c == ':';
    let mut before = None;
    let mut rest = text;
    while let Some(at) = rest.find(is_part) {
        if let Some(last) = rest[..at].chars().next_back() {
            before = Some(last);
        }
        let end = rest[at..]
            .find(|c| !is_part(c))
            .map_or(rest.len(), |len| at + len);
        let is_read = before == Some('$') || before == Some('{') && text.contains("${");
        if key_tail(&rest[at..end]) == name && !is_read {
            return true;
        }
        before = None;
        rest = &rest[end..];
    }
    false
}

impl Walk<'_> {
    /// Follow the script at `span`; false when what comes after it is unknown.
    fn script(&mut self, span: Span, depth: u32) -> bool {
        let source = &self.analyser.source;
        let Some(text) = source.get(span.start() as usize..span.end() as usize) else {
            return false;
        };
        let config = self.analyser.lexer_config();
        for command in segment_commands_with_offset_and_config(text, span.start(), config) {
            if command.is_partial || depth > MAX_DEPTH || !self.command(&command, depth) {
                self.variables.clear();
                return false;
            }
        }
        true
    }

    /// Follow one command; false when the script may end with it.
    fn command(&mut self, command: &SegmentedCommand, depth: u32) -> bool {
        let Some((head, words)) = command.texts.split_first() else {
            return true;
        };
        if let Some((name, class)) = self.stored_object(command) {
            self.forget_destroyed_or_named(command);
            self.variables.insert(name, Holds::Object(class));
            return true;
        }
        for token in &command.all_tokens {
            if token.kind == TokenType::Cmd {
                let inner = Span::new(token.span.start() + 1, token.span.end());
                if !self.script(inner, depth + 1) {
                    return false;
                }
            }
        }
        let expands = (command.expand_word.as_ref()).is_some_and(|flags| flags.contains(&true));
        if let Some(name) = read_variable(head) {
            self.method_call(command, name, words, expands);
            return true;
        }
        let args: Vec<&str> = words.iter().map(String::as_str).collect();
        let call = Call {
            head,
            words,
            tokens: &command.argv[1..],
            namespace: &self.namespace,
        };
        let spec = self.registry.get(head);
        if spec.is_some_and(|spec| spec.traits.contains(Traits::TERMINATES_BLOCK)) {
            return false;
        }
        let is_user_defined = || {
            (self.analyser.result.all_procs.keys())
                .chain(self.analyser.result.all_classes.keys())
                .any(|name| key_tail(name) == key_tail(head))
        };
        if expands
            || spec.is_none()
            || is_user_defined()
            || !leaves_commands_alone(self.registry, &call, &args)
        {
            self.variables.clear();
            return true;
        }
        self.forget_named(command);
        true
    }

    /// `set NAME [CLASS new …]` or `[CLASS create …]`.
    fn stored_object(&self, command: &SegmentedCommand) -> Option<(String, String)> {
        let [head, name, _] = command.texts.as_slice() else {
            return None;
        };
        let value = command.argv.get(2)?;
        let spec = self.registry.get(head)?;
        let stores = spec.assigns_variable_at == Some(0) && spec.binds_handle.is_some();
        if !stores || value.kind != TokenType::Cmd || !is_plain_name(name) {
            return None;
        }
        let source = &self.analyser.source;
        let whole = source.get(value.span.start() as usize..value.span.end() as usize)?;
        let inner = whole.strip_prefix('[')?;
        let config = self.analyser.lexer_config();
        let mut made =
            segment_commands_with_offset_and_config(inner, value.span.start() + 1, config)
                .into_iter();
        let (making, None) = (made.next()?, made.next()) else {
            return None;
        };
        let class = making
            .texts
            .first()
            .filter(|class| !is_dynamic_word(class))?;
        let word = making.texts.get(1)?;
        let has_substitution = making
            .all_tokens
            .iter()
            .any(|token| token.kind == TokenType::Cmd);
        if making.is_partial || making.expand_word.is_some() || has_substitution {
            return None;
        }
        let analyser = self.analyser;
        let class = qualify_candidates(&self.namespace, class)
            .into_iter()
            .find(|name| analyser.result.all_classes.contains_key(name))?;
        let hierarchy = analyser.result.class_hierarchy();
        (analyser.class_manufacturer_method(&class, word).is_some()
            && !analyser.is_created_twice(&class, hierarchy)
            && !analyser.instances_are_classes(&class, Some(hierarchy)))
        .then(|| (name.clone(), class))
    }

    fn method_call(
        &mut self,
        command: &SegmentedCommand,
        name: &str,
        words: &[String],
        expands: bool,
    ) {
        match self.variables.get(name).cloned() {
            Some(Holds::Destroyed) => {
                self.found.push((command.argv[0].span, name.to_owned()));
                self.variables.clear();
            }
            Some(Holds::Object(class)) => {
                self.forget_destroyed_or_named(command);
                let [word] = words else {
                    return;
                };
                if expands || is_dynamic_word(word) {
                    self.variables.clear();
                } else if self.analyser.ends_every_object_of(&class, word) {
                    self.variables.insert(name.to_owned(), Holds::Destroyed);
                }
            }
            None => self.variables.clear(),
        }
    }

    /// Code of the document runs: it may use the name of a destroyed object
    /// again.
    fn forget_destroyed_or_named(&mut self, command: &SegmentedCommand) {
        self.variables.retain(|_, holds| *holds != Holds::Destroyed);
        self.forget_named(command);
    }

    fn forget_named(&mut self, command: &SegmentedCommand) {
        let analyser = self.analyser;
        self.variables
            .retain(|name, _| !analyser.command_names(command, name, &|_| false, 0));
    }
}

impl Analyser {
    /// Whether `$object word` deletes any object of `class`.
    fn ends_every_object_of(&self, class: &str, word: &str) -> bool {
        self.deletes_every_object_of(class, word)
            && !self.unread_definition_may_add([class], word, self.result.class_hierarchy())
            && !self.a_destructor_may_define_commands(class)
    }

    /// Whether a destructor of `class` runs something that can give the name of
    /// the object to another command.
    fn a_destructor_may_define_commands(&self, class: &str) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return true;
        };
        let hierarchy = self.result.class_hierarchy();
        let bodies: Vec<Span> = (hierarchy.mro_or_self(class).iter())
            .filter_map(|name| self.result.all_classes.get(name)?.destructor.as_ref())
            .map(|destructor| destructor.body_span)
            .collect();
        (self.result.command_invocations.iter())
            .filter(|call| !call.is_mathfunc_call)
            .filter(|call| {
                let at = call.range.start();
                bodies
                    .iter()
                    .any(|body| body.start() <= at && at < body.end())
            })
            .any(|call| {
                let runs_own_code = |spec: &CommandSpec| {
                    spec.traits
                        .intersects(Traits::DEFINES_PROCEDURE.union(Traits::TCLOO_SELF_DISPATCH))
                        || spec.definition_body.is_some()
                };
                registry.get(&call.name).is_none_or(runs_own_code)
                    || (self.result.all_procs.keys())
                        .any(|name| key_tail(name) == key_tail(&call.name))
            })
    }
}

/// The name in a head word that is `$name` or `${name}` alone.
fn read_variable(head: &str) -> Option<&str> {
    let name = head.strip_prefix('$')?;
    let name = (name.strip_prefix('{'))
        .and_then(|name| name.strip_suffix('}'))
        .unwrap_or(name);
    is_plain_name(name).then_some(name)
}

fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}
