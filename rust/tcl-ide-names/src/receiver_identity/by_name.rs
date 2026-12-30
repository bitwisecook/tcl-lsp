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

//! Method dispatches read by name, for a document whose command proof has
//! stopped. The receiver's class comes from what the source writes, never from
//! a retained receipt, so only a [`AnalysisResult::for_name_advice`] view asks.

mod object_methods;
mod workspace_methods;

use tcl_binding::declarations::{ClassDef, MethodDef};
use tcl_diagnostics::analyser::class_hierarchy::class_method_of_instances;
use tcl_diagnostics::analyser::indirection::in_effect;
use tcl_diagnostics::analyser::{AnalysisResult, Scope};
use tcl_ide_model::dispatch_regions::strip_outer_braces;
use tcl_lexer::{LexerConfig, SourceImage, Span, Token, TokenType};
use tcl_model::class_members::MemberSide;
use tcl_model::scope::VarDef;
use tcl_registry::facts::FactView;
use tcl_registry::{AppendedArity, ArgRole, ClassObjectReceiver, MethodDispatchKind, Traits};
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

use super::{RetainedReceiverMethod, SourceMethodReceiver};
use crate::call_resolution::{
    CallResolution, command_indirection, import_chain_target, namespace_context_at,
};
use crate::method_receivers::{enclosing_class_at, lattice_singleton_class};
use crate::variable_queries::source_frame_extent;

pub use object_methods::{
    ObjectMethodRename, ObjectMethodSites, object_method_rename_at, object_method_sites_at,
};
pub use workspace_methods::{
    ConstructedReceiver, MadeInstances, ReplacedManufacturers, WorkspaceCommands,
    WorkspaceMethodWord, WorkspaceMethodWords, class_object_calls, constructed_receiver,
    constructor_call_at, made_instances, selector_at, workspace_dispatch_at_command,
    workspace_method_words,
};

/// The class and member table a written receiver dispatches on.
struct NamedReceiver<'a> {
    class: &'a ClassDef,
    side: MemberSide,
    /// Dispatch from inside the object, which reaches unexported methods.
    internal: bool,
}

/// The one command a word is proved to run.
struct ProvedCommand {
    /// Its name, unless a written receiver cannot be this command.
    receiver: Option<String>,
}

struct NamedScan<'a, 's> {
    analysis: &'a AnalysisResult,
    source: &'s str,
    config: LexerConfig,
    registry: FactView<'a>,
}

/// The method `command` dispatches to, read by name.
pub(super) fn dispatched_method<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Option<RetainedReceiverMethod<'a>> {
    NamedScan::new(analysis, source)?.method_at_word(command, 0)
}

/// The class of the object that `command` calls a literal method on, read by
/// name. `None` for a class's own command and for `my`.
#[must_use]
pub fn named_instance_class<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Option<&'a ClassDef> {
    let scan = NamedScan::new(analysis, source)?;
    let selector = sole_token(command, 1)?;
    let head = sole_token(command, 0)?;
    let name = command.texts.get(1)?;
    (matches!(selector.kind, TokenType::Esc | TokenType::Str) && !scan.object_overrides(head, name))
        .then(|| scan.receiver(head))
        .flatten()
        .filter(|object| object.side == MemberSide::Instance && !object.internal)
        .map(|object| object.class)
}

/// What a call dispatches on, before its method word is written.
pub struct NamedDispatch<'a> {
    /// The class of the object, or the class itself.
    pub class: &'a ClassDef,
    /// Whose methods answer: those of the instance or of the class object.
    pub side: MemberSide,
    /// Unexported methods answer too.
    pub internal: bool,
}

/// The object or class that `command` calls, read by name.
#[must_use]
pub fn dispatch_at_command<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Option<NamedDispatch<'a>> {
    let scan = NamedScan::new(analysis, source)?;
    let head = sole_token(command, 0)?;
    let receiver = scan
        .receiver(head)
        .or_else(|| scan.procedure_result(head))?;
    Some(NamedDispatch {
        class: receiver.class,
        side: receiver.side,
        internal: receiver.internal,
    })
}

/// Whether the call at `cursor` names a method that its object has and does not
/// export, so that Tcl answers `unknown method`.
#[must_use]
pub fn calls_unexported_method(analysis: &AnalysisResult, source: &str, cursor: u32) -> bool {
    let view = analysis.for_name_advice();
    let Some(scan) = NamedScan::new(&view, source) else {
        return false;
    };
    let mut hidden = false;
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        &view,
        &mut |command, _, _| {
            let callbacks = scan.callback_prefixes(command);
            hidden = std::iter::once((command, 0))
                .chain(
                    callbacks
                        .iter()
                        .map(|(prefix, receiver)| (prefix, *receiver)),
                )
                .any(|(prefix, receiver)| scan.names_unexported_method(prefix, receiver, cursor));
            hidden
        },
    );
    hidden
}

/// The methods the callback words of `command` name, read by name: `after 10
/// [list $o m]`, `after 10 obj m`, `-command [list obj m]`.
pub(super) fn captured_methods<'a>(
    analysis: &'a AnalysisResult,
    source: &str,
    command: &SegmentedCommand,
) -> Vec<RetainedReceiverMethod<'a>> {
    NamedScan::new(analysis, source).map_or_default(|scan| scan.callback_methods(command))
}

fn literal_through(command: &SegmentedCommand, last: usize) -> bool {
    command
        .expand_word
        .as_ref()
        .is_none_or(|flags| flags.iter().take(last + 1).all(|expanded| !expanded))
}

fn sole_token(command: &SegmentedCommand, word: usize) -> Option<Token> {
    (command.single_token_word.get(word) == Some(&true) && literal_through(command, word))
        .then(|| command.argv.get(word).copied())
        .flatten()
}

impl<'a, 's> NamedScan<'a, 's> {
    fn new(analysis: &'a AnalysisResult, source: &'s str) -> Option<Self> {
        Some(Self {
            analysis,
            source,
            config: analysis.body_lexer_config?,
            registry: analysis.resolved_registry()?,
        })
    }

    fn text(&self, token: Token) -> Option<&'s str> {
        self.source.get(token.span.as_range())
    }

    /// The method named by the word after the receiver at `receiver`.
    fn method_at_word(
        &self,
        command: &SegmentedCommand,
        receiver: usize,
    ) -> Option<RetainedReceiverMethod<'a>> {
        let selector = sole_token(command, receiver + 1)?;
        if !matches!(selector.kind, TokenType::Esc | TokenType::Str) {
            return None;
        }
        let name = command.texts.get(receiver + 1)?;
        let receiver = sole_token(command, receiver)?;
        if self.object_overrides(receiver, name) {
            return None;
        }
        let mut target = self.receiver(receiver)?;
        match self.object_exports(receiver, name) {
            Some(false) if !target.internal => return None,
            Some(true) => target.internal = true,
            _ => {}
        }
        let (class, method, metadata) = self.provider(&target, name)?;
        let image = SourceImage::document(self.source);
        let selector_input = self
            .analysis
            .retained_command_realm()
            .and_then(|realm| {
                realm.original_written_name_input_at_span_in_source(
                    &image,
                    selector.span,
                    self.config,
                )
            })
            // An unread body keeps no words; the declaration spells the same.
            .or_else(|| {
                (method.name == metadata.metadata().name)
                    .then(|| metadata.original_name_input().clone())
            })?;
        Some(RetainedReceiverMethod {
            class,
            receiver_class: target.class,
            method,
            metadata,
            own_entry: None,
            receiver: match metadata.side() {
                MemberSide::Instance => SourceMethodReceiver::Instance,
                MemberSide::ClassObject => SourceMethodReceiver::Class,
            },
            selector: selector.span,
            editable_selector: self.text(selector) == Some(name.as_str()),
            selector_input,
        })
    }

    fn names_unexported_method(
        &self,
        command: &SegmentedCommand,
        receiver: usize,
        cursor: u32,
    ) -> bool {
        let words = sole_token(command, receiver).zip(sole_token(command, receiver + 1));
        let Some((receiver_word, _)) = words.filter(|(_, selector)| {
            selector.span.start() <= cursor && cursor <= selector.span.end()
        }) else {
            return false;
        };
        let name = &command.texts[receiver + 1];
        if self.object_overrides(receiver_word, name)
            || self.object_exports(receiver_word, name) == Some(true)
        {
            return false;
        }
        self.receiver(receiver_word).is_some_and(|target| {
            let answers = |external| {
                self.analysis
                    .class_hierarchy()
                    .dispatch_provider(&target.class.qualified_name, name, external, target.side)
                    .is_some()
            };
            !target.internal && !answers(true) && answers(false)
        })
    }

    /// Whether an earlier `oo::objdefine $object export|unexport name` lets a
    /// caller reach `name` on the object in `receiver`. `None` without one.
    fn object_exports(&self, receiver: Token, name: &str) -> Option<bool> {
        let variable = whole_variable(self.text(receiver)?, self.config)?;
        let offset = receiver.span.start();
        let frame = source_frame_extent(self.analysis, offset);
        let mut states = self
            .analysis
            .object_member_state
            .get(variable)?
            .iter()
            .filter(|state| source_frame_extent(self.analysis, state.anchor_offset) == frame);
        let (Some(state), None) = (states.next(), states.next()) else {
            return None;
        };
        if state.conditional || state.anchor_offset > offset {
            return None;
        }
        match (state.exports.contains(name), state.unexports.contains(name)) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    }

    fn receiver(&self, token: Token) -> Option<NamedReceiver<'a>> {
        match token.kind {
            TokenType::Var => {
                let name = whole_variable(self.text(token)?, self.config)?;
                let offset = token.span.start();
                if let Some(class) = self.variable_class(name, offset) {
                    return self.instance(class);
                }
                let mut stored =
                    self.stored_substitutions(name, offset)?
                        .into_iter()
                        .map(|value| {
                            let inner = self.sole_substitution(value)?;
                            self.constructed_object(&inner, inner.texts.get(1)?)
                        });
                let object = stored.next()??;
                stored
                    .all(|other| {
                        other.is_some_and(|other| {
                            other.class.qualified_name == object.class.qualified_name
                        })
                    })
                    .then_some(object)
            }
            TokenType::Cmd => self.substituted_receiver(token),
            TokenType::Esc => self.command_receiver(self.text(token)?, token.span.start()),
            _ => None,
        }
    }

    fn instance(&self, class: &str) -> Option<NamedReceiver<'a>> {
        self.object(class, MemberSide::Instance)
    }

    fn object(&self, class: &str, side: MemberSide) -> Option<NamedReceiver<'a>> {
        Some(NamedReceiver {
            class: self.analysis.all_classes.get(self.copy_source(class))?,
            side,
            internal: false,
        })
    }

    fn variable_class(&self, name: &str, offset: u32) -> Option<&'a String> {
        lattice_singleton_class(self.analysis, name, offset).or_else(|| {
            (!self.analysis.ambiguous_instance_names.contains(name)
                && !self.holds_only_literals(name, offset))
            .then(|| self.analysis.instance_classes.get(name))
            .flatten()
        })
    }

    /// Whether every write of the variable in the frame of `offset` stores a
    /// literal. The record of an object is then of another frame's variable.
    fn holds_only_literals(&self, name: &str, offset: u32) -> bool {
        self.written_values(name, offset).is_some_and(|values| {
            values
                .iter()
                .all(|value| matches!(value.kind, TokenType::Esc | TokenType::Str))
        })
    }

    /// The value word of each `set name [...]` in the frame of `offset`, when
    /// every write of the variable stores a command substitution. An unproved
    /// construction leaves the variable without a recorded class.
    fn stored_substitutions(&self, name: &str, offset: u32) -> Option<Vec<Token>> {
        self.written_values(name, offset)
            .filter(|values| values.iter().all(|value| value.kind == TokenType::Cmd))
    }

    /// The value word of each `set name value` in the frame of `offset`, when
    /// the variable has no other write there.
    fn written_values(&self, name: &str, offset: u32) -> Option<Vec<Token>> {
        let frame = source_frame_extent(self.analysis, offset);
        let variable = innermost_variable(&self.analysis.global_scope, name, offset)?;
        if variable.link_target.is_some()
            || source_frame_extent(self.analysis, variable.definition_span.start()) != frame
        {
            return None;
        }
        let mut writes: Vec<Span> = variable
            .references
            .iter()
            .chain([&variable.definition_span])
            .copied()
            .filter(|span| self.source.get(span.as_range()) == Some(name))
            .collect();
        writes.sort_unstable_by_key(|span| span.start());
        writes.dedup();
        writes
            .into_iter()
            .map(|write| {
                let line = self
                    .source
                    .get(write.start() as usize..)?
                    .split('\n')
                    .next()?;
                let written = segment_commands_with_offset_and_config(
                    line,
                    write.start(),
                    self.config.nested(),
                )
                .into_iter()
                .next()?;
                let value = sole_token(&written, 1)?;
                (written.texts.len() == 2).then_some(value)
            })
            .collect()
    }

    /// Whether the document's release has the catalogue's command `word`.
    /// `callback` is new in Tcl 9.0.
    fn has_command(&self, word: &str) -> bool {
        self.analysis.resolved_input.as_ref().is_none_or(|input| {
            input
                .borrowed_context_registry()
                .context()
                .resolve_spec(self.registry, word)
                .is_some()
        })
    }

    /// Tcl 9.0 puts `myclass` in every object's namespace. A document may be
    /// for any release.
    fn has_own_class_command(&self) -> bool {
        self.analysis
            .resolved_profile()
            .and_then(|profile| profile.effective_tcl_version(None))
            .is_none_or(|version| version >= tcl_dialect::TclVersion::V9_0)
    }

    fn command_receiver(&self, word: &str, offset: u32) -> Option<NamedReceiver<'a>> {
        if self.registry.method_dispatch_keyword(word) == Some(MethodDispatchKind::SelfDispatch)
            || self
                .registry
                .invocation_traits(word, &[], None)
                .contains(Traits::BUILDS_SELF_METHOD_PREFIX)
                && self.has_command(word)
        {
            return self.enclosing_object(offset).map(|object| NamedReceiver {
                internal: true,
                ..object
            });
        }
        if word == tcl_registry::definer::TCLOO_OWN_CLASS_COMMAND && self.has_own_class_command() {
            let object = self.enclosing_object(offset)?;
            return (object.side == MemberSide::Instance).then_some(NamedReceiver {
                side: MemberSide::ClassObject,
                internal: true,
                ..object
            });
        }
        let winner = self.command_name(word, offset)?;
        if self.analysis.all_procs.contains_key(&winner) {
            return None;
        }
        let mut created = self
            .analysis
            .instance_command_bindings
            .iter()
            .filter(|binding| binding.qualified_name == winner)
            .map(|binding| binding.class_q.as_str());
        if let Some(class) = created.next() {
            return created
                .all(|other| other == class)
                .then(|| self.instance(class))
                .flatten();
        }
        self.object(&winner, MemberSide::ClassObject)
    }

    /// The command `word` names at `offset`: the retained identity while the
    /// proof still holds, else the first name the source has declared, moved
    /// or imported by then.
    fn command_name(&self, word: &str, offset: u32) -> Option<String> {
        if let Some(proved) = self.proved_command(word, offset) {
            let name = proved.receiver?;
            return Some(self.copy_source(&name).to_owned());
        }
        let analysis = self.analysis;
        let namespace = namespace_context_at(
            &analysis.global_scope,
            offset,
            &analysis.namespace_overrides,
        );
        let path = analysis
            .namespace_paths
            .get(&namespace)
            .map_or(&[][..], Vec::as_slice);
        for candidate in tcl_syntax::naming::command_resolution_candidates_from_namespace_keys(
            &namespace, path, word,
        ) {
            if self.prepends_arguments(&candidate, offset) {
                return None;
            }
            if let Some(moved) = command_indirection(analysis, &candidate, offset) {
                return moved.lookup_spelling().is_some().then_some(moved.target);
            }
            if self.is_declared(&candidate) && !self.renamed_away(&candidate, offset) {
                return Some(self.copy_source(&candidate).to_owned());
            }
            let (holder, tail) = tcl_syntax::naming::key_holder_and_tail(&candidate);
            let holder = if holder.is_empty() { "::" } else { holder };
            if let Some(imported) =
                import_chain_target(analysis, CallResolution::default(), holder, tail, offset)
                    .filter(|source| !self.forgotten(holder, source, tail, offset))
                    .map(|source| tcl_syntax::naming::qualify(&source, tail))
                    .filter(|name| self.is_declared(name))
            {
                return Some(imported);
            }
        }
        None
    }

    /// Whether a `namespace forget` between the last import of `tail` and
    /// `offset` took the command away again. The import's own log keeps an
    /// alias that an earlier failing call might have left in place.
    fn forgotten(&self, holder: &str, source: &str, tail: &str, offset: u32) -> bool {
        let here = |namespace: &str, at: Span| {
            namespace == holder && in_effect(self.analysis, at.start(), offset)
        };
        let last_import = self
            .analysis
            .namespace_imports
            .iter()
            .filter(|import| here(&import.ns, import.range))
            .filter(|import| {
                let (_, pattern) = tcl_syntax::naming::key_holder_and_tail(&import.pattern);
                tcl_syntax::glob::string_match(pattern, tail)
            })
            .map(|import| import.range.start())
            .max();
        self.analysis.namespace_forgets.iter().any(|forget| {
            here(&forget.ns, forget.range)
                && tcl_syntax::glob::string_match(&forget.pattern, tail)
                && forget
                    .source_ns
                    .as_deref()
                    .is_none_or(|from| from == source)
                && last_import.is_none_or(|import| import < forget.range.start())
        })
    }

    /// `None` when the proof does not say.
    fn proved_command(&self, word: &str, offset: u32) -> Option<ProvedCommand> {
        let binding = self
            .analysis
            .retained_command_realm()?
            .invocation_at_source(word, offset);
        let mut targets = binding.execution_targets();
        let target = targets.next()?;
        if binding.execution_is_unknown() || targets.next().is_some() {
            return None;
        }
        let receiver = target.prepended.is_empty().then(|| {
            target
                .identity
                .as_ref()
                .map(|identity| &identity.origin)
                .filter(|origin| self.is_declared(origin))
                .unwrap_or(&target.command)
                .clone()
        });
        Some(ProvedCommand { receiver })
    }

    /// The class whose methods `class` runs: for a class that `oo::copy` made
    /// and nothing defines further, the class it was copied from.
    fn copy_source<'n>(&'n self, class: &'n str) -> &'n str {
        let analysis = self.analysis;
        if analysis.all_classes.contains_key(class)
            || analysis.external_class_contributions.contains_key(class)
        {
            return class;
        }
        analysis
            .object_copies
            .get(class)
            .map_or(class, |(source, _)| source)
    }

    fn is_declared(&self, name: &str) -> bool {
        self.analysis.all_classes.contains_key(name)
            || self.analysis.object_copies.contains_key(name)
            || self.analysis.all_procs.contains_key(name)
            || self
                .analysis
                .instance_command_bindings
                .iter()
                .any(|binding| binding.qualified_name == name)
    }

    fn prepends_arguments(&self, name: &str, offset: u32) -> bool {
        self.analysis
            .command_aliases
            .get(name)
            .is_some_and(|alias| !alias.extras.is_empty())
            && self
                .analysis
                .alias_offsets
                .get(name)
                .is_some_and(|&at| in_effect(self.analysis, at, offset))
    }

    fn renamed_away(&self, name: &str, offset: u32) -> bool {
        self.analysis.renamed_commands.iter().any(|(new, old)| {
            old == name
                && self
                    .analysis
                    .rename_offsets
                    .get(new)
                    .is_some_and(|&at| in_effect(self.analysis, at, offset))
        })
    }

    /// The object whose member body holds `offset`.
    fn enclosing_object(&self, offset: u32) -> Option<NamedReceiver<'a>> {
        let class_q = enclosing_class_at(self.analysis, offset)?;
        let class = self.analysis.all_classes.get(class_q)?;
        let holds = |method: &tcl_binding::declarations::MethodDef| {
            method.body_span.start() <= offset && offset < method.body_span.end()
        };
        let side = if class.class_methods.values().any(holds) {
            MemberSide::ClassObject
        } else if class
            .methods
            .values()
            .chain(class.constructors.iter())
            .chain(class.destructor.iter())
            .any(holds)
        {
            MemberSide::Instance
        } else {
            return None;
        };
        self.object(class_q, side)
    }

    fn substituted_receiver(&self, token: Token) -> Option<NamedReceiver<'a>> {
        let inner = self.sole_substitution(token)?;
        let head = self.text(sole_token(&inner, 0)?)?;
        let words: Vec<&str> = inner.texts.iter().skip(1).map(String::as_str).collect();
        if !literal_through(&inner, words.len()) {
            return None;
        }
        let offset = token.span.start();
        if words.len() <= 1
            && self
                .registry
                .is_self_receiver_call(head, words.first().copied())
        {
            return self.enclosing_object(offset);
        }
        match self.registry.class_object_receiver(head, &words) {
            Some(ClassObjectReceiver::DefiningClass) => {
                let object = self.enclosing_object(offset)?;
                (object.side == MemberSide::Instance).then_some(NamedReceiver {
                    side: MemberSide::ClassObject,
                    ..object
                })
            }
            Some(ClassObjectReceiver::ClassOfObject { object_arg }) => {
                let object = self.receiver(sole_token(&inner, object_arg + 1)?)?;
                (object.side == MemberSide::Instance).then_some(NamedReceiver {
                    side: MemberSide::ClassObject,
                    ..object
                })
            }
            None => self.constructed_object(&inner, words.first()?),
        }
    }

    /// `[Class new …]`: a fresh instance, unless the class replaces or hides
    /// the manufacturer.
    fn constructed_object(
        &self,
        inner: &SegmentedCommand,
        manufacturer: &str,
    ) -> Option<NamedReceiver<'a>> {
        let head = sole_token(inner, 0).filter(|head| head.kind == TokenType::Esc)?;
        let class = self.command_receiver(self.text(head)?, head.span.start())?;
        let own = &class.class.qualified_name;
        let replaced =
            self.analysis
                .class_hierarchy()
                .mro_or_self(own)
                .iter()
                .filter_map(|name| self.analysis.all_classes.get(name))
                .any(|class| {
                    class.class_methods.get(manufacturer).is_some_and(|method| {
                        !method.is_self_method || &class.qualified_name == own
                    }) || class.class_unexports.contains(manufacturer)
                });
        (class.side == MemberSide::ClassObject
            && !class.internal
            && !replaced
            && class.class.class_filters.is_empty()
            && class.class.class_object_relations.is_empty()
            && !self.object_overrides(head, manufacturer)
            && !self.metaclass_answers(class.class, manufacturer)
            && self.registry.is_manufacturer_method(manufacturer))
        .then_some(NamedReceiver {
            side: MemberSide::Instance,
            ..class
        })
    }

    /// The object that `[NAME …]` returns, where the body of the procedure
    /// `NAME` only makes and returns one.
    fn procedure_result(&self, token: Token) -> Option<NamedReceiver<'a>> {
        let inner = self.sole_substitution(token)?;
        let head = sole_token(&inner, 0).filter(|head| head.kind == TokenType::Esc)?;
        let namespace = namespace_context_at(
            &self.analysis.global_scope,
            token.span.start(),
            &self.analysis.namespace_overrides,
        );
        let procedure =
            tcl_syntax::naming::command_resolution_candidates_from_namespace_keys::<&str>(
                &namespace,
                &[],
                self.text(head)?,
            )
            .iter()
            .find_map(|name| self.analysis.all_procs.get(name))?;
        self.receiver(self.returned_word(procedure.body_span)?)
    }

    /// The one word that a body of a single `return WORD` returns.
    fn returned_word(&self, body: Span) -> Option<Token> {
        let (start, end) = strip_outer_braces(self.source, body);
        let commands = segment_commands_with_offset_and_config(
            self.source.get(start..end)?,
            u32::try_from(start).ok()?,
            self.config.nested(),
        );
        let [command] = commands.as_slice() else {
            return None;
        };
        let returns = self.registry.get(command.texts.first()?)?.lowering_hook
            == Some(tcl_registry::hooks::LoweringHookId::Return);
        (returns && command.texts.len() == 2)
            .then(|| sole_token(command, 1))
            .flatten()
    }

    /// Whether the class that made `class` has its own method `word`, or a
    /// mixin or filter that may answer it.
    fn metaclass_answers(&self, class: &ClassDef, word: &str) -> bool {
        let Some(metaclass) = self.command_name(&class.metaclass, class.name_span.start()) else {
            return false;
        };
        self.analysis
            .class_hierarchy()
            .mro_or_self(&metaclass)
            .iter()
            .filter_map(|name| self.analysis.all_classes.get(name))
            .any(|class| {
                class.methods.contains_key(word)
                    || !class.mixins.is_empty()
                    || !class.filters.is_empty()
            })
    }

    fn sole_substitution(&self, token: Token) -> Option<SegmentedCommand> {
        if token.kind != TokenType::Cmd {
            return None;
        }
        let regions = tcl_ide_model::executable_regions::command_substitution_regions(
            self.source,
            self.config,
            token,
        );
        let [(start, end)] = regions.as_slice() else {
            return None;
        };
        let commands = segment_commands_with_offset_and_config(
            self.source.get(*start..*end)?,
            u32::try_from(*start).ok()?,
            self.config.nested(),
        );
        <[SegmentedCommand; 1]>::try_from(commands)
            .ok()
            .map(|[command]| command)
    }

    /// The declaration `name` reaches on `target`.
    fn provider(
        &self,
        target: &NamedReceiver<'a>,
        name: &str,
    ) -> Option<(
        &'a ClassDef,
        &'a MethodDef,
        &'a tcl_binding::declarations::OriginalSourceMethodMetadata,
    )> {
        let hierarchy = self.analysis.class_hierarchy();
        let (class, method) = hierarchy.dispatch_provider(
            &target.class.qualified_name,
            name,
            !target.internal,
            target.side,
        )?;
        let class = self.analysis.all_classes.get(class)?;
        let shared = target.side == MemberSide::Instance
            && class_method_of_instances(class, name)
                .is_some_and(|shared| shared.name_span == method.name_span);
        let side = if shared {
            MemberSide::ClassObject
        } else {
            target.side
        };
        let declared = |matches: &dyn Fn(&MethodDef) -> bool| {
            class
                .original_members
                .declarations()
                .find(|declaration| declaration.side() == side && matches(declaration.metadata()))
        };
        if let Some(declaration) =
            declared(&|declaration| declaration.name_span == method.name_span)
        {
            return Some((class, declaration.metadata(), declaration));
        }
        // `renamemethod old new` moves the body of `old` to a new name word.
        let table = match side {
            MemberSide::Instance => &class.methods,
            MemberSide::ClassObject => &class.class_methods,
        };
        let moved = table.get(name)?;
        let declaration = declared(&|declaration| {
            !moved.body_span.is_empty() && declaration.body_span == moved.body_span
        })?;
        Some((class, moved, declaration))
    }

    fn callback_methods(&self, command: &SegmentedCommand) -> Vec<RetainedReceiverMethod<'a>> {
        self.callback_prefixes(command)
            .iter()
            .filter_map(|(prefix, receiver)| self.method_at_word(prefix, *receiver))
            .collect()
    }

    /// The commands that write a callback of `command`, each with the index of
    /// its receiver word.
    fn callback_prefixes(&self, command: &SegmentedCommand) -> Vec<(SegmentedCommand, usize)> {
        let Some(head) = command.texts.first() else {
            return Vec::new();
        };
        if self
            .command_name(head, command.span.start())
            .is_some_and(|name| self.analysis.all_procs.contains_key(&name))
        {
            return Vec::new();
        }
        let words: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
        let slots = self.script_slots(head, &words);
        if slots.is_empty() {
            return self
                .concatenated_script_slot(head, &words)
                .map(|slot| (command.clone(), slot + 1))
                .into_iter()
                .collect();
        }
        let open_ended: Vec<usize> = self
            .registry
            .command_prefixes(head, &words)
            .into_iter()
            .filter(|(_, appended)| *appended == AppendedArity::Unknown)
            .map(|(slot, _)| slot)
            .collect();
        slots
            .into_iter()
            .filter_map(|slot| {
                let token = sole_token(command, slot + 1)?;
                // `tailcall my m`: the following words belong to the prefix.
                if token.kind != TokenType::Cmd && open_ended.contains(&slot) {
                    return Some((command.clone(), slot + 1));
                }
                self.built_prefix(token).map(|builder| (builder, 1))
            })
            .collect()
    }

    fn script_slots(&self, head: &str, words: &[&str]) -> Vec<usize> {
        let mut slots = self
            .registry
            .arg_indices_for_role(head, words, ArgRole::Body);
        slots.extend(
            self.registry
                .arg_indices_for_role(head, words, ArgRole::CommandPrefix),
        );
        slots.sort_unstable();
        slots.dedup();
        slots
    }

    /// Where a script written as several words starts (`after 10 obj m`): the
    /// first position the command would take as a script were it one word.
    fn concatenated_script_slot(&self, head: &str, words: &[&str]) -> Option<usize> {
        (0..words.len().saturating_sub(1)).find(|&first| {
            let joined = words[first..].join(" ");
            let mut one_word = words[..first].to_vec();
            one_word.push(&joined);
            self.registry
                .arg_indices_for_role(head, &one_word, ArgRole::Body)
                .contains(&first)
        })
    }

    /// The command that builds a callback value, through any prefix wrapper.
    fn built_prefix(&self, token: Token) -> Option<SegmentedCommand> {
        let mut inner = self.sole_substitution(token)?;
        loop {
            let head = inner.texts.first()?;
            let words: Vec<&str> = inner.texts.iter().skip(1).map(String::as_str).collect();
            let traits = self.registry.invocation_traits(head, &words, None);
            if traits.contains(Traits::BUILDS_COMMAND_PREFIX) {
                return Some(inner);
            }
            if !traits.contains(Traits::WRAPS_COMMAND_PREFIX) {
                return None;
            }
            let [slot] = self.script_slots(head, &words)[..] else {
                return None;
            };
            inner = self.sole_substitution(sole_token(&inner, slot + 1)?)?;
        }
    }
}

fn whole_variable(written: &str, config: LexerConfig) -> Option<&str> {
    tcl_lexer::word_parts::whole_var_ref(written.as_bytes(), config).ok()??;
    let name = tcl_syntax::naming::var_reference_for_style(written, config.braced_var);
    (!name.is_empty()).then_some(name)
}

/// The variable `name` of the innermost scope around `offset` that has one.
fn innermost_variable<'a>(scope: &'a Scope, name: &str, offset: u32) -> Option<&'a VarDef> {
    scope
        .children
        .iter()
        .filter(|child| {
            child
                .body_span
                .is_some_and(|span| span.start() <= offset && offset <= span.end())
        })
        .find_map(|child| innermost_variable(child, name, offset))
        .or_else(|| scope.variables.get(name))
}
