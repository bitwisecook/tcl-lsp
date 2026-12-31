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

//! What a script's own load order proves about its objects and classes.
//!
//! **W160**: `CLASS create NAME` where `NAME` is a command already.
//! **W315**: a definition that names a procedure or a plain object as a class,
//! or a class as its own ancestor.
//! **W161**: `info class`, `info object` or `oo::copy` on a procedure, or
//! `info class` on a plain object.
//!
//! The walk follows the commands that run one after the other when the file is
//! loaded, `namespace eval` bodies included, and keeps the commands they
//! create. Anything it does not follow (a loop, a `rename`, a command it does
//! not know) empties the table, so a report rests on straight-line code only.
//! The errors are Tcl's own (tclsh 8.6.18, 9.0.4).

use std::collections::{HashMap, HashSet};

use tcl_core_types::DiagCode;
use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::definer::{
    DefinerFamily, DefinitionBodyGrammar, InitTiming, MemberEffect, RelationSlot, SlotOp,
    TclOoDefinitionSide,
};
use tcl_registry::{
    ArgRole, CommandBindingDefinitionKind, CommandBindingTransition, CommandRegistry,
    CommandResolutionImpact, InvocationWord, ObjectDispatchTransition, StateTransition,
    StateTransitionDomain, StateTransitions, Traits, TransitionSubject,
};

use crate::analyser::scope::inner_of;
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use crate::naming::is_dynamic_word;
use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};

use super::validity::qualify_candidates;

const MAX_DEPTH: u32 = 32;

/// Where the commands of a definition body run.
const DEFINITION_NAMESPACE: &str = "::oo::define";

/// What a name was bound to by the load so far.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Thing {
    Procedure,
    Object,
    Class { superclasses: Vec<String> },
}

#[derive(Debug, Clone)]
struct Known {
    thing: Thing,
    /// User code ran since, which may have removed the command.
    after_user_code: bool,
}

struct Load<'a> {
    analyser: &'a Analyser,
    registry: &'a CommandRegistry,
    known: HashMap<String, Known>,
    /// Whether some code of the document can remove a command unseen.
    may_remove: bool,
    found: Vec<Diagnostic>,
}

/// Whether the commands after this one still run.
#[derive(PartialEq, Eq)]
enum Flow {
    Continues,
    Stops,
}

impl Analyser {
    /// Report the object and class commands that must fail at load.
    pub(in crate::analyser) fn emit_tcloo_load_errors(&mut self) {
        let Some(registry) = self.registry.as_deref() else {
            return;
        };
        let concerns_objects = || {
            self.result.command_invocations.iter().any(|call| {
                registry
                    .get(&call.name)
                    .and_then(|spec| spec.state_transitions)
                    .is_some_and(|changes| changes.may_touch(StateTransitionDomain::ObjectDispatch))
                    || call
                        .subcommand_word
                        .and_then(|word| {
                            self.source.get(word.start() as usize..word.end() as usize)
                        })
                        .is_some_and(|word| registry.introspects_objects(&call.name, word))
            })
        };
        if self.result.all_classes.is_empty() && !concerns_objects() {
            return;
        }
        let mut load = Load {
            analyser: self,
            registry,
            known: HashMap::new(),
            may_remove: self.may_remove_commands_unseen(registry)
                || self.definitions_may_change_unseen(),
            found: Vec::new(),
        };
        let whole = Span::new(0, u32::try_from(self.source.len()).unwrap_or(u32::MAX));
        load.script(whole, "::", 0);
        let found = load.found;
        self.result.diagnostics.extend(found);
    }

    /// Whether any code here, whenever it runs, can delete or rename a
    /// command, or run code that this document does not show.
    fn may_remove_commands_unseen(&self, registry: &CommandRegistry) -> bool {
        let result = &self.result;
        // `my destroy`, and `$o destroy` in a computed place.
        let names_destruction = self
            .source
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| {
                registry
                    .object_command_method(word)
                    .is_some_and(|method| method.destructive)
            });
        names_destruction
            || !result.retired_commands.is_empty()
            || result.command_invocations.iter().any(|call| {
                let word = call
                    .subcommand_word
                    .and_then(|span| self.source.get(span.start() as usize..span.end() as usize));
                if is_dynamic_word(&call.name) {
                    return word.is_none_or(is_dynamic_word);
                }
                registry.get(&call.name).is_some_and(|spec| {
                    spec.traits
                        .intersects(Traits::DYNAMIC_EVAL_BODY.union(Traits::LOADS_EXTERNAL_UNIT))
                })
            })
    }
}

impl Load<'_> {
    fn script(&mut self, span: Span, namespace: &str, depth: u32) -> Flow {
        let analyser = self.analyser;
        let Some(text) = analyser
            .source
            .get(span.start() as usize..span.end() as usize)
        else {
            return Flow::Continues;
        };
        let config = analyser.lexer_config();
        for command in segment_commands_with_offset_and_config(text, span.start(), config) {
            if self.command(&command, namespace, depth) == Flow::Stops {
                return Flow::Stops;
            }
        }
        Flow::Continues
    }

    fn command(&mut self, command: &SegmentedCommand, namespace: &str, depth: u32) -> Flow {
        if command.is_partial || depth > MAX_DEPTH {
            self.known.clear();
            return Flow::Stops;
        }
        self.substitutions(command, namespace, depth);
        let Some((head, words)) = command.texts.split_first() else {
            return Flow::Continues;
        };
        let expanded = command
            .expand_word
            .as_ref()
            .is_some_and(|flags| flags.iter().any(|flag| *flag));
        if expanded || is_dynamic_word(head) {
            self.known.clear();
            return Flow::Continues;
        }
        let call = Call {
            head,
            words,
            tokens: &command.argv[1..],
            namespace,
        };
        self.call(&call, depth)
    }

    /// The commands that stand in brackets in the words of `command`.
    fn substitutions(&mut self, command: &SegmentedCommand, namespace: &str, depth: u32) {
        for token in &command.all_tokens {
            if token.kind == TokenType::Cmd {
                let inner = Span::new(token.span.start() + 1, token.span.end());
                self.script(inner, namespace, depth + 1);
            }
        }
    }

    fn call(&mut self, call: &Call<'_>, depth: u32) -> Flow {
        let (head, namespace) = (call.head, call.namespace);
        if let Some((name, known)) = self.lookup(namespace, head) {
            let (name, thing) = (name.to_owned(), known.thing.clone());
            return self.known_command(call, &name, &thing);
        }
        let candidates = qualify_candidates(namespace, head);
        if candidates
            .iter()
            .any(|name| self.analyser.result.all_classes.contains_key(name))
        {
            // The class was made by code that this walk did not follow.
            self.user_code_ran();
            return Flow::Continues;
        }
        if candidates
            .iter()
            .any(|name| self.analyser.result.all_procs.contains_key(name))
        {
            self.user_code_ran();
            return Flow::Continues;
        }
        self.registry_command(call, depth)
    }

    fn lookup(&self, namespace: &str, written: &str) -> Option<(&str, &Known)> {
        qualify_candidates(namespace, written)
            .iter()
            .find_map(|name| self.known.get_key_value(name.as_str()))
            .map(|(name, known)| (name.as_str(), known))
    }

    fn user_code_ran(&mut self) {
        for known in self.known.values_mut() {
            known.after_user_code = true;
        }
    }

    /// The thing behind `written`, when it is certainly still there.
    fn certain(&self, namespace: &str, written: &str) -> Option<(&str, &Thing)> {
        self.lookup(namespace, written)
            .filter(|(_, known)| !(known.after_user_code && self.may_remove))
            .map(|(name, known)| (name, &known.thing))
    }

    /// A call of a procedure, an object or a class of the document.
    fn known_command(&mut self, call: &Call<'_>, name: &str, thing: &Thing) -> Flow {
        let word = call.words.first().map(String::as_str);
        let removes = word.is_none_or(is_dynamic_word)
            || word.is_some_and(|word| {
                self.registry
                    .object_command_method(word)
                    .is_some_and(|method| method.destructive)
            });
        if *thing != Thing::Procedure && removes {
            self.known.clear();
            return Flow::Continues;
        }
        let named = word
            .filter(|_| matches!(thing, Thing::Class { .. }))
            .filter(|word| self.analyser.class_command_constructs_with(name, word))
            .and_then(|word| self.analyser.class_manufacturer_method(name, word))
            .and_then(|method| method.names_instance_at)
            .map(usize::from);
        if let Some(at) = named {
            let hierarchy = self.analyser.result.class_hierarchy();
            let made = if self.analyser.instances_are_classes(name, Some(hierarchy)) {
                Thing::Class {
                    superclasses: Vec::new(),
                }
            } else {
                Thing::Object
            };
            self.create(call, at, made);
        }
        self.user_code_ran();
        Flow::Continues
    }

    fn registry_command(&mut self, call: &Call<'_>, depth: u32) -> Flow {
        let registry = self.registry;
        let Some(spec) = registry.get(call.head) else {
            self.known.clear();
            return Flow::Continues;
        };
        if spec.traits.contains(Traits::TERMINATES_BLOCK) {
            return Flow::Stops;
        }
        let args: Vec<&str> = call.words.iter().map(String::as_str).collect();
        let grammar = spec
            .definition_body
            .filter(|grammar| grammar.family == DefinerFamily::TclOo);
        if let Some(grammar) = grammar {
            let side = registry
                .resolve_call(call.head, &args, None)
                .and_then(|resolved| resolved.analyser_hook)
                .and_then(TclOoDefinitionSide::for_hook);
            match side {
                Some(side) => self.definition(call, grammar, side, depth),
                None => self.class_creation(call, grammar, depth),
            }
            return Flow::Continues;
        }
        self.object_operand(call, &args);
        if let Some(name) = self.defined_procedure(call, &args) {
            self.known.insert(
                call.qualified(&name),
                Known {
                    thing: Thing::Procedure,
                    after_user_code: false,
                },
            );
            return Flow::Continues;
        }
        if let Some((namespace, body)) = self.namespace_body(call, &args) {
            return self.script(body, &namespace, depth + 1);
        }
        if self.leaves_commands_alone(call, &args) {
            return Flow::Continues;
        }
        self.known.clear();
        Flow::Continues
    }

    /// Report the word of an introspection or of a copy that names something
    /// else than the class or object it has to.
    fn object_operand(&mut self, call: &Call<'_>, args: &[&str]) {
        let copies = || {
            self.command_changes(call, args)
                .facts()
                .iter()
                .any(|fact| {
                    matches!(
                        fact.transition,
                        StateTransition::ObjectDispatch(ObjectDispatchTransition::Copy {
                            source: TransitionSubject::Literal(_),
                            ..
                        })
                    )
                })
                .then_some((0, false))
        };
        let Some((at, needs_class)) =
            (self.registry.introspected_object(call.head, args)).or_else(copies)
        else {
            return;
        };
        if call.computed(at) || (0..at).any(|word| call.computed(word)) {
            return;
        }
        let written = args[at];
        let message = match self.certain(call.namespace, written) {
            Some((_, Thing::Procedure)) => format!("{written} does not refer to an object"),
            // `oo::objdefine NAME class …` can make a class of an object.
            Some((_, Thing::Object)) if needs_class && self.analyser.objdefined_vars.is_empty() => {
                format!("\"{written}\" is not a class")
            }
            _ => return,
        };
        self.report(DiagCode::W161, call.tokens[at].span, &message);
    }

    /// The literal namespace and body of `namespace eval NAME {…}`.
    fn namespace_body(&self, call: &Call<'_>, args: &[&str]) -> Option<(String, Span)> {
        let at = self
            .registry
            .arg_indices_for_role(call.head, args, ArgRole::NamespaceName)
            .into_iter()
            .next()?;
        let body = self
            .registry
            .arg_indices_for_role(call.head, args, ArgRole::Body)
            .into_iter()
            .next()?;
        let token = call.tokens.get(body)?;
        if args.len() != body + 1 || token.kind != TokenType::Str || call.computed(at) {
            return None;
        }
        let (text, start) = inner_of(&self.analyser.source, *token)?;
        let end = start + u32::try_from(text.len()).ok()?;
        Some((call.qualified(args[at]), Span::new(start, end)))
    }

    /// Whether a registered command runs no script and changes no command.
    fn leaves_commands_alone(&self, call: &Call<'_>, args: &[&str]) -> bool {
        let registry = self.registry;
        let runs_code = registry.get(call.head).is_none_or(|spec| {
            spec.traits
                .intersects(Traits::DYNAMIC_EVAL_BODY.union(Traits::LOADS_EXTERNAL_UNIT))
        }) || [
            ArgRole::Body,
            ArgRole::LambdaLiteral,
            ArgRole::CommandPrefix,
        ]
        .into_iter()
        .any(|role| {
            !registry
                .arg_indices_for_role(call.head, args, role)
                .is_empty()
        }) || registry
            .arg_indices_for_role(call.head, args, ArgRole::Expr)
            .into_iter()
            .any(|at| args[at].contains('['));
        if runs_code {
            return false;
        }
        self.command_changes(call, args).command_resolution_impact()
            == CommandResolutionImpact::None
    }

    /// What the registry says the call does to the commands of the program.
    fn command_changes(&self, call: &Call<'_>, args: &[&str]) -> StateTransitions {
        let words: Vec<InvocationWord<'_>> = args
            .iter()
            .enumerate()
            .map(|(at, word)| {
                if call.computed(at) {
                    InvocationWord::Dynamic
                } else {
                    InvocationWord::Literal(word)
                }
            })
            .collect();
        crate::alias::invocation_transitions(self.registry, call.head, &words)
    }

    /// The name of the procedure that the call defines, and does nothing else.
    fn defined_procedure(&self, call: &Call<'_>, args: &[&str]) -> Option<String> {
        let changes = self.command_changes(call, args);
        let mut bindings = changes
            .facts()
            .iter()
            .filter_map(|fact| match &fact.transition {
                StateTransition::CommandBinding(binding) => Some(binding),
                _ => None,
            });
        match (bindings.next(), bindings.next()) {
            (
                Some(CommandBindingTransition::Define {
                    name: TransitionSubject::Literal(name),
                    kind: CommandBindingDefinitionKind::Procedure,
                }),
                None,
            ) => Some(name.clone()),
            _ => None,
        }
    }

    /// `METACLASS create NAME ?script?` of a metaclass that Tcl supplies.
    fn class_creation(
        &mut self,
        call: &Call<'_>,
        grammar: &'static DefinitionBodyGrammar,
        depth: u32,
    ) {
        let named = call
            .words
            .first()
            .and_then(|word| self.registry.manufacturer_method(call.head, word))
            .and_then(|method| method.names_instance_at)
            .map(usize::from);
        let Some(at) = named else {
            if call
                .words
                .first()
                .is_none_or(|word| self.registry.manufacturer_method(call.head, word).is_none())
            {
                self.known.clear();
            }
            return;
        };
        let Some(name) = call.words.get(at).filter(|_| !call.computed(at)) else {
            self.known.clear();
            return;
        };
        let class = call.qualified(name);
        if self.create(
            call,
            at,
            Thing::Class {
                superclasses: Vec::new(),
            },
        ) && let Some(token) = call.tokens.get(at + 1)
        {
            self.definition_script((call.namespace, Some(&class)), *token, grammar, depth);
        }
        // `METACLASS create NAME` runs nothing of the document's.
    }

    /// Bind the instance name at `at`; `false` when Tcl refuses it.
    fn create(&mut self, call: &Call<'_>, at: usize, made: Thing) -> bool {
        let Some((written, token)) = call.words.get(at).zip(call.tokens.get(at)) else {
            return true;
        };
        if call.computed(at) {
            self.known.clear();
            return true;
        }
        if written.is_empty() {
            self.report(DiagCode::W160, token.span, "object name must not be empty");
            return false;
        }
        let name = call.qualified(written);
        let known = self
            .known
            .get(&name)
            .filter(|known| !(known.after_user_code && self.may_remove))
            .map(|known| match known.thing {
                Thing::Procedure => "a procedure",
                Thing::Object => "an object",
                Thing::Class { .. } => "a class",
            });
        if let Some(kind) = known.or_else(|| self.core_command(&name)) {
            let message = format!(
                "cannot create '{written}': {kind} of that name exists already, and Tcl does not \
                 replace it"
            );
            self.report(DiagCode::W160, token.span, &message);
            return false;
        }
        self.known.insert(
            name,
            Known {
                thing: made,
                after_user_code: false,
            },
        );
        true
    }

    /// Whether `name` is one of the language's own commands, in place since
    /// the interpreter started.
    fn core_command(&self, name: &str) -> Option<&'static str> {
        let tail = name
            .strip_prefix("::")
            .filter(|tail| !tail.contains("::"))?;
        let spec = self.registry.get(tail)?;
        (!self.may_remove
            && spec.traits.contains(Traits::BYTE_COMPILED)
            && spec.required_package.is_none()
            && !spec.traits.contains(Traits::TCLOO_METHOD_CONTEXT))
        .then_some("a Tcl command")
    }

    /// `oo::define TARGET …` or `oo::objdefine TARGET …`.
    fn definition(
        &mut self,
        call: &Call<'_>,
        grammar: &'static DefinitionBodyGrammar,
        side: TclOoDefinitionSide,
        depth: u32,
    ) {
        let Some((target, token)) = call.words.first().zip(call.tokens.first()) else {
            return;
        };
        let found = self
            .certain(call.namespace, target)
            .filter(|_| !call.computed(0))
            .map(|(name, thing)| (name.to_owned(), thing.clone()));
        let refused = match found.as_ref().map(|(_, thing)| thing) {
            Some(Thing::Procedure) => Some("an object"),
            Some(Thing::Object) if side == TclOoDefinitionSide::Class => Some("a class"),
            _ => None,
        };
        if let Some(kind) = refused {
            let message = format!("{target} does not refer to {kind}");
            self.report(DiagCode::W315, token.span, &message);
            return;
        }
        let class = found
            .filter(|_| side == TclOoDefinitionSide::Class)
            .map(|(name, _)| name);
        let place = (call.namespace, class.as_deref());
        if let [_, _] = call.words
            && let Some(token) = call.tokens.get(1)
        {
            self.definition_script(place, *token, grammar, depth);
        } else if call.words.len() > 1 {
            self.definition_statement(place, (&call.words[1..], &call.tokens[1..]), grammar, depth);
        }
    }

    /// The script `body` of a definition, of a class where it is known.
    fn definition_script(
        &mut self,
        place: (&str, Option<&str>),
        body: Token,
        grammar: &'static DefinitionBodyGrammar,
        depth: u32,
    ) {
        let analyser = self.analyser;
        let written = (body.span.start() as usize)..(body.span.end() as usize);
        if analyser.source.get(written) == Some("{}") {
            return;
        }
        let Some((text, start)) = inner_of(&analyser.source, body).filter(|(text, _)| {
            depth < MAX_DEPTH && (is_braced(&analyser.source, body) || !is_dynamic_word(text))
        }) else {
            self.user_code_ran();
            return;
        };
        let config = analyser.lexer_config();
        for statement in segment_commands_with_offset_and_config(text, start, config) {
            if statement.is_partial {
                self.known.clear();
                return;
            }
            self.substitutions(&statement, DEFINITION_NAMESPACE, depth);
            let words = (&statement.texts[..], &statement.argv[..]);
            self.definition_statement(place, words, grammar, depth);
        }
    }

    /// One statement of a definition: a member, or any other command.
    fn definition_statement(
        &mut self,
        place: (&str, Option<&str>),
        (words, tokens): (&[String], &[Token]),
        grammar: &'static DefinitionBodyGrammar,
        depth: u32,
    ) {
        let Some((keyword, arguments)) = words.split_first() else {
            return;
        };
        // A command wins over an abbreviated member: `rename` is not
        // `renamemethod`.
        let Some(member) = grammar
            .member_named(keyword, None)
            .filter(|member| member.keyword == keyword || self.registry.get(keyword).is_none())
        else {
            let expands = tokens.first().is_none_or(|token| {
                let start = token.span.start() as usize;
                self.analyser.source.get(start..start + 3) == Some("{*}")
            });
            if expands || is_dynamic_word(keyword) {
                self.user_code_ran();
                return;
            }
            let call = Call {
                head: keyword,
                words: arguments,
                tokens: &tokens[1..],
                namespace: DEFINITION_NAMESPACE,
            };
            self.call(&call, depth + 1);
            return;
        };
        if let MemberEffect::InitScript {
            timing: InitTiming::AtDefinition,
            ..
        } = member.effect
        {
            // It runs in the namespace of the class, whose name nobody knows.
            self.known.clear();
            return;
        }
        if member.wrapper_block_body {
            let place = (place.0, None);
            if let [_] = arguments {
                self.definition_script(place, tokens[1], grammar, depth + 1);
            } else {
                self.definition_statement(place, (arguments, &tokens[1..]), grammar, depth + 1);
            }
            return;
        }
        if let Some(class) = place.1 {
            self.relation(
                (place.0, class),
                (keyword, arguments, &tokens[1..]),
                grammar,
            );
        }
    }

    /// `superclass …` or `mixin …` in the definition of `class`.
    fn relation(
        &mut self,
        (namespace, class): (&str, &str),
        (keyword, words, tokens): (&str, &[String], &[Token]),
        grammar: &'static DefinitionBodyGrammar,
    ) {
        let Some(member) = grammar.member_named(keyword, None) else {
            return;
        };
        let MemberEffect::Relation {
            slot: slot @ (RelationSlot::Superclass | RelationSlot::Mixin),
        } = member.effect
        else {
            return;
        };
        let Some((operation, values)) = member.slot.and_then(|slot| slot.split_call(words)) else {
            return;
        };
        let superclass = slot == RelationSlot::Superclass;
        if operation == SlotOp::Remove {
            if superclass && let Some(superclasses) = self.superclasses_of(class) {
                superclasses.clear();
            }
            return;
        }
        let skipped = words.len() - values.len();
        let mut parents = Vec::new();
        for (written, token) in values.iter().zip(&tokens[skipped..]) {
            if token.kind != TokenType::Esc || is_dynamic_word(written) {
                continue;
            }
            let Some((name, thing)) = self.certain(namespace, written) else {
                continue;
            };
            let refused = match thing {
                Thing::Procedure => Some(format!("{written} does not refer to an object")),
                Thing::Object if superclass => Some("only a class can be a superclass".to_owned()),
                Thing::Object => Some("may only mix in classes".to_owned()),
                Thing::Class { .. } if superclass && self.descends_from(name, class) => {
                    Some("attempt to form circular dependency graph".to_owned())
                }
                Thing::Class { .. } if !superclass && name == class => {
                    Some("may not mix a class into itself".to_owned())
                }
                Thing::Class { .. } => {
                    parents.push(name.to_owned());
                    None
                }
            };
            if let Some(message) = refused {
                self.report(DiagCode::W315, token.span, &message);
                return;
            }
        }
        if superclass && let Some(superclasses) = self.superclasses_of(class) {
            if matches!(operation, SlotOp::Set | SlotOp::Clear) {
                superclasses.clear();
            }
            superclasses.extend(parents);
        }
    }

    fn superclasses_of(&mut self, class: &str) -> Option<&mut Vec<String>> {
        match &mut self.known.get_mut(class)?.thing {
            Thing::Class { superclasses } => Some(superclasses),
            _ => None,
        }
    }

    fn descends_from(&self, class: &str, ancestor: &str) -> bool {
        let mut open = vec![class.to_owned()];
        let mut seen = HashSet::new();
        while let Some(name) = open.pop() {
            if name == ancestor {
                return true;
            }
            if let Some(Thing::Class { superclasses }) = self.known.get(&name).map(|k| &k.thing)
                && seen.insert(name)
            {
                open.extend(superclasses.iter().cloned());
            }
        }
        false
    }

    fn report(&mut self, code: DiagCode, span: Span, message: &str) {
        let message = if code == DiagCode::W315 {
            format!("this class definition cannot run: {message}")
        } else {
            message.to_owned()
        };
        self.found
            .push(Diagnostic::new(code, span, message, Severity::Warning));
    }
}

/// Whether the word at `token` stands in braces, so that nothing in it is
/// substituted.
pub(super) fn is_braced(source: &str, token: Token) -> bool {
    source.as_bytes().get(token.span.start() as usize) == Some(&b'{')
}

/// One command of the load, with its words apart from the head.
struct Call<'a> {
    head: &'a str,
    words: &'a [String],
    tokens: &'a [Token],
    namespace: &'a str,
}

impl Call<'_> {
    fn computed(&self, at: usize) -> bool {
        self.words
            .get(at)
            .zip(self.tokens.get(at))
            .is_none_or(|(word, token)| token.kind != TokenType::Str && is_dynamic_word(word))
    }

    /// The command that a definer binds for `written` in this namespace.
    fn qualified(&self, written: &str) -> String {
        qualify_candidates(self.namespace, written)
            .into_iter()
            .next()
            .unwrap_or_default()
    }
}
