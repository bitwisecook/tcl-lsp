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

//! The places outside a class's own dispatch calls that name one of its
//! methods or properties, for references and rename.
//!
//! A rename has to change every word that names the member or be refused. The
//! call sites (`my m`, `$o m`) come from [`crate::references`]; this module
//! adds the words that name a member without calling it (`filter m` in a
//! subclass, `info class definition C m`, `link m`, `configure -p`) and finds
//! the calls whose object nothing proves, which refuse the rename.
//!
//! What a command does with such a word is registry data; no command is named
//! here.

use tcl_compiler::analyser::types::is_computed_class_name;
use tcl_compiler::analyser::{AnalysisResult, Scope, ScopeKind};
use tcl_compiler::segmenter::SegmentedCommand;
use tcl_lexer::{LexerConfig, Span, Token, TokenType};
use tcl_registry::definer::{
    BuiltinMethodReceiver, DefinerFamily, DefinitionBodyGrammar, MemberEffect, MemberRefKind,
    TclOoDefinitionSide,
};
use tcl_registry::{CommandRegistry, MethodSubject, Traits};

use crate::definition as def;
use crate::definition::MethodBucket;

/// A member: the class that declares it, its name, and which table holds it.
#[derive(Clone, Copy)]
pub(crate) struct Member<'a> {
    pub(crate) class_q: &'a str,
    pub(crate) name: &'a str,
    pub(crate) is_classmethod: bool,
}

/// What the document says about one member.
#[derive(Default)]
pub(crate) struct MemberSites {
    /// The words that name it, without any `-` before them.
    pub(crate) spans: Vec<Span>,
    /// The first word that may name it, and why nothing proves it.
    pub(crate) unclear: Option<(Span, String)>,
}

impl MemberSites {
    fn names(&mut self, span: Span) {
        if !self.spans.contains(&span) {
            self.spans.push(span);
        }
    }

    fn unclear(&mut self, span: Span, reason: impl FnOnce() -> String) {
        if self.unclear.is_none() {
            self.unclear = Some((span, reason()));
        }
    }
}

/// What one file does with objects that no record of theirs shows.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ObjectHints {
    /// It changes the class or the mixins of an object.
    changes_objects: bool,
    /// The plain words it hands to commands: one can name a new object
    /// (`oo::copy $o NAME`). The word that names a class in its definition is
    /// not among them.
    arguments: rustc_hash::FxHashSet<String>,
}

impl ObjectHints {
    /// The hints that `source` gives.
    #[must_use]
    pub fn of(
        source: &str,
        dialect: &'static tcl_dialect::DialectProfile,
        analysis: &AnalysisResult,
    ) -> Self {
        let document = Document::new(source, dialect, analysis);
        Self::of_commands(document, &document.commands())
    }

    fn of_commands(document: Document<'_>, commands: &[SegmentedCommand]) -> Self {
        let class_names: rustc_hash::FxHashSet<(u32, u32)> = document
            .analysis
            .all_classes
            .values()
            .map(|class| (class.name_span.start(), class.name_span.end()))
            .collect();
        let words = |command: &SegmentedCommand| -> Vec<String> {
            (1..command.argv.len())
                .filter_map(|index| literal(command, index))
                .filter(|(text, token)| {
                    !text.contains(char::is_whitespace)
                        && !class_names.contains(&(token.span.start(), token.span.end()))
                })
                .map(|(text, _)| text.to_owned())
                .collect()
        };
        Self {
            changes_objects: commands
                .iter()
                .any(|command| changes_an_objects_class(document, command)),
            arguments: commands.iter().flat_map(words).collect(),
        }
    }
}

/// The document a scan reads.
#[derive(Clone, Copy)]
pub(crate) struct Document<'a> {
    pub(crate) source: &'a str,
    pub(crate) dialect: &'static tcl_dialect::DialectProfile,
    pub(crate) analysis: &'a AnalysisResult,
    pub(crate) registry: &'a CommandRegistry,
}

/// The object a word names: the class it dispatches in, and the side.
pub(crate) type Receiver = (String, MethodBucket);

impl<'a> Document<'a> {
    pub(crate) fn new(
        source: &'a str,
        dialect: &'static tcl_dialect::DialectProfile,
        analysis: &'a AnalysisResult,
    ) -> Self {
        Self {
            source,
            dialect,
            analysis,
            registry: crate::registry_for_dialect_profile(dialect),
        }
    }

    pub(crate) fn commands(&self) -> Vec<SegmentedCommand> {
        let mut commands: Vec<SegmentedCommand> = Vec::new();
        let mut seen = rustc_hash::FxHashSet::default();
        let mut visit = |command: &SegmentedCommand| {
            if seen.insert((command.span.start(), command.span.end())) {
                commands.push(command.clone());
            }
        };
        crate::rename_safety::walk_document(self.source, self.dialect, self.analysis, &mut visit);
        // The bodies that are no method's: a property's, and the script with
        // which a class sets itself up.
        let mut walked = rustc_hash::FxHashSet::default();
        for class in self.analysis.all_classes.values() {
            walked.extend(crate::references::method_bodies(class));
        }
        let mut bodies = Vec::new();
        method_scope_bodies(&self.analysis.global_scope, &mut bodies, 0);
        bodies.retain(|body| walked.insert(*body));
        if !bodies.is_empty() {
            let document = crate::references::DispatchScan::new(self.source, self.dialect);
            for body in bodies {
                crate::rename_safety::walk_body(&document, body, &mut visit);
            }
        }
        commands.sort_by_key(|command| command.span.start());
        commands
    }

    /// The object that `word` stands for at `offset`.
    pub(crate) fn receiver(&self, word: &str, offset: u32) -> Option<Receiver> {
        let config = LexerConfig::for_profile(Some(self.dialect));
        if def::is_self_dispatch_keyword(word) || def::is_self_receiver_call(word, config) {
            let class = def::enclosing_class_at(self.analysis, offset)?;
            return Some((class.to_owned(), self.enclosing_bucket(class, offset)));
        }
        if self.registry.dispatches_on_class_of_object(word) {
            let class = def::enclosing_class_at(self.analysis, offset)?;
            return Some((class.to_owned(), MethodBucket::Class));
        }
        if let Some(class) = def::class_object_receiver_class(self.analysis, word, offset) {
            return Some((class, MethodBucket::Class));
        }
        let (name, is_dollar) = crate::completion::dispatch_receiver_of(word, self.dialect)?;
        def::receiver_class_and_bucket_at(self.analysis, &name, is_dollar, offset)
            .map(|(class, bucket)| (class.clone(), bucket))
    }

    /// Whether `$word` at `offset`, in a body with variables of its own (a
    /// lambda, a `namespace eval`), is not the variable that the document
    /// binds under that name.
    fn is_another_variable(&self, word: &str, commands: &[SegmentedCommand], offset: u32) -> bool {
        let at = offset as usize;
        let Some(body) = commands
            .iter()
            .filter(|command| {
                contains(command.span, offset)
                    && self.registry.get(command.name()).is_none_or(|spec| {
                        spec.definition_body.is_none()
                            && !spec.traits.contains(Traits::INSTALLS_NAMED_DEFINITION)
                    })
            })
            .flat_map(|command| {
                crate::references::frame_shifted_dispatch_regions(
                    self.source,
                    self.dialect,
                    command,
                )
            })
            .filter(|(start, end)| (*start..*end).contains(&at))
            .map(|(start, _)| start)
            .max()
        else {
            return false;
        };
        let facts = &self.analysis.object_handle_facts;
        let own_scope = facts
            .owner_at(offset)
            .is_some_and(|owner| owner.span.start() as usize + 1 >= body);
        !own_scope
            || facts
                .classes_in_scope(offset, tcl_syntax::naming::var_reference(word))
                .is_none()
    }

    /// Whether `my` at `offset` reaches the class object or an instance.
    pub(crate) fn enclosing_bucket(&self, class_q: &str, offset: u32) -> MethodBucket {
        let in_class_method = self.analysis.all_classes.get(class_q).is_some_and(|class| {
            class
                .class_methods
                .values()
                .any(|method| contains(method.body_span, offset))
        });
        if in_class_method {
            MethodBucket::Class
        } else {
            MethodBucket::Instance
        }
    }

    /// Whether a command word at `offset` stands in the definition script of a
    /// class, outside the bodies of its methods.
    fn is_definition_word(&self, offset: u32) -> bool {
        self.analysis
            .class_body_spans
            .iter()
            .any(|(_, body)| contains(*body, offset))
            && !self.in_member_body(offset)
    }

    /// Whether `offset` is in the body of a method, constructor or destructor.
    pub(crate) fn in_member_body(&self, offset: u32) -> bool {
        self.analysis.all_classes.values().any(|class| {
            crate::references::collect_member_bodies(class)
                .iter()
                .any(|body| contains(*body, offset))
        })
    }

    /// The class whose `method` a call on `receiver` runs.
    pub(crate) fn provider(&self, (class_q, bucket): &Receiver, method: &str) -> Option<&'a str> {
        crate::oo_dispatch::method_dispatch_provider(self.analysis, class_q, method, false, *bucket)
            .map(|(provider, _)| provider)
    }

    /// Whether `metaclass`, by which a class was made (`M create C {…}`), gives
    /// its instances `member`, so that the class itself has it as a method.
    fn maker_provides(&self, metaclass: &str, member: Member<'_>) -> bool {
        tcl_compiler::analyser::class_hierarchy::resolve_written_class_name(
            metaclass,
            &self.analysis.all_classes,
        )
        .is_some_and(|maker| {
            self.provider(&(maker, MethodBucket::Instance), member.name) == Some(member.class_q)
        })
    }

    pub(crate) fn grammar(&self, class_q: &str) -> Option<&'static DefinitionBodyGrammar> {
        let metaclass = &self.analysis.all_classes.get(class_q)?.metaclass;
        let known = |class: &str| self.registry.get(class)?.definition_body;
        // A metaclass of the program follows the one that it extends.
        known(metaclass).or_else(|| {
            let metaclass = tcl_compiler::analyser::class_hierarchy::resolve_written_class_name(
                metaclass,
                &self.analysis.all_classes,
            )?;
            self.analysis
                .class_hierarchy()
                .mro_or_self(&metaclass)
                .iter()
                .find_map(|class| known(class))
        })
    }

    /// Whether `class_q` or an ancestor is a class of the script language
    /// itself that answers `method`.
    pub(crate) fn overrides_built_in(&self, class_q: &str, method: &str) -> bool {
        let Some(grammar) = self.grammar(class_q) else {
            return false;
        };
        grammar.family == DefinerFamily::TclOo
            && (grammar.builtin_object_methods.iter().any(|builtin| {
                builtin.name == method && builtin.receiver == BuiltinMethodReceiver::AnyObject
            }) || self
                .analysis
                .class_hierarchy()
                .mro_or_self(class_q)
                .iter()
                .filter(|class| !self.analysis.all_classes.contains_key(*class))
                .any(|class| self.registry.manufacturer_method(class, method).is_some()))
    }

    /// Whether `word` names a command this document or the registry knows.
    pub(crate) fn is_known_command(&self, word: &str, offset: u32) -> bool {
        self.registry.get(word).is_some()
            || self
                .analysis
                .command_invocations
                .iter()
                .filter(|call| call.range.start() == offset)
                .any(|call| {
                    call.resolved_user_definition
                        || call
                            .resolved_qualified_name
                            .as_ref()
                            .is_some_and(|name| self.analysis.all_procs.contains_key(name))
                })
    }
}

fn method_scope_bodies(scope: &Scope, out: &mut Vec<Span>, depth: u32) {
    if crate::MAX_SCOPE_WALK_DEPTH.exceeded(depth) {
        return;
    }
    if scope.kind == ScopeKind::Method {
        out.extend(scope.body_span);
    }
    for child in &scope.children {
        method_scope_bodies(child, out, depth + 1);
    }
}

pub(crate) fn contains(span: Span, offset: u32) -> bool {
    span.start() <= offset && offset < span.end()
}

/// The words of `command` that the written text gives exactly, by position.
pub(crate) fn literal(command: &SegmentedCommand, index: usize) -> Option<(&str, Token)> {
    let token = *command.argv.get(index)?;
    let unexpanded = command
        .expand_word
        .as_ref()
        .is_none_or(|flags| flags.iter().take(index + 1).all(|expanded| !expanded));
    (unexpanded && token.kind == TokenType::Esc && !token.in_quote)
        .then(|| command.texts.get(index))
        .flatten()
        .map(|text| (text.as_str(), token))
}

/// Every place that names the method `member`, apart from its calls and the
/// definition words of its own class. `elsewhere` is what the other files of
/// the program do with objects.
pub(crate) fn method_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    member: Member<'_>,
    elsewhere: &[&ObjectHints],
) -> MemberSites {
    let document = Document::new(source, dialect, analysis);
    let mut sites = MemberSites::default();
    inherited_definition_words(document, member, &mut sites);
    if document.overrides_built_in(member.class_q, member.name)
        && let Some(span) = declaration(analysis, member)
    {
        sites.unclear(span, || {
            format!(
                "it replaces a method that Tcl gives every object, and Tcl calls `{}` by that name.",
                member.name
            )
        });
    }
    let commands = document.commands();
    let here = ObjectHints::of_commands(document, &commands);
    let hints: Vec<&ObjectHints> = std::iter::once(&here)
        .chain(elsewhere.iter().copied())
        .collect();
    let mut linked = false;
    for command in &commands {
        introspection_word(document, member, command, &mut sites);
        class_method_call(document, member, command, &mut sites);
        linked |= link_words(document, member, command, &mut sites);
        object_mixin_override(document, member, command, &mut sites);
        if own_method_call(document, member, command, &mut sites) {
            continue;
        }
        unproven_call(document, member, command, (&commands, &hints), &mut sites);
    }
    if linked {
        for command in &commands {
            linked_call(document, member, command, &mut sites);
        }
    }
    sites
}

fn declaration(analysis: &AnalysisResult, member: Member<'_>) -> Option<Span> {
    let class = analysis.all_classes.get(member.class_q)?;
    let table = if member.is_classmethod {
        &class.class_methods
    } else {
        &class.methods
    };
    table.get(member.name).map(|method| method.name_span)
}

/// `export m`, `filter m` and the like in the definition of a class that
/// inherits the method.
fn inherited_definition_words(document: Document<'_>, member: Member<'_>, sites: &mut MemberSites) {
    let class_method = document
        .analysis
        .all_classes
        .get(member.class_q)
        .and_then(|class| class.class_methods.get(member.name));
    // `self method m` is the class's own; no other class gets it.
    if member.is_classmethod && class_method.is_some_and(|method| method.is_self_method) {
        return;
    }
    let classes_inherit_another = class_method.is_some_and(|method| !method.is_self_method);
    for (class_q, class) in &document.analysis.all_classes {
        if class_q == member.class_q {
            continue;
        }
        let provider = |bucket| document.provider(&(class_q.clone(), bucket), member.name);
        let on_instances = provider(MethodBucket::Instance);
        let on_class = match provider(MethodBucket::Class) {
            Some(provider) => provider == member.class_q,
            None => !member.is_classmethod && document.maker_provides(&class.metaclass, member),
        };
        let on = if member.is_classmethod {
            crate::references::WordSides {
                retractions: false,
                instance: on_class && on_instances.is_none(),
                class_object: on_class,
            }
        } else {
            crate::references::WordSides {
                retractions: false,
                instance: on_instances == Some(member.class_q),
                class_object: on_class && !classes_inherit_another,
            }
        };
        for span in crate::references::member_reference_spans(
            document.source,
            document.dialect,
            document.analysis,
            class,
            member.name,
            on,
        ) {
            sites.names(span);
        }
    }
}

/// The method word of `info class definition C m` and its siblings.
fn introspection_word(
    document: Document<'_>,
    member: Member<'_>,
    command: &SegmentedCommand,
    sites: &mut MemberSites,
) {
    let Some((name, token)) = literal(command, 4).filter(|(name, _)| *name == member.name) else {
        return;
    };
    let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
    let Some(subject) = document.registry.introspected_method(command.name(), &args) else {
        return;
    };
    let receiver = document
        .receiver(args[2], token.span.start())
        .map(|(class, bucket)| match subject {
            MethodSubject::ClassInstances => (class, MethodBucket::Instance),
            MethodSubject::Object => (class, bucket),
        });
    let Some(receiver) = receiver else {
        sites.unclear(token.span, || {
            format!(
                "nothing proves which class `{}` has, so `{name}` may be this method.",
                args[2]
            )
        });
        return;
    };
    if side(member) == receiver.1 && document.provider(&receiver, name) == Some(member.class_q) {
        sites.names(token.span);
    }
}

fn side(member: Member<'_>) -> MethodBucket {
    if member.is_classmethod {
        MethodBucket::Class
    } else {
        MethodBucket::Instance
    }
}

/// Whether the code at `offset` belongs to an object whose `my m` is `member`.
fn is_own_member_at(document: Document<'_>, member: Member<'_>, offset: u32) -> bool {
    let Some(class) = def::enclosing_class_at(document.analysis, offset) else {
        return false;
    };
    let bucket = document.enclosing_bucket(class, offset);
    bucket == side(member)
        && document.provider(&(class.to_owned(), bucket), member.name) == Some(member.class_q)
}

/// The method words of `link m {alias m}`. Answers whether a plain `m` makes
/// a command of the method's own name.
fn link_words(
    document: Document<'_>,
    member: Member<'_>,
    command: &SegmentedCommand,
    sites: &mut MemberSites,
) -> bool {
    let links = document
        .registry
        .get(command.name())
        .is_some_and(|spec| spec.traits.contains(Traits::TCLOO_BINDS_METHOD_ALIAS));
    if !links || !is_own_member_at(document, member, command.span.start()) {
        return false;
    }
    let mut linked = false;
    for (index, token) in command.argv.iter().enumerate().skip(1) {
        if let Some((name, token)) = literal(command, index) {
            if name == member.name {
                sites.names(token.span);
                linked = true;
            }
            continue;
        }
        let (start, end) = crate::references::strip_outer_braces(document.source, token.span);
        let Some(pair) = document.source.get(start..end) else {
            continue;
        };
        let words: Vec<&str> = pair.split_ascii_whitespace().collect();
        if words.len() == 2 && words[1] == member.name {
            let at = start + pair.trim_end().len() - words[1].len();
            if let (Ok(from), Ok(to)) = (u32::try_from(at), u32::try_from(at + words[1].len())) {
                sites.names(Span::new(from, to));
            }
        }
    }
    linked
}

/// A call through the command that `link m` made.
fn linked_call(
    document: Document<'_>,
    member: Member<'_>,
    command: &SegmentedCommand,
    sites: &mut MemberSites,
) {
    if let Some((name, token)) = literal(command, 0)
        && name == member.name
        && is_own_member_at(document, member, token.span.start())
        && document.in_member_body(token.span.start())
    {
        sites.names(token.span);
    }
}

/// The statements by which `command` defines one object, each with the index of
/// its first word, and the grammar they follow.
pub(crate) fn object_definition_statements(
    document: Document<'_>,
    command: &SegmentedCommand,
) -> Option<(
    &'static DefinitionBodyGrammar,
    Vec<crate::references::MemberStatement>,
)> {
    let spec = document.registry.get(command.name())?;
    let side = spec.analyser_hook.and_then(TclOoDefinitionSide::for_hook)?;
    let grammar = spec.definition_body?;
    if side != TclOoDefinitionSide::Object {
        return None;
    }
    let statements = match command.argv.get(2) {
        Some(token) if command.argv.len() == 3 && token.kind == TokenType::Str => {
            let region = crate::references::strip_outer_braces(document.source, token.span);
            crate::references::definition_statements(document.source, document.dialect, region)
        }
        _ => vec![(command.clone(), 2)],
    };
    Some((grammar, statements))
}

/// The class words of the statements by which `command` changes the class or
/// the mixins of one object (`oo::objdefine $o mixin M`).
pub(crate) fn object_class_words(document: Document<'_>, command: &SegmentedCommand) -> Vec<Token> {
    let Some((grammar, statements)) = object_definition_statements(document, command) else {
        return Vec::new();
    };
    let mut words = Vec::new();
    for (statement, at) in &statements {
        let member = statement.texts.get(*at).and_then(|word| {
            grammar.tcloo_definition_member(
                word,
                TclOoDefinitionSide::Object,
                Some(document.dialect.surface_query()),
            )
        });
        if member.is_some_and(|member| {
            member.all_args_ref == Some(MemberRefKind::Class)
                || member.effect == MemberEffect::Configuration
        }) {
            words.extend(statement.argv.iter().skip(at + 1).copied());
        }
    }
    words
}

fn changes_an_objects_class(document: Document<'_>, command: &SegmentedCommand) -> bool {
    !object_class_words(document, command).is_empty()
}

/// A class mixed into one object, when it and the object's class both have the
/// method: the two are one name for that object alone.
fn object_mixin_override(
    document: Document<'_>,
    member: Member<'_>,
    command: &SegmentedCommand,
    sites: &mut MemberSites,
) {
    if member.is_classmethod {
        return;
    }
    let words = object_class_words(document, command);
    let Some(object) = command.texts.get(1).filter(|_| !words.is_empty()) else {
        return;
    };
    let Some(receiver) = document.receiver(object, command.span.start()) else {
        return;
    };
    let of_object = document.provider(&receiver, member.name);
    for token in words {
        let text = crate::references::source_span_text(document.source, token.span);
        let Some(mixin) = tcl_compiler::analyser::class_hierarchy::resolve_written_class_name(
            text,
            &document.analysis.all_classes,
        ) else {
            continue;
        };
        let of_mixin = document.provider(&(mixin, MethodBucket::Instance), member.name);
        if of_object.is_some()
            && of_mixin.is_some()
            && of_object != of_mixin
            && [of_object, of_mixin].contains(&Some(member.class_q))
        {
            sites.unclear(token.span, || {
                format!(
                    "`{object}` alone gets a second `{}` from this class.",
                    member.name
                )
            });
        }
    }
}

/// `my m`, `$o m` and `myclass m` for a `classmethod m`, which an object of the
/// class answers too: Tcl gives it a method that hands the call to the class.
fn class_method_call(
    document: Document<'_>,
    member: Member<'_>,
    command: &SegmentedCommand,
    sites: &mut MemberSites,
) {
    let answers_on_objects = member.is_classmethod
        && document
            .analysis
            .all_classes
            .get(member.class_q)
            .and_then(|class| class.class_methods.get(member.name))
            .is_some_and(|method| !method.is_self_method);
    let Some((_, token)) =
        literal(command, 1).filter(|(name, _)| answers_on_objects && *name == member.name)
    else {
        return;
    };
    let head = command.name();
    let Some(receiver) = document.receiver(head, command.span.start()) else {
        return;
    };
    // `CLASS m` resolves by the calling namespace, which the scan for calls
    // on a class command does.
    let class_command = receiver.1 == MethodBucket::Class
        && literal(command, 0).is_some()
        && !def::is_self_dispatch_keyword(head)
        && !document.registry.dispatches_on_class_of_object(head);
    if class_command {
        return;
    }
    if receiver.1 == MethodBucket::Instance && document.provider(&receiver, member.name).is_some() {
        return;
    }
    let class_side = (receiver.0, MethodBucket::Class);
    if document.provider(&class_side, member.name) == Some(member.class_q) {
        sites.names(token.span);
    }
}

/// The method word of `my m` in a method that `oo::objdefine` gave to one
/// object. Answers whether `command` is such a call.
fn own_method_call(
    document: Document<'_>,
    member: Member<'_>,
    command: &SegmentedCommand,
    sites: &mut MemberSites,
) -> bool {
    let Some((_, token)) = literal(command, 1).filter(|(name, _)| *name == member.name) else {
        return false;
    };
    let (Some(head), Some(word)) = (command.argv.first(), command.texts.first()) else {
        return false;
    };
    let config = LexerConfig::for_profile(Some(document.dialect));
    let is_self = def::is_self_dispatch_keyword(word) || def::is_self_receiver_call(word, config);
    let is_class = document.registry.dispatches_on_class_of_object(word);
    if !is_self && !is_class {
        return false;
    }
    let (analysis, offset) = (document.analysis, head.span.start());
    let Some(owner) = def::method_owner_at(analysis, document.source, offset) else {
        return false;
    };
    let at =
        tcl_lexer::LineIndex::new(document.source).position_at_utf16(owner.offset, document.source);
    let own = def::object_member_state_at(
        analysis,
        document.source,
        owner.receiver,
        at.line,
        at.character.get(),
    );
    if is_self && own.is_some_and(|state| state.methods.contains_key(member.name)) {
        return true;
    }
    let Some((class, bucket)) = owner.class else {
        if def::enclosing_class_at(analysis, offset).is_none() {
            sites.unclear(token.span, || {
                format!(
                    "nothing proves which class `{}` has, so this call may run the method.",
                    owner.receiver
                )
            });
            return true;
        }
        return false;
    };
    let bucket = if is_class {
        MethodBucket::Class
    } else {
        bucket
    };
    if side(member) == bucket
        && document.provider(&(class.to_owned(), bucket), member.name) == Some(member.class_q)
    {
        sites.names(token.span);
    }
    true
}

/// A call `HEAD m` whose object nothing proves, though the program gives a
/// reason to believe that it is one of the member's class.
fn unproven_call(
    document: Document<'_>,
    member: Member<'_>,
    command: &SegmentedCommand,
    (commands, hints): (&[SegmentedCommand], &[&ObjectHints]),
    sites: &mut MemberSites,
) {
    let Some((_, token)) = literal(command, 1).filter(|(name, _)| *name == member.name) else {
        return;
    };
    let (Some(head), Some(word)) = (command.argv.first(), command.texts.first()) else {
        return;
    };
    if member.is_classmethod || command.single_token_word.first() == Some(&false) {
        return;
    }
    let offset = head.span.start();
    if let Some(receiver) = document.receiver(word, offset) {
        if head.kind == TokenType::Var && document.is_another_variable(word, commands, offset) {
            sites.unclear(token.span, || {
                format!(
                    "nothing proves which class `{word}` has here, so this call may run the method."
                )
            });
            return;
        }
        // An object whose class or mixins the program changes can answer
        // methods that its first class does not have, and so can one whose
        // class gets members through a computed name.
        let extended =
            hints.iter().any(|file| file.changes_objects) || is_computed_class_name(member.class_q);
        if extended
            && receiver.1 == MethodBucket::Instance
            && document.provider(&receiver, member.name).is_none()
            && !answers_otherwise(document, &receiver, word, (member.name, offset))
        {
            sites.unclear(token.span, || {
                format!(
                    "`{}` has no such method, but the program may give it to the object later.",
                    receiver.0
                )
            });
        }
        return;
    }
    let unproven = match head.kind {
        TokenType::Cmd => !is_another_construction(document, member, word, (hints, offset)),
        // The command name was given to an object by a call this analysis does
        // not follow (`oo::copy $o NAME`).
        TokenType::Esc => {
            !document.is_definition_word(offset)
                && !document.is_known_command(word, offset)
                && is_an_argument(hints, word)
        }
        _ => false,
    };
    if unproven {
        sites.unclear(token.span, || {
            format!("nothing proves which class `{word}` has, so this call may run the method.")
        });
    }
}

/// Whether a command of one of the files gets `word` as an argument.
fn is_an_argument(hints: &[&ObjectHints], word: &str) -> bool {
    hints.iter().any(|file| file.arguments.contains(word))
}

/// Whether `[K new]` at `offset`, which does not make an object of the
/// member's class here, can be left alone: `K` is that class, and something
/// else answers `new`, or `K` is another class and answers by itself.
/// What other files define as `K` is for the search over the program.
fn is_another_construction(
    document: Document<'_>,
    member: Member<'_>,
    receiver: &str,
    (hints, offset): (&[&ObjectHints], u32),
) -> bool {
    let analysis = document.analysis;
    let config = LexerConfig::for_profile(Some(document.dialect));
    let Some((command, words)) =
        tcl_compiler::value_shapes::parse_command_substitution_with_config(receiver, config)
    else {
        return false;
    };
    let Some(called) = words.first() else {
        return false;
    };
    let makes = document.registry.is_manufacturer_method(called);
    if command.contains(['$', '[']) {
        return false;
    }
    let namespace = def::namespace_context_at(
        &analysis.global_scope,
        offset,
        &analysis.namespace_overrides,
    );
    let path = analysis
        .namespace_paths
        .get(&namespace)
        .map_or(&[][..], Vec::as_slice);
    let candidates = tcl_syntax::naming::command_resolution_candidates(&namespace, path, &command);
    let is_rebound = candidates.iter().any(|name| {
        analysis.all_procs.contains_key(name) || def::rebinding_in_effect_at(analysis, name, offset)
    });
    let class = candidates
        .iter()
        .find_map(|name| analysis.all_classes.get(name));
    let Some(class) = class else {
        // `oo::copy C D` and the like make a class whose name is an argument.
        return makes && !is_rebound && !is_an_argument(hints, &command);
    };
    if class.is_computed() || analysis.class_object_may_answer(class, called) {
        return false;
    }
    // A class without a method of that name makes no object at all.
    !is_rebound
        || document.provider(
            &(class.qualified_name.clone(), MethodBucket::Instance),
            member.name,
        ) == Some(member.class_q)
}

/// Whether something other than a class of the document gives the object the
/// method: its own definition, the language, or a class only the registry
/// knows.
fn answers_otherwise(
    document: Document<'_>,
    receiver: &Receiver,
    word: &str,
    (method, offset): (&str, u32),
) -> bool {
    let analysis = document.analysis;
    let name = tcl_syntax::naming::var_reference(word);
    let position =
        tcl_lexer::LineIndex::new(document.source).position_at_utf16(offset, document.source);
    def::object_method_record_at(
        analysis,
        document.source,
        name,
        method,
        position.line,
        position.character.get(),
    )
    .is_some()
        || document.overrides_built_in(&receiver.0, method)
        || analysis
            .class_hierarchy()
            .property_accessor_methods(Some(document.registry), &receiver.0)
            .contains(&method)
}

/// Every `-name` that names the property `name` of `class_q`, without its
/// dash, and why a rename of the property is not safe.
pub(crate) fn property_sites(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    class_q: &str,
    name: &str,
) -> MemberSites {
    let document = Document::new(source, dialect, analysis);
    let property = Member {
        class_q,
        name,
        is_classmethod: false,
    };
    let mut sites = MemberSites::default();
    property_variable(document, property, &mut sites);
    for command in &document.commands() {
        property_options(document, property, command, &mut sites);
    }
    sites
}

/// The class that declares the property `name` of an object of `class_q`.
fn property_owner<'a>(document: Document<'a>, class_q: &str, name: &str) -> Option<&'a str> {
    document
        .analysis
        .class_hierarchy()
        .mro_or_self(class_q)
        .iter()
        .find_map(|class| {
            let (class, def) = document.analysis.all_classes.get_key_value(class)?;
            def.properties.contains_key(name).then_some(class.as_str())
        })
}

/// A property without its own reader or writer lives in the variable of the
/// same name, so code that uses that variable follows the property's name.
fn property_variable(document: Document<'_>, property: Member<'_>, sites: &mut MemberSites) {
    let Some(def) = document
        .analysis
        .all_classes
        .get(property.class_q)
        .and_then(|class| class.properties.get(property.name))
    else {
        return;
    };
    if def.has_getter && def.has_setter {
        return;
    }
    let hierarchy = document.analysis.class_hierarchy();
    let shares_objects = |class: &str| {
        hierarchy.is_subtype(class, property.class_q)
            || hierarchy.is_subtype(property.class_q, class)
    };
    let used =
        crate::instance_variables::classes_naming(document, property.name).any(shares_objects);
    if used {
        sites.unclear(def.name_span, || {
            format!(
                "the property keeps its value in the variable `{}`, which methods use by that name.",
                property.name
            )
        });
    }
}

/// The option words of one command that name `property`.
fn property_options(
    document: Document<'_>,
    property: Member<'_>,
    command: &SegmentedCommand,
    sites: &mut MemberSites,
) {
    let options: Vec<(usize, Token, bool)> = command
        .texts
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(index, text)| {
            let token = command.argv.get(index)?;
            let typed = text.strip_prefix('-').filter(|typed| !typed.is_empty())?;
            (token.kind == TokenType::Esc && !token.in_quote && property.name.starts_with(typed))
                .then_some((index, *token, typed == property.name))
        })
        .collect();
    if options.is_empty() {
        return;
    }
    let offset = command.span.start();
    let Some((class_q, bucket)) = document.receiver(command.name(), offset) else {
        // An option of a known command is that command's own.
        if let Some((_, token, true)) = options.iter().find(|(_, _, exact)| *exact)
            && !document.is_known_command(command.name(), offset)
        {
            sites.unclear(token.span, || {
                format!(
                    "nothing proves what `{}` does with this word.",
                    command.name()
                )
            });
        }
        return;
    };
    if property_owner(document, &class_q, property.name) != Some(property.class_q) {
        return;
    }
    let method = command.texts.get(1).map_or("", String::as_str);
    let hierarchy = document.analysis.class_hierarchy();
    let accessor = bucket == MethodBucket::Instance
        && hierarchy
            .property_accessor_methods(Some(document.registry), &class_q)
            .contains(&method);
    let made = (bucket == MethodBucket::Class)
        .then(|| {
            document
                .analysis
                .class_manufacturer_method(document.registry, &class_q, method)
        })
        .flatten();
    let handed_on = made.and_then(|made| {
        let before = arguments_before_options(document, &class_q)?;
        Some(usize::from(made.constructor_args_from) + 1 + before)
    });
    let first = if accessor { Some(2) } else { handed_on };
    for (index, token, exact) in options {
        if literal(command, index).is_none() {
            // After an expanded word nothing tells options from values.
            sites.unclear(token.span, || {
                format!("this `-{}` may be the property or a value.", property.name)
            });
        } else if first.is_some_and(|first| index >= first && (index - first).is_multiple_of(2)) {
            if exact {
                sites.names(Span::new(token.span.start() + 1, token.span.end()));
            } else if property_abbreviates(document, &class_q, &command.texts[index]) {
                sites.unclear(token.span, || {
                    format!("this shortens `-{}`.", property.name)
                });
            }
        } else if exact && !accessor {
            sites.unclear(token.span, || {
                format!("`{method}` may pass this word on to the property.")
            });
        }
    }
}

/// How many arguments the constructor of `class_q` takes before the options it
/// hands on (`constructor {name args} {my configure {*}$args}`), when it does.
fn arguments_before_options(document: Document<'_>, class_q: &str) -> Option<usize> {
    let analysis = document.analysis;
    let provider = analysis
        .class_hierarchy()
        .constructor_provider(class_q, document.source)?;
    // drift-ok: `provider` is a qualified name from the class hierarchy.
    let constructor = analysis.all_classes.get(provider)?.constructors.last()?;
    let rest = constructor
        .params
        .last()
        .filter(|_| tcl_compiler::signature_scan::arity::is_variadic(&constructor.params))?;
    let accessors = analysis
        .class_hierarchy()
        .property_accessor_methods(Some(document.registry), class_q);
    let hands_on = document.commands().iter().any(|command| {
        contains(constructor.body_span, command.span.start())
            && def::is_self_dispatch_keyword(command.name())
            && literal(command, 1).is_some_and(|(method, _)| accessors.contains(&method))
            && command.expand_word.as_ref().and_then(|flags| flags.last()) == Some(&true)
            && command
                .texts
                .last()
                .is_some_and(|word| tcl_syntax::naming::var_reference(word) == rest.name)
    });
    hands_on.then(|| constructor.params.len() - 1)
}

/// The property that the declaration or the option at `offset` names: its
/// class and its name.
pub(crate) fn property_at(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    offset: u32,
) -> Option<(String, String)> {
    let touches = |span: Span| contains(span, offset) || span.end() == offset;
    for (class_q, class) in &analysis.all_classes {
        let mut declared = class.properties.values();
        if let Some(property) = declared.find(|property| touches(property.name_span)) {
            return Some((class_q.clone(), property.name.clone()));
        }
    }
    let document = Document::new(source, dialect, analysis);
    let commands = document.commands();
    let command = commands
        .iter()
        .filter(|command| contains(command.span, offset))
        .max_by_key(|command| command.span.start())?;
    let index = command.argv.iter().position(|token| touches(token.span))?;
    let name = command.texts[index].strip_prefix('-')?;
    let (class_q, _) = document.receiver(command.name(), command.span.start())?;
    let owner = property_owner(document, &class_q, name)?;
    let sites = property_sites(source, dialect, analysis, owner, name);
    sites
        .spans
        .iter()
        .any(|span| span.end() == command.argv[index].span.end())
        .then(|| (owner.to_owned(), name.to_owned()))
}

/// Whether `option` is a unique prefix of one property of `class_q`.
fn property_abbreviates(document: Document<'_>, class_q: &str, option: &str) -> bool {
    let mut matching = rustc_hash::FxHashSet::default();
    for class in document.analysis.class_hierarchy().mro_or_self(class_q) {
        let Some(def) = document.analysis.all_classes.get(&class) else {
            continue;
        };
        matching.extend(
            def.properties
                .keys()
                .filter(|name| name.starts_with(option.trim_start_matches('-')))
                .cloned(),
        );
    }
    matching.len() == 1
}
