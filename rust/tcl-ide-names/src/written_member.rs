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

//! The class member that a word names: in a class definition (`export m`,
//! `renamemethod m n`, `forward f my m`), after an object (`configure -p`), or
//! after `classvariable`.

use tcl_binding::declarations::ClassDef;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::dispatch_regions::strip_outer_braces;
use tcl_lexer::Span;
use tcl_model::class_members::MemberSide;
use tcl_registry::definer::{
    DefinitionBodyGrammar, MemberEffect, MemberKind, MemberReceiver, MemberSpec, RelationSlot,
};
use tcl_registry::{ArgRole, MethodDispatchKind, Traits};
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

use crate::method_receivers::enclosing_class_at;
use crate::receiver_identity::dispatch_at_command;
use crate::written_call::{WrittenCall, WrittenPlace, WrittenScript};

/// What a word names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenMember {
    /// The declaration at this name.
    Declared(Span),
    /// A method of a class whose declaration this document does not have.
    Method {
        class: String,
        name: String,
        side: MemberSide,
    },
}

struct Reader<'a> {
    script: WrittenScript<'a>,
    analysis: &'a AnalysisResult,
}

/// A member command of a class definition, without its wrapper words.
struct Member {
    spec: &'static MemberSpec,
    command: SegmentedCommand,
    /// The word that holds the member's keyword.
    at: usize,
    side: MemberSide,
}

/// The class member that the word at `cursor` names.
#[must_use]
pub fn written_member_at(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<WrittenMember> {
    let script = WrittenScript {
        source,
        registry: analysis.resolved_registry()?,
        config: analysis.body_lexer_config?,
    };
    let WrittenPlace::Call(call) = script.place_at(cursor)? else {
        return None;
    };
    let reader = Reader { script, analysis };
    let written = call.command.texts.get(call.word)?.clone();
    if tcl_syntax::naming::is_dynamic_word(&written) {
        return None;
    }
    reader.definition_word(&call, &written, cursor).or_else(|| {
        call.grammar
            .is_none()
            .then(|| reader.call_word(&call, &written, cursor))
            .flatten()
    })
}

fn member(
    grammar: &'static DefinitionBodyGrammar,
    command: SegmentedCommand,
    mut at: usize,
) -> Option<Member> {
    let mut side = MemberSide::Instance;
    loop {
        let spec = grammar.member(command.texts.get(at)?)?;
        if spec.kind != MemberKind::Wrapper {
            return Some(Member {
                spec,
                command,
                at,
                side,
            });
        }
        if spec.wrapper_shift.and_then(|shift| shift.receiver) == Some(MemberReceiver::TypeObject) {
            side = MemberSide::ClassObject;
        }
        at += 1;
    }
}

impl<'a> Reader<'a> {
    /// A word of a class definition, or of `oo::define CLASS member …`.
    fn definition_word(
        &self,
        call: &WrittenCall,
        written: &str,
        cursor: u32,
    ) -> Option<WrittenMember> {
        let (grammar, at, class) = if let Some(grammar) = call.grammar {
            (
                grammar,
                0,
                enclosing_class_at(self.analysis, cursor)?.to_owned(),
            )
        } else {
            let head = call.command.name();
            self.script.registry.member_definition_grammar(head)?;
            let grammar = self.script.registry.get(head)?.definition_body?;
            let class = crate::method_receivers::canonicalise_class(
                self.analysis,
                cursor,
                call.command.texts.get(1)?,
            )?;
            (grammar, 2, class)
        };
        let member = member(grammar, call.command.clone(), at)?;
        let place = call.word.checked_sub(member.at + 1)?;
        let names_method = match member.spec.effect {
            MemberEffect::Visibility
            | MemberEffect::Relation {
                slot: RelationSlot::Filter,
            } => !written.starts_with('-'),
            MemberEffect::Retraction => {
                let count = member.command.texts.len() - member.at - 1;
                member
                    .spec
                    .retraction?
                    .argument_indices(count)
                    .0
                    .contains(&place)
            }
            MemberEffect::Forward { prefix_slot, .. } => {
                let prefix = usize::from(prefix_slot);
                let head = member.command.texts.get(member.at + 1 + prefix)?;
                place == prefix + 1
                    && self.script.registry.method_dispatch_keyword(head)
                        == Some(MethodDispatchKind::SelfDispatch)
            }
            _ => false,
        };
        names_method
            .then(|| self.method(&class, written, member.side))
            .flatten()
    }

    fn call_word(&self, call: &WrittenCall, written: &str, cursor: u32) -> Option<WrittenMember> {
        let command = &call.command;
        if let Some(target) = dispatch_at_command(self.analysis, self.script.source, command) {
            let class = &target.class.qualified_name;
            if call.word == 1 {
                let answers = |external| {
                    self.analysis
                        .class_hierarchy()
                        .dispatch_provider(class, written, external, target.side)
                        .is_some()
                };
                // An unexported method does not answer this caller.
                let hidden = !target.internal && !answers(true) && answers(false);
                return (!hidden)
                    .then(|| self.method(class, written, target.side))
                    .flatten();
            }
            let accessor = self.analysis.class_hierarchy().is_property_accessor(
                Some(self.script.registry),
                class,
                command.texts.get(1)?,
            );
            return (accessor && call.word.is_multiple_of(2))
                .then(|| self.property(class, written.strip_prefix('-')?))
                .flatten();
        }
        let words: Vec<&str> = command.args().iter().map(String::as_str).collect();
        let registry = self.script.registry;
        let links = registry
            .call_traits(command.name(), &words)
            .contains(Traits::CREATES_SCOPE_ALIAS | Traits::TCLOO_METHOD_CONTEXT)
            && registry
                .arg_indices_for_role(command.name(), &words, ArgRole::VarWrite)
                .contains(&call.word.checked_sub(1)?);
        links
            .then(|| self.class_variable(enclosing_class_at(self.analysis, cursor)?, written))
            .flatten()
    }

    fn method(&self, class: &str, name: &str, side: MemberSide) -> Option<WrittenMember> {
        let hierarchy = self.analysis.class_hierarchy();
        let ancestors = hierarchy.mro_or_self(class);
        let declared = ancestors.iter().find_map(|owner| {
            let (_, method) = hierarchy.declared_member(owner, name, side)?;
            (owner == class || !method.is_self_method).then_some(method.name_span)
        });
        // `renamemethod` and `deletemethod` take the name out of the class.
        let span = declared.or_else(|| self.written_method(class, name, side));
        if let Some(span) = span {
            return Some(WrittenMember::Declared(span));
        }
        self.analysis
            .all_classes
            .contains_key(class)
            .then(|| WrittenMember::Method {
                class: class.to_owned(),
                name: name.to_owned(),
                side,
            })
    }

    fn property(&self, class: &str, name: &str) -> Option<WrittenMember> {
        let ancestors = self.analysis.class_hierarchy().mro_or_self(class);
        ancestors
            .iter()
            .filter_map(|owner| self.class(owner)?.properties.get(name))
            .map(|property| WrittenMember::Declared(property.name_span))
            .next()
    }

    fn class(&self, name: &str) -> Option<&'a ClassDef> {
        self.analysis.all_classes.get(name)
    }

    /// The member commands in the body of `class`.
    fn members(&self, class: &str) -> Vec<Member> {
        let Some((class, start, body)) = self.class(class).and_then(|class| {
            let (start, end) = strip_outer_braces(self.script.source, class.body_span);
            Some((class, start, self.script.source.get(start..end)?))
        }) else {
            return Vec::new();
        };
        let Some(grammar) = self
            .script
            .registry
            .get(&class.metaclass)
            .and_then(|spec| spec.definition_body)
            .or_else(tcl_registry::definer::tcloo_grammar)
        else {
            return Vec::new();
        };
        let Ok(start) = u32::try_from(start) else {
            return Vec::new();
        };
        self.commands(start, body)
            .filter_map(|command| member(grammar, command, 0))
            .collect()
    }

    fn commands(&self, start: u32, script: &str) -> impl Iterator<Item = SegmentedCommand> {
        segment_commands_with_offset_and_config(script, start, self.script.config.nested())
            .into_iter()
    }

    /// The last declaration of the method `name` that the body of `class` writes.
    fn written_method(&self, class: &str, name: &str, side: MemberSide) -> Option<Span> {
        self.members(class)
            .iter()
            .rev()
            .filter(|member| member.side == side)
            .find_map(|member| {
                let MemberEffect::Callable {
                    name_slot: Some(slot),
                    ..
                } = member.spec.effect
                else {
                    return None;
                };
                let word = member.at + 1 + usize::from(slot);
                (member.command.texts.get(word)? == name)
                    .then(|| member.command.argv.get(word).map(|token| token.span))
                    .flatten()
            })
    }

    /// The word that declares the class variable `name` where the class is
    /// initialised.
    fn class_variable(&self, class: &str, name: &str) -> Option<WrittenMember> {
        let registry = self.script.registry;
        self.members(class).iter().find_map(|member| {
            let MemberEffect::InitScript { body_slot, .. } = member.spec.effect else {
                return None;
            };
            let word = member.at + 1 + usize::from(body_slot);
            let (start, body) = self.script.interior(member.command.argv.get(word)?)?;
            self.commands(start, body).find_map(|command| {
                let words: Vec<&str> = command.args().iter().map(String::as_str).collect();
                let declares = registry
                    .call_traits(command.name(), &words)
                    .contains(Traits::CREATES_SCOPE_ALIAS);
                let index = registry
                    .arg_indices_for_role(command.name(), &words, ArgRole::VarWrite)
                    .into_iter()
                    .find(|&index| declares && words.get(index) == Some(&name))?;
                Some(WrittenMember::Declared(command.argv.get(index + 1)?.span))
            })
        })
    }
}
