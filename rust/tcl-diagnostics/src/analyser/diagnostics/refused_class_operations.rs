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

//! W159: `TclOO` operations that Tcl refuses every time they run (#3619).
//!
//! The proving walk stops at the first command that fails and so says nothing
//! about it. This pass reads the script as written. It follows the classes,
//! objects and procedures that top-level commands make, and forgets them all
//! at the first command whose effect on them it cannot tell. Checks on a class
//! definition alone also run inside procedures and branches.

mod definitions;
mod names;
mod next_calls;
mod unset_state;

use tcl_binding::declarations::ProcDef;
use tcl_core_types::DiagCode;
use tcl_dialect::TclVersion;
use tcl_lexer::{Span, TokenType};
use tcl_registry::definer::tcloo_instance_creators;
use tcl_registry::facts::FactView;
use tcl_registry::native_tcloo_info::{InfoOoEnsembleKind, info_oo_ensemble, info_oo_subcommands};
use tcl_registry::{
    ArgRole, ObjectDispatchKind, ObjectDispatchLayer, ObjectDispatchTarget,
    ObjectDispatchTransition, StateTransition,
};
use tcl_source::segment::SegmentedCommand;

use crate::analyser::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use definitions::Owner;
use names::{Entity, Names};

/// One word of a command as this pass reads it.
#[derive(Clone, Copy)]
struct Word<'a> {
    /// The text, when the word is written in full.
    literal: Option<&'a str>,
    span: Span,
    expanded: bool,
    /// The script inside a braced word and where it starts.
    script: Option<(u32, &'a str)>,
}

struct Reading<'a> {
    analyser: &'a Analyser,
    registry: FactView<'a>,
    version: TclVersion,
    /// A method of this document may destroy its own object.
    fragile: bool,
    /// Making an object may remove or rename commands.
    constructors_reach_commands: bool,
    found: Vec<Diagnostic>,
    /// The classes the script surely makes an object of.
    instantiated: Vec<String>,
}

impl Analyser {
    pub(in crate::analyser) fn publish_refused_class_operations(&mut self) {
        if self.disabled_diagnostics.contains("W159")
            || self.profile.is_irules()
            || !self.source.contains("oo::")
        {
            return;
        }
        let Some(registry) = self.registry.clone() else {
            return;
        };
        let mut reading = Reading {
            analyser: self,
            registry: registry.facts(),
            version: self
                .profile
                .effective_tcl_version(None)
                .unwrap_or(TclVersion::V9_0),
            fragile: self.result.all_classes.values().any(|class| {
                self.source
                    .get(class.body_span.as_range())
                    .is_some_and(|body| {
                        body.split(|c: char| !c.is_alphanumeric())
                            .any(|word| registry.is_destructive_object_method(word))
                    })
            }),
            constructors_reach_commands: false,
            found: Vec::new(),
            instantiated: Vec::new(),
        };
        reading.constructors_reach_commands = reading.a_constructor_reaches_commands();
        let mut names = Names::default();
        reading.script((0, &self.source), "::", &mut names, 0);
        reading.next_calls();
        let found = reading.found;
        self.result.diagnostics.extend(found);
    }
}

impl<'a> Reading<'a> {
    /// A reader that lends out words while this one collects.
    fn fresh(&self) -> Self {
        Self {
            found: Vec::new(),
            instantiated: Vec::new(),
            ..*self
        }
    }

    fn refuse(&mut self, span: Span, reason: &str) {
        self.found.push(Diagnostic::new(
            DiagCode::W159,
            span,
            format!("Tcl always refuses this: {reason}"),
            Severity::Warning,
        ));
    }

    fn commands(&self, (start, script): (u32, &str), depth: u32) -> Vec<SegmentedCommand> {
        let config = self.analyser.file_lexer_config();
        let config = if depth == 0 {
            config
        } else {
            tcl_lexer::SourceSegmentationPurpose::NestedScript.config(config)
        };
        tcl_source::segment::segment_commands_with_offset_and_config(script, start, config)
    }

    fn words<'c>(&'c self, command: &'c SegmentedCommand) -> Vec<Word<'c>> {
        command
            .argv
            .iter()
            .zip(&command.texts)
            .zip(&command.single_token_word)
            .enumerate()
            .map(|(index, ((token, text), single))| {
                let expanded = command
                    .expand_word
                    .as_ref()
                    .is_some_and(|words| words.get(index) == Some(&true));
                let braced = token.kind == TokenType::Str && !token.in_quote;
                let plain = matches!(token.kind, TokenType::Str | TokenType::Esc)
                    && *single
                    && !expanded
                    && (braced || !text.contains('\\'));
                Word {
                    literal: plain.then_some(text.as_str()),
                    span: token.span,
                    expanded,
                    script: if braced {
                        self.analyser.token_interior(token)
                    } else {
                        None
                    },
                }
            })
            .collect()
    }

    /// Read the commands of a script that runs once, from its first command.
    fn script(&mut self, script: (u32, &str), namespace: &str, names: &mut Names, depth: u32) {
        if tcl_source::limits::MAX_SOURCE_NEST_DEPTH.exceeded(depth) {
            return;
        }
        for command in self.commands(script, depth) {
            if command.is_partial {
                names.forget_all();
                return;
            }
            self.command(&command, namespace, names, depth);
        }
    }

    fn command(
        &mut self,
        command: &SegmentedCommand,
        namespace: &str,
        names: &mut Names,
        depth: u32,
    ) {
        for token in &command.all_tokens {
            if token.kind == TokenType::Cmd
                && let Some(inner) = self.analyser.token_interior(token)
            {
                self.script(inner, namespace, names, depth + 1);
            }
        }
        let analyser = self.analyser;
        let reader = self.fresh();
        let words = reader.words(command);
        let Some(head) = words.first().and_then(|word| word.literal) else {
            self.variable_call(&words, command, names);
            return;
        };
        let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
        names.release(|variable| texts.iter().any(|text| text.contains(variable)));
        if self.object_call(head, &words, namespace, names) {
            return;
        }
        if analyser.recovered_tail_head_is_rebound(head) {
            names.forget_all();
            return;
        }
        if self.information(head, &words, namespace, names) {
            return;
        }
        let Some(resolved) = self.registry.resolve_invocation(head, &texts, None) else {
            names.forget_all();
            self.bodies(command, namespace, depth);
            return;
        };
        let transitions = resolved.state_transitions();
        let mut handled = false;
        for fact in transitions.facts() {
            let StateTransition::ObjectDispatch(transition) = &fact.transition else {
                continue;
            };
            handled = true;
            self.dispatch_transition(head, transition, &words, namespace, names);
        }
        if handled {
            return;
        }
        if let Some(procedure) = self.declares_procedure(command) {
            names.enter(&procedure.qualified_name.clone(), Entity::Procedure);
            self.bodies(command, namespace, depth);
            return;
        }
        if let Some((name, body)) = resolved.authored_source_namespace_body_arguments()
            && let Some(name) = words.get(name + 1).and_then(|word| word.literal)
            && let Some(script) = words.get(body + 1).and_then(|word| word.script)
        {
            let target = tcl_syntax::naming::qualify_namespace(namespace, name);
            self.script(script, &target, names, depth + 1);
            return;
        }
        let bodies = self
            .registry
            .arg_indices_for_role(head, &texts, ArgRole::Body);
        if !bodies.is_empty() {
            names.forget_all();
            self.bodies(command, namespace, depth);
        } else if !transitions.facts().is_empty() {
            names.forget_all();
        }
        self.assignment(head, &texts, command, namespace, names);
    }

    /// `set o [Class new]`: `o` holds an object from here.
    fn assignment(
        &self,
        head: &str,
        texts: &[&str],
        command: &SegmentedCommand,
        namespace: &str,
        names: &mut Names,
    ) {
        let writes = self
            .registry
            .arg_indices_for_role(head, texts, ArgRole::VarWrite);
        let ([write], false) = (writes.as_slice(), self.fragile) else {
            return;
        };
        let Some(token) = command
            .argv
            .get(write + 2)
            .filter(|token| token.kind == TokenType::Cmd && command.argv.len() == write + 3)
        else {
            return;
        };
        let Some(script) = self.analyser.token_interior(token) else {
            return;
        };
        let inner = self.commands(script, 1);
        if let [call] = inner.as_slice()
            && let Some(method) = call.texts.get(1)
            && names.find(namespace, call.name()) == Some(Entity::Class)
            && self.registry.is_manufacturer_method(method)
            && !self.overridden(method)
        {
            names.hold(texts[*write]);
        }
    }

    /// Whether a class of this document has its own class method `method`.
    fn overridden(&self, method: &str) -> bool {
        self.analyser
            .result
            .all_classes
            .values()
            .any(|class| class.class_methods.contains_key(method))
    }

    /// A call of a class, an object or a procedure the script made.
    fn object_call(
        &mut self,
        head: &str,
        words: &[Word<'_>],
        namespace: &str,
        names: &mut Names,
    ) -> bool {
        let Some(entity) = names.find(namespace, head) else {
            return false;
        };
        let method = words.get(1).and_then(|word| word.literal);
        if entity == Entity::Class
            && let Some(method) = method
        {
            self.class_method_arity(&names.key(namespace, head), head, method, words);
        }
        let Some(method) = method.filter(|method| {
            entity != Entity::Procedure && !self.overridden(method) && !self.fragile
        }) else {
            names.forget_all();
            return true;
        };
        if self.registry.is_destructive_object_method(method) {
            names.destroy();
            return true;
        }
        if entity != Entity::Class {
            self.unset_property(method, words);
            return true;
        }
        if !self.registry.is_manufacturer_method(method) {
            names.forget_all();
            return true;
        }
        let class = names.key(namespace, head);
        if let Some(creators) = names.metaclass(&class).and_then(tcloo_instance_creators)
            && !creators.contains(&method)
        {
            let known: Vec<&str> = std::iter::once("destroy")
                .chain(creators.iter().copied())
                .collect();
            self.refuse(
                words[1].span,
                &format!(
                    "unknown method \"{method}\": must be {}",
                    known.join(" or ")
                ),
            );
            return true;
        }
        self.instantiated.push(class.clone());
        if let Some(word) = self
            .registry
            .uniform_manufacturer_names_instance_at(method)
            .and_then(|index| words.get(index + 1))
        {
            let Some(name) = word.literal.filter(|name| !name.is_empty()) else {
                names.forget_all();
                return true;
            };
            self.create(*word, name, namespace, names);
            names.enter(
                &tcl_syntax::naming::qualify(namespace, name),
                Entity::Object,
            );
        }
        if self.constructors_reach_commands || !names.makes_plain_objects(&class) {
            names.forget_all();
        }
        true
    }

    /// Whether some constructor of this document runs more than commands that
    /// surely leave every other command in place.
    fn a_constructor_reaches_commands(&self) -> bool {
        self.analyser
            .result
            .all_classes
            .values()
            .flat_map(|class| &class.constructors)
            .any(|constructor| {
                let span = constructor.body_span;
                self.analyser
                    .source
                    .get(span.as_range())
                    .is_none_or(|text| {
                        let script = text
                            .strip_prefix('{')
                            .map_or((span.start(), text), |inner| (span.start() + 1, inner));
                        self.reaches_commands(script, 1)
                    })
            })
    }

    fn reaches_commands(&self, script: (u32, &str), depth: u32) -> bool {
        tcl_source::limits::MAX_SOURCE_NEST_DEPTH.exceeded(depth)
            || self.commands(script, depth).iter().any(|command| {
                let head = command.name();
                let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
                let quiet = !command.is_partial
                    && command.all_tokens.iter().all(|token| {
                        token.kind != TokenType::Cmd
                            || (self.analyser.token_interior(token))
                                .is_some_and(|inner| !self.reaches_commands(inner, depth + 1))
                    })
                    && !self.analyser.recovered_tail_head_is_rebound(head)
                    && self.registry.method_dispatch_keyword(head).is_none()
                    && self
                        .registry
                        .resolve_invocation(head, &texts, None)
                        .is_some_and(|call| call.state_transitions().facts().is_empty())
                    && self
                        .registry
                        .arg_indices_for_role(head, &texts, ArgRole::Body)
                        .iter()
                        .all(|index| {
                            (command.argv.get(index + 1))
                                .filter(|token| token.kind == TokenType::Str)
                                .and_then(|token| self.analyser.token_interior(token))
                                .is_some_and(|body| !self.reaches_commands(body, depth + 1))
                        });
                !quiet
            })
    }

    /// `CLASS method …`: a class method takes the words its definition names.
    fn class_method_arity(&mut self, class: &str, head: &str, method: &str, words: &[Word<'_>]) {
        let definition = self
            .analyser
            .result
            .all_classes
            .get(class)
            .and_then(|class| class.class_methods.get(method))
            .filter(|definition| definition.body_span != definition.name_span);
        if let Some(definition) = definition
            && words.iter().all(|word| !word.expanded)
        {
            self.found.extend(super::validity::arity_verdict(
                &format!("{head} {method}"),
                definition.arity(),
                words.len() - 2,
                false,
                words[0].span,
                None,
                None,
            ));
        }
    }

    /// A call through `$variable`.
    fn variable_call(&mut self, words: &[Word<'_>], command: &SegmentedCommand, names: &mut Names) {
        let variable = command.texts.first().and_then(|text| {
            tcl_syntax::naming::whole_scalar_variable_reference_name(
                text,
                self.analyser.file_lexer_config(),
            )
        });
        let method = words.get(1).and_then(|word| word.literal);
        match variable.and_then(|variable| Some((variable, names.held(variable)?))) {
            Some((variable, true)) => {
                self.refuse(
                    words[0].span,
                    &format!("the object in ${variable} was destroyed before this call"),
                );
                names.forget_all();
            }
            Some((variable, false))
                if method
                    .is_some_and(|method| self.registry.is_destructive_object_method(method)) =>
            {
                names.destroy_held(variable);
            }
            Some(_) => {}
            None => names.forget_all(),
        }
    }

    /// `info class` and `info object`: an operation that does not exist, or a
    /// name that is not a class. True when the command is one of them.
    fn information(
        &mut self,
        head: &str,
        words: &[Word<'_>],
        namespace: &str,
        names: &Names,
    ) -> bool {
        let Some(kind) = words
            .get(1)
            .and_then(|word| word.literal)
            .and_then(|word| info_oo_ensemble(self.registry.get(head)?, word))
        else {
            return false;
        };
        let Some(operation) = words.get(2) else {
            return true;
        };
        if let Some(word) = operation.literal
            && let Err(fault) = info_oo_subcommands(kind, self.version).resolve(word.as_bytes())
        {
            self.refuse(operation.span, &String::from_utf8_lossy(&fault));
        } else if kind == InfoOoEnsembleKind::Class
            && let Some(word) = words.get(3)
            && let Some(name) = word.literal
        {
            match names.find(namespace, name) {
                Some(Entity::Object) => {
                    self.refuse(word.span, &format!("\"{name}\" is not a class"));
                }
                Some(Entity::Procedure) => {
                    self.refuse(word.span, &format!("{name} does not refer to an object"));
                }
                _ => {}
            }
        }
        true
    }

    fn declares_procedure(&self, command: &SegmentedCommand) -> Option<&'a ProcDef> {
        let name = command.argv.get(1)?.span;
        self.analyser.result.all_procs.values().find(|procedure| {
            name.start() <= procedure.name_span.start() && procedure.name_span.end() <= name.end()
        })
    }

    /// Read the scripts of a command that may run them later, or not at all.
    fn bodies(&mut self, command: &SegmentedCommand, namespace: &str, depth: u32) {
        let head = command.name();
        let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
        for index in self
            .registry
            .arg_indices_for_role(head, &texts, ArgRole::Body)
        {
            let script = command
                .argv
                .get(index + 1)
                .filter(|token| token.kind == TokenType::Str && !token.in_quote)
                .and_then(|token| self.analyser.token_interior(token));
            if let Some(script) = script {
                self.script(script, namespace, &mut Names::default(), depth + 1);
            }
        }
    }

    fn dispatch_transition(
        &mut self,
        head: &str,
        transition: &ObjectDispatchTransition,
        words: &[Word<'_>],
        namespace: &str,
        names: &mut Names,
    ) {
        let word_of = |index: Option<usize>| index.and_then(|index| words.get(index + 1)).copied();
        match transition {
            ObjectDispatchTransition::Create { target, kind, .. } => {
                let ObjectDispatchTarget::Named(subject) = target else {
                    return;
                };
                let at = subject.argument_index();
                let Some((word, name)) = word_of(at).and_then(|word| Some((word, word.literal?)))
                else {
                    names.forget_all();
                    return;
                };
                self.create(word, name, namespace, names);
                let key = tcl_syntax::naming::qualify(namespace, name);
                match kind {
                    ObjectDispatchKind::Object => names.enter(&key, Entity::Object),
                    ObjectDispatchKind::Class => {
                        names.enter_class(&key, head);
                        let grammar = self
                            .registry
                            .get(head)
                            .and_then(|spec| spec.definition_body);
                        if let Some(grammar) = grammar
                            && let Some(body) = at.and_then(|at| words.get(at + 2))
                        {
                            let owner = Owner {
                                key: &key,
                                own: false,
                            };
                            self.definition(grammar, owner, &[*body], namespace, names);
                        }
                    }
                }
            }
            ObjectDispatchTransition::Copy { source, target, .. } => {
                if let Some(word) = word_of(source.argument_index())
                    && let Some(name) = word.literal
                    && names.find(namespace, name) == Some(Entity::Procedure)
                {
                    self.refuse(word.span, &format!("{name} does not refer to an object"));
                }
                names.copied(target);
            }
            ObjectDispatchTransition::Configure { target, layer } => {
                let at = target.argument_index();
                let Some((word, name)) = word_of(at).and_then(|word| Some((word, word.literal?)))
                else {
                    names.forget_all();
                    return;
                };
                let own = *layer == ObjectDispatchLayer::Object;
                match names.find(namespace, name) {
                    Some(Entity::Procedure) => {
                        self.refuse(word.span, &format!("{name} does not refer to an object"));
                    }
                    Some(Entity::Object) if !own => {
                        self.refuse(word.span, &format!("{name} does not refer to a class"));
                    }
                    _ => {
                        let key = names.key(namespace, name);
                        let grammar = self
                            .registry
                            .get(head)
                            .and_then(|spec| spec.definition_body);
                        if let Some(grammar) = grammar
                            && let Some(rest) = at.and_then(|at| words.get(at + 2..))
                        {
                            self.definition(
                                grammar,
                                Owner { key: &key, own },
                                rest,
                                namespace,
                                names,
                            );
                        }
                    }
                }
            }
            ObjectDispatchTransition::Destroy { .. } => names.forget_all(),
        }
    }

    fn create(&mut self, word: Word<'_>, name: &str, namespace: &str, names: &Names) {
        // `create` makes the name in the current namespace, whatever the global
        // one holds. `:p` in `a` and `p` in `a:` are different commands.
        let ambiguous = name.starts_with(':') && !tcl_syntax::naming::is_absolute(name);
        if !ambiguous && names.holds(&tcl_syntax::naming::qualify(namespace, name)) {
            self.refuse(
                word.span,
                &format!("can't create object \"{name}\": command already exists with that name"),
            );
        }
    }
}
