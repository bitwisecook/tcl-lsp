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

//! The words of a `TclOO` program that no class of the document declares as
//! a method, or that name a member in another way than by a call: `C new`,
//! `$o destroy`, `my varname`, `self object`, `$o configure -size`,
//! `deletemethod old`, `renamemethod old new` and `classvariable count`.

use std::fmt::Write as _;

use tcl_compiler::analyser::class_hierarchy::{CONSTRUCTOR_MEMBER, class_member_def};
use tcl_compiler::analyser::types::RenamedMember;
use tcl_compiler::analyser::{Analyser, AnalysisResult, MemberSide, MethodDef};
use tcl_lexer::Span;
use tcl_registry::definer::{BuiltinMethodReceiver, MemberVisibility, TCLOO_GRAMMAR};
use tcl_registry::{ArgValue, CommandRegistry, MethodDispatchKind, Traits};

use crate::definition as def;
use crate::definition::MethodBucket;
use crate::definition_words::DefinitionPosition;
use crate::oo_dispatch::{CallSite, OoFrame, called_member};

/// The member of a class that a word names without being a call of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamedMember {
    /// What `C new` and `C create NAME` run.
    Constructor {
        /// The class that has the constructor.
        class: String,
    },
    /// The option of a generated accessor: `$o configure -size`.
    Property {
        /// The class that declares the property.
        class: String,
        /// The name, without the `-` of the option.
        name: String,
    },
    /// The method that `deletemethod m` or `renamemethod m n` takes away.
    Retracted {
        /// The class that the statement changes.
        class: String,
        /// The side of the class that has the method.
        side: MemberSide,
        /// The name of the method.
        name: String,
    },
}

impl NamedMember {
    /// The class that has the member.
    #[must_use]
    pub fn class(&self) -> &str {
        match self {
            Self::Constructor { class }
            | Self::Property { class, .. }
            | Self::Retracted { class, .. } => class,
        }
    }

    /// Where the document of `analysis` declares the member.
    #[must_use]
    pub fn declared_in(&self, analysis: &AnalysisResult) -> Option<Span> {
        let class = analysis.all_classes.get(self.class())?;
        match self {
            Self::Constructor { .. } => {
                class_member_def(class, CONSTRUCTOR_MEMBER).map(constructor_span)
            }
            Self::Property { name, .. } => class.properties.get(name).map(|found| found.name_span),
            Self::Retracted { side, name, .. } => {
                let methods = match side {
                    MemberSide::Instance => &class.methods,
                    MemberSide::ClassObject => &class.class_methods,
                };
                methods.get(name).map(|method| method.name_span)
            }
        }
    }

    /// The member that the word at the cursor names. `None` when a class that
    /// `analysis` does not know could have a nearer one.
    #[must_use]
    pub fn at(source: &str, line: u32, character: u32, analysis: &AnalysisResult) -> Option<Self> {
        let at = position(source, line, character, analysis);
        constructor_called(at)
            .or_else(|| property_named(at))
            .or_else(|| retracted(at))
    }
}

/// The keyword of a constructor, or its body where the keyword is not known.
fn constructor_span(constructor: &MethodDef) -> Span {
    if constructor.name_span.is_empty() {
        constructor.body_span
    } else {
        constructor.name_span
    }
}

fn position<'a>(
    source: &'a str,
    line: u32,
    character: u32,
    analysis: &'a AnalysisResult,
) -> DefinitionPosition<'a> {
    let index = tcl_lexer::LineIndex::new(source);
    let profile = crate::profile_for_dialect(&analysis.dialect);
    DefinitionPosition {
        source,
        line,
        character,
        offset: def::byte_offset_at(&index, source, line, character),
        analysis,
        registry: crate::registry_for_dialect_profile(profile),
        profile,
    }
}

/// Whether the document knows every class before `provider` in the order in
/// which an object of `class` looks for a member.
fn nothing_nearer(analysis: &AnalysisResult, class: &str, provider: &str) -> bool {
    analysis
        .class_hierarchy()
        .mro_or_self(class)
        .iter()
        .take_while(|ancestor| *ancestor != provider)
        .all(|ancestor| analysis.all_classes.contains_key(ancestor))
}

fn constructor_called(at: DefinitionPosition<'_>) -> Option<NamedMember> {
    let config = tcl_lexer::LexerConfig::for_profile(Some(at.profile));
    let (receiver, method, is_dollar) =
        def::instance_method_at_cursor(at.source, at.line, at.character, config)?;
    let head = if is_dollar {
        format!("${receiver}")
    } else {
        receiver.clone()
    };
    let site = CallSite {
        source: at.source,
        line: at.line,
        character: at.character,
        offset: at.offset,
    };
    let member = called_member(at.analysis, &head, std::slice::from_ref(&method), site)?;
    let provider = member.provider?;
    if !member.def.is_declared_by_keyword(&member.def.kind)
        || def::object_masks_external_dispatch(at.analysis, at.source, at.line, at.character)
    {
        return None;
    }
    let class = def::class_object_receiver_class(at.analysis, &head, at.offset).or_else(|| {
        def::receiver_class_and_bucket_at(at.analysis, &receiver, is_dollar, at.offset)
            .map(|(class, _)| class.clone())
    });
    let class = class.as_deref().unwrap_or(provider);
    nothing_nearer(at.analysis, class, provider).then(|| NamedMember::Constructor {
        class: provider.to_owned(),
    })
}

/// The class whose generated accessor the command at the cursor calls, when
/// the cursor is where that takes an option.
pub(crate) fn accessor_option_class(at: DefinitionPosition<'_>) -> Option<&str> {
    let (head, args, argument) = crate::signature_help::command_context_with_args(
        at.source,
        at.line,
        at.character,
        at.profile,
        at.registry,
    )?;
    // `configure -a 1 -b 2`: an option stands at every odd argument.
    if argument % 2 == 0 {
        return None;
    }
    let class = if def::is_self_dispatch_keyword(&head) {
        def::enclosing_class_at(at.analysis, at.offset)?
    } else {
        let (receiver, is_dollar) = crate::completion::dispatch_receiver_of(&head, at.profile)?;
        def::receiver_instance_class_at(at.analysis, &receiver, is_dollar, at.offset)?
    };
    at.analysis
        .class_hierarchy()
        .property_accessor_methods(Some(at.registry), class)
        .contains(&args.first()?.as_str())
        .then_some(class)
}

fn property_named(at: DefinitionPosition<'_>) -> Option<NamedMember> {
    let (word, _, _) = crate::hover::find_word_span_at_position(at.source, at.line, at.character)?;
    let name = word.strip_prefix('-')?;
    let class = accessor_option_class(at)?;
    let provider = at
        .analysis
        .class_hierarchy()
        .mro_or_self(class)
        .into_iter()
        .find(|ancestor| {
            let ancestor = at.analysis.all_classes.get(ancestor);
            ancestor.is_some_and(|class| class.properties.contains_key(name))
        })?;
    nothing_nearer(at.analysis, class, &provider).then(|| NamedMember::Property {
        class: provider,
        name: name.to_owned(),
    })
}

/// Where the document declares what the word at the cursor names, for a word
/// that is no command and no method of a call.
pub(crate) fn named_word_definition(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Option<Span> {
    if analysis.all_classes.is_empty() {
        return None;
    }
    let at = position(source, line, character, analysis);
    match NamedMember::at(source, line, character, analysis) {
        Some(member @ NamedMember::Retracted { .. }) => {
            renamed_method(at, &member).or_else(|| declared_before(at, &member))
        }
        Some(member) => member.declared_in(analysis),
        None => class_variable(at),
    }
}

/// `m` in `deletemethod m`, or in `renamemethod m n`.
fn retracted(at: DefinitionPosition<'_>) -> Option<NamedMember> {
    let (name, _, _) = crate::hover::find_word_span_at_position(at.source, at.line, at.character)?;
    let (class, bucket) = at.retracted_member(&name)?;
    let side = match bucket {
        MethodBucket::Instance => MemberSide::Instance,
        MethodBucket::Class => MemberSide::ClassObject,
    };
    Some(NamedMember::Retracted { class, side, name })
}

/// Where the document declares `member` before the statement at the cursor
/// takes it away: where it is declared without that word.
fn declared_before(at: DefinitionPosition<'_>, member: &NamedMember) -> Option<Span> {
    let NamedMember::Retracted { name, .. } = member else {
        return None;
    };
    let cursor = at.offset as usize;
    let start = (cursor.saturating_sub(name.len())..=cursor)
        .find(|&start| (at.source.get(start..)).is_some_and(|text| text.starts_with(name)))?;
    let mut without = at.source.to_owned();
    without.replace_range(start..start + name.len(), &" ".repeat(name.len()));
    loop {
        let mut analyser = Analyser::new().structure_only();
        let declared = member.declared_in(&analyser.analyse(&without, at.profile.name))?;
        if declared.start() < at.offset {
            return Some(declared);
        }
        // A later statement declares it again.
        let other = if name.starts_with('_') { "x" } else { "_" };
        let again = declared.start() as usize..declared.end() as usize;
        if without.get(again.clone()) != Some(name.as_str()) {
            return None;
        }
        without.replace_range(again, &other.repeat(name.len()));
    }
}

/// The declaration of `old` in `renamemethod old new`.
fn renamed_method(at: DefinitionPosition<'_>, member: &NamedMember) -> Option<Span> {
    let NamedMember::Retracted { class, side, name } = member else {
        return None;
    };
    let (side, name) = (*side, name.as_str());
    let class = at.analysis.all_classes.get(class)?;
    let methods = match side {
        MemberSide::Instance => &class.methods,
        MemberSide::ClassObject => &class.class_methods,
    };
    let moves: Vec<&RenamedMember> = class
        .renamed_members
        .iter()
        .filter(|moved| moved.side == side)
        .collect();
    let mut here = moves
        .iter()
        .position(|moved| moved.source == name && moved.destination_span.start() > at.offset)?;
    // It had come by that name through a `renamemethod` before this one.
    if let Some(earlier) = moves[..here].iter().rev().find(|m| m.destination == name) {
        return Some(earlier.destination_span);
    }
    while let Some(next) = moves[here + 1..]
        .iter()
        .position(|moved| moved.source == moves[here].destination)
    {
        here += next + 1;
    }
    let body = methods.get(&moves[here].destination)?.body_span;
    crate::expr_context::command_word_spans_at(at.source, body.start() as usize)?
        .into_iter()
        .rfind(|&(start, end)| at.source.get(start..end) == Some(name))
        .and_then(|(start, end)| {
            Some(Span::new(
                u32::try_from(start).ok()?,
                u32::try_from(end).ok()?,
            ))
        })
}

/// The variable of the class that `classvariable` at the cursor links to.
fn class_variable(at: DefinitionPosition<'_>) -> Option<Span> {
    let (head, _, _) = crate::signature_help::command_context_with_args(
        at.source,
        at.line,
        at.character,
        at.profile,
        at.registry,
    )?;
    let links = Traits::CREATES_SCOPE_ALIAS | Traits::TCLOO_REQUIRES_METHOD_FRAME;
    if !at.registry.get(&head)?.traits.contains(links)
        || !OoFrame::at(at.analysis, at.offset).admits(at.registry, &head)
    {
        return None;
    }
    let (name, _, _) = crate::hover::find_word_span_at_position(at.source, at.line, at.character)?;
    def::lookup_var_read_at(
        &at.analysis.global_scope,
        at.source,
        at.profile,
        at.offset,
        &name,
        at.analysis.ns_var_global_fallback(),
    )
    .map(|variable| variable.definition_span)
}

/// Hover for the word `method` after `head`, when it is one of the methods
/// that every object has, or a word of `self`.
pub(crate) fn object_word_hover(
    at: DefinitionPosition<'_>,
    (receiver, method, is_dollar): (&str, &str, bool),
) -> Option<String> {
    let query = Some(at.profile.surface_query());
    let kind = def::method_dispatch_keyword_in(at.profile, receiver);
    if kind.is_some() && !OoFrame::at(at.analysis, at.offset).admits(at.registry, receiver) {
        return None;
    }
    match kind {
        Some(MethodDispatchKind::SelfDispatch) => {
            let spec = at.registry.get(receiver)?;
            if let Some(sub) = spec.resolve_subcommand_for_dialect(method, query) {
                return Some(crate::hover::subcommand_text(
                    at.registry,
                    spec,
                    receiver,
                    sub,
                ));
            }
            return builtin_method_hover(at.registry, method, true);
        }
        Some(MethodDispatchKind::Introspection) => {
            let values = at.registry.get(receiver)?.arg_values_at(0);
            let value = keyword_value(values, method)?;
            return Some(format!(
                "**`{receiver} {}`** — subcommand\n\n{}\n",
                value.value, value.detail
            ));
        }
        Some(MethodDispatchKind::NextChain) => return None,
        None => {}
    }
    let is_value = is_dollar || receiver.starts_with('[');
    // Before the call, which may be what ends the object.
    let called_at = (at.source.get(..at.offset as usize))
        .and_then(|before| u32::try_from(before.rfind(receiver)?).ok())
        .unwrap_or(at.offset);
    let class = def::receiver_class_and_bucket_at(at.analysis, receiver, is_dollar, called_at);
    match class {
        Some((class, _)) => {
            let grammar = at.analysis.class_definer_grammar(at.registry, class)?;
            if grammar.family != TCLOO_GRAMMAR.family {
                return None;
            }
        }
        None if !is_value => return None,
        None => {}
    }
    builtin_method_hover(at.registry, method, false)
}

/// The value of a fixed set that `word` is, or is the start of.
fn keyword_value<'a>(values: &'a [ArgValue], word: &str) -> Option<&'a ArgValue> {
    let mut found = values.iter().filter(|value| value.value.starts_with(word));
    let first = found.next()?;
    if first.value == word || found.next().is_none() {
        return Some(first);
    }
    values.iter().find(|value| value.value == word)
}

fn builtin_method_hover(
    registry: &CommandRegistry,
    method: &str,
    through_my: bool,
) -> Option<String> {
    let builtin = TCLOO_GRAMMAR
        .builtin_object_methods
        .iter()
        .find(|builtin| {
            builtin.name == method
                && builtin.receiver == BuiltinMethodReceiver::AnyObject
                && (through_my || builtin.visibility == MemberVisibility::Exported)
        })?;
    let mut out = format!("**`{method}`** — method of every object\n");
    match registry.object_command_method(method) {
        Some(sub) => {
            let _ = write!(out, "\n{}\n\n```tcl\n{}\n```\n", sub.detail, sub.synopsis);
        }
        // Only `TclOO` has it, so a dialect without that has none.
        None if !through_my => return None,
        None => {
            let _ = write!(out, "\n{}\n", builtin.detail);
        }
    }
    Some(out)
}
