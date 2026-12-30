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

//! Candidates for a word of a call or a class definition, read as written.
//!
//! The command around the cursor is found in the text, so a definition whose
//! words are still incomplete has candidates too.

use std::collections::BTreeSet;

use super::methods::{class_command_makers, dispatched_method_items};
use super::scoped_environments::grammar_member_completions;
use super::{CompletionItem, CompletionKind};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::original_context::CurrentSourceContext;
use tcl_ide_names::method_receivers::{canonicalise_class, enclosing_class_at};
use tcl_ide_names::receiver_identity::{dispatch_at_command, workspace_dispatch_at_command};
use tcl_ide_names::written_call::{WrittenCall, WrittenPlace, WrittenScript};
use tcl_ide_workspace::workspace_index::{MethodAccess, WorkspaceIndex};
use tcl_lexer::LexerConfig;
use tcl_model::class_members::MemberSide;
use tcl_registry::MethodDispatchKind;
use tcl_registry::definer::{
    DefinitionBodyGrammar, MemberEffect, MemberKind, MethodReach, RelationSlot, SlotOp,
};
use tcl_registry::facts::FactView;
use tcl_registry::native_tcloo_info::{INFO_OBJECT_ISA_CATEGORIES, takes_object_category};
use tcl_source::segment::SegmentedCommand;

struct Query<'a> {
    source: &'a str,
    cursor: u32,
    analysis: &'a AnalysisResult,
    registry: FactView<'a>,
    config: LexerConfig,
    workspace: Option<&'a WorkspaceIndex>,
}

pub(super) fn items(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
    current: &CurrentSourceContext<'_>,
    workspace: Option<&WorkspaceIndex>,
    partial: &str,
) -> Option<Vec<CompletionItem>> {
    let query = Query {
        source,
        cursor,
        analysis,
        registry: current.registry(),
        config: current.config(),
        workspace,
    };
    let script = WrittenScript {
        source,
        registry: query.registry,
        config: query.config,
    };
    let place = script.place_at(cursor)?;
    let mut items = match (member_place(&place), place) {
        // Tcl runs such a body as a script, so its commands are offered too.
        (Some(grammar), _) if grammar.profile.has_native_definition_workers() => return None,
        (Some(grammar), _) => member_items(grammar, current, partial),
        (None, WrittenPlace::Call(call)) if call.word > 0 => query.word(&call, partial)?,
        _ => return None,
    };
    items.retain(|item| item.label.starts_with(partial) || item.insert_text.starts_with(partial));
    (!items.is_empty()).then_some(items)
}

/// Add the member words of the class body around the cursor to the commands
/// that `items` lists. A member hides the command of its name.
pub(super) fn extend_with_members(
    items: &mut Vec<CompletionItem>,
    source: &str,
    cursor: u32,
    current: &CurrentSourceContext<'_>,
    partial: &str,
) {
    let script = WrittenScript {
        source,
        registry: current.registry(),
        config: current.config(),
    };
    let Some(grammar) = script
        .place_at(cursor)
        .and_then(|place| member_place(&place))
    else {
        return;
    };
    let members = member_items(grammar, current, partial);
    items.retain(|item| members.iter().all(|member| member.label != item.label));
    items.extend(members);
}

/// The grammar whose member words fit at `place`.
fn member_place(place: &WrittenPlace) -> Option<&'static DefinitionBodyGrammar> {
    match place {
        WrittenPlace::Member(grammar) => Some(*grammar),
        WrittenPlace::Call(call) if call.word == 0 => call.grammar,
        WrittenPlace::Call(_) => None,
    }
}

fn member_items(
    grammar: &'static DefinitionBodyGrammar,
    current: &CurrentSourceContext<'_>,
    partial: &str,
) -> Vec<CompletionItem> {
    grammar_member_completions(
        grammar,
        partial,
        current.registry(),
        current.config(),
        current.context().context(),
    )
}

impl Query<'_> {
    fn word(&self, call: &WrittenCall, partial: &str) -> Option<Vec<CompletionItem>> {
        let command = &call.command;
        if let Some(grammar) = call.grammar {
            return self
                .member_word(grammar, command, 0, call.word, partial)
                .or_else(|| self.unfinished_class_methods(grammar, call));
        }
        let head = command.name();
        if let Some(grammar) = self.registry.get(head).and_then(|spec| {
            self.registry
                .member_definition_grammar(head)
                .and(spec.definition_body)
        }) && call.word >= 3
        {
            return self.member_word(grammar, command, 2, call.word, partial);
        }
        if self.registry.method_dispatch_keyword(head) == Some(MethodDispatchKind::NextChain) {
            let names_class = self.registry.get(head)?.arity.min > 0 && call.word == 1;
            return Some(if names_class {
                self.class_items(&self.ancestors())
            } else {
                Vec::new()
            });
        }
        let asks_isa = call.word == 3
            && takes_object_category(
                self.registry.get(head)?,
                command.texts.get(1)?,
                command.texts.get(2)?,
            );
        if asks_isa {
            return Some(
                INFO_OBJECT_ISA_CATEGORIES
                    .iter()
                    .map(|(name, _)| plain_item(name, "category"))
                    .collect(),
            );
        }
        (call.word == 1).then(|| self.methods(command)).flatten()
    }

    /// The methods that the head of `command` answers.
    fn methods(&self, command: &SegmentedCommand) -> Option<Vec<CompletionItem>> {
        if let Some(target) = dispatch_at_command(self.analysis, self.source, command) {
            let reach = if target.internal {
                MethodReach::SelfDispatch
            } else {
                MethodReach::ObjectCommand
            };
            let name = &target.class.qualified_name;
            return Some(dispatched_method_items(
                self.analysis,
                name,
                target.side,
                reach,
            ))
            .filter(|items| !items.is_empty());
        }
        let index = self.workspace?;
        let known = index.commands(self.registry);
        let (class, side) =
            workspace_dispatch_at_command(self.analysis, self.source, command, &known)?;
        let mut items: Vec<CompletionItem> = index
            .class_linearisation(&class)
            .iter()
            .flat_map(|class| index.class_records(class))
            .flat_map(|record| &record.methods)
            .map(|method| method.name.as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|method| {
                let access = MethodAccess::External;
                !match side {
                    MemberSide::Instance => index.method_dispatch_chain(&class, method, access),
                    MemberSide::ClassObject => {
                        index.class_method_dispatch_chain(&class, method, access)
                    }
                }
                .is_empty()
            })
            .filter_map(|method| self.item(method, &format!("method — {class}")))
            .collect();
        match side {
            MemberSide::Instance => items.push(plain_item("destroy", "method")),
            MemberSide::ClassObject => items.extend(
                class_command_makers("oo::class")
                    .into_iter()
                    .map(|name| plain_item(name, "method")),
            ),
        }
        Some(items)
    }

    /// A word of the member that starts at word `at` of `command`.
    fn member_word(
        &self,
        grammar: &'static DefinitionBodyGrammar,
        command: &SegmentedCommand,
        at: usize,
        word: usize,
        partial: &str,
    ) -> Option<Vec<CompletionItem>> {
        let member = grammar.member(command.texts.get(at)?)?;
        let place = word.checked_sub(at + 1)?;
        if member.kind == MemberKind::Wrapper {
            return self.member_word(grammar, command, at + 1, word, partial);
        }
        if place == 0 && partial.starts_with('-') && member.slot.is_some() {
            let version = self
                .analysis
                .resolved_profile()?
                .effective_tcl_version(None)
                .unwrap_or(tcl_dialect::TclVersion::V9_0);
            return Some(
                SlotOp::words(version)
                    .map(|word| plain_item(word, "slot operation"))
                    .collect(),
            );
        }
        match member.effect {
            MemberEffect::Relation {
                slot: RelationSlot::Superclass | RelationSlot::Mixin,
            } => {
                let own = self.defined_class(command, at);
                let names = self
                    .analysis
                    .all_classes
                    .keys()
                    .cloned()
                    .chain(
                        self.workspace
                            .into_iter()
                            .flat_map(WorkspaceIndex::all_class_qnames),
                    )
                    .filter(|name| own.as_deref() != Some(name.as_str()))
                    .collect();
                Some(self.class_items(&names))
            }
            MemberEffect::Relation {
                slot: RelationSlot::Filter,
            }
            | MemberEffect::Visibility => self.member_names(command, at),
            MemberEffect::Retraction if place == 0 => self.member_names(command, at),
            _ => None,
        }
    }

    /// Every method the class under definition has, for a word that names one.
    fn member_names(&self, command: &SegmentedCommand, at: usize) -> Option<Vec<CompletionItem>> {
        let class = self.defined_class(command, at)?;
        let items = dispatched_method_items(
            self.analysis,
            &class,
            MemberSide::Instance,
            MethodReach::SelfDispatch,
        );
        (!items.is_empty()).then_some(items)
    }

    /// The methods for a member word that names one, in a class that the
    /// analysis leaves out because the unfinished command fails.
    fn unfinished_class_methods(
        &self,
        grammar: &'static DefinitionBodyGrammar,
        call: &WrittenCall,
    ) -> Option<Vec<CompletionItem>> {
        let names_method = matches!(
            grammar.member(call.command.name())?.effect,
            MemberEffect::Visibility
                | MemberEffect::Retraction
                | MemberEffect::Relation {
                    slot: RelationSlot::Filter
                }
        );
        if !names_method {
            return None;
        }
        let mut items = Vec::new();
        for command in &call.earlier {
            let Some(member) = grammar.member(command.name()) else {
                continue;
            };
            match member.effect {
                MemberEffect::Callable {
                    name_slot: Some(slot),
                    ..
                }
                | MemberEffect::Forward {
                    name_slot: slot, ..
                } => items.extend(
                    command
                        .args()
                        .get(usize::from(slot))
                        .and_then(|name| self.item(name, "method")),
                ),
                MemberEffect::Relation {
                    slot: RelationSlot::Superclass | RelationSlot::Mixin,
                } => {
                    for class in command
                        .args()
                        .iter()
                        .filter_map(|name| canonicalise_class(self.analysis, self.cursor, name))
                    {
                        items.extend(dispatched_method_items(
                            self.analysis,
                            &class,
                            MemberSide::Instance,
                            MethodReach::SelfDispatch,
                        ));
                    }
                }
                _ => {}
            }
        }
        items.sort_by(|a, b| a.label.cmp(&b.label));
        items.dedup_by(|a, b| a.label == b.label);
        Some(items)
    }

    /// The class whose definition holds the cursor.
    fn defined_class(&self, command: &SegmentedCommand, at: usize) -> Option<String> {
        if at == 0 {
            return enclosing_class_at(self.analysis, self.cursor).map(str::to_owned);
        }
        let name = tcl_syntax::naming::qualify(&self.namespace(), command.texts.get(1)?);
        self.analysis
            .all_classes
            .contains_key(&name)
            .then_some(name)
    }

    fn ancestors(&self) -> BTreeSet<String> {
        let own = enclosing_class_at(self.analysis, self.cursor);
        own.map_or_default(|own| {
            self.analysis
                .class_hierarchy()
                .mro_or_self(own)
                .into_iter()
                .filter(|name| name != own)
                .collect()
        })
    }

    fn namespace(&self) -> String {
        tcl_ide_names::call_resolution::namespace_context_at(
            &self.analysis.global_scope,
            self.cursor,
            &self.analysis.namespace_overrides,
        )
    }

    /// Classes by the shortest name that reaches them from the cursor.
    fn class_items(&self, names: &BTreeSet<String>) -> Vec<CompletionItem> {
        let namespace = self.namespace();
        names
            .iter()
            .filter_map(|name| {
                let (holder, tail) = tcl_syntax::naming::key_holder_and_tail(name);
                let written = if holder.is_empty() || holder == "::" || holder == namespace {
                    tail
                } else {
                    name
                };
                self.item(written, "class")
            })
            .collect()
    }

    fn item(&self, name: &str, detail: &str) -> Option<CompletionItem> {
        Some(CompletionItem {
            insert_text: tcl_syntax::word_rules::lexical_unicode_source_word(name, self.config)?,
            ..plain_item(name, detail)
        })
    }
}

fn plain_item(name: &str, detail: &str) -> CompletionItem {
    CompletionItem {
        label: name.to_owned(),
        insert_text: name.to_owned(),
        kind: CompletionKind::Function,
        detail: Some(detail.to_owned()),
        ..CompletionItem::default()
    }
}
