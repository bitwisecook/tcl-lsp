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

//! The checks on the words of a class or object definition.

use tcl_registry::definer::{
    DefinitionBodyGrammar, MemberEffect, MemberKind, MemberReceiver, MemberSpec, RelationSlot,
    SlotOp, tcloo_property_fault, tcloo_variable_name_fault,
};

use super::names::{Entity, Names};
use super::{Reading, Word};

/// The class or object a definition is about.
#[derive(Clone, Copy)]
pub(super) struct Owner<'a> {
    pub(super) key: &'a str,
    /// The members change one object, or the class as an object.
    pub(super) own: bool,
}

impl Reading<'_> {
    /// Read what follows the name in `oo::class create NAME …` or
    /// `oo::define NAME …`: one script, or one member and its words.
    pub(super) fn definition(
        &mut self,
        grammar: &'static DefinitionBodyGrammar,
        owner: Owner<'_>,
        words: &[Word<'_>],
        namespace: &str,
        names: &mut Names,
    ) {
        match words {
            [] => {}
            [body] => match body.script {
                Some(script) => {
                    for command in self.commands(script, 1) {
                        let reader = self.fresh();
                        let words = reader.words(&command);
                        self.member(grammar, owner, &words, namespace, names);
                    }
                }
                None => names.forget_relations(owner.key),
            },
            words => self.member(grammar, owner, words, namespace, names),
        }
    }

    fn member(
        &mut self,
        grammar: &'static DefinitionBodyGrammar,
        owner: Owner<'_>,
        words: &[Word<'_>],
        namespace: &str,
        names: &mut Names,
    ) {
        let Some((keyword, arguments)) = words.split_first() else {
            return;
        };
        let Some(member) = keyword.literal.and_then(|keyword| grammar.member(keyword)) else {
            // Any other command here may change the class.
            names.forget_relations(owner.key);
            return;
        };
        if member.kind == MemberKind::Wrapper {
            let own = owner.own
                || member.wrapper_shift.and_then(|shift| shift.receiver)
                    == Some(MemberReceiver::TypeObject);
            if own {
                names.forget_metaclass(owner.key);
            }
            self.definition(grammar, Owner { own, ..owner }, arguments, namespace, names);
            return;
        }
        if let Some((index, fault)) = tcloo_property_fault(
            member,
            &arguments
                .iter()
                .map(|word| word.literal.map(str::as_bytes))
                .collect::<Vec<_>>(),
            self.version,
        ) {
            self.refuse(arguments[index].span, &String::from_utf8_lossy(&fault));
            return;
        }
        self.slot(member, owner, arguments, namespace, names);
    }

    fn slot(
        &mut self,
        member: &MemberSpec,
        owner: Owner<'_>,
        arguments: &[Word<'_>],
        namespace: &str,
        names: &mut Names,
    ) {
        let Some(slot) = member.slot else {
            return;
        };
        let written = arguments.first().and_then(|word| word.literal);
        let (operation, values) = match written.filter(|word| word.starts_with('-')) {
            Some(word) => match SlotOp::resolve_runtime(word.as_bytes(), self.version) {
                Ok(operation) => (operation, &arguments[1..]),
                Err(fault) => {
                    self.refuse(arguments[0].span, &String::from_utf8_lossy(&fault));
                    return;
                }
            },
            None => (slot.default_op, arguments),
        };
        match member.effect {
            MemberEffect::StateDeclaration { .. } => {
                for word in values {
                    if let Some(fault) = word.literal.and_then(tcloo_variable_name_fault) {
                        self.refuse(word.span, &fault);
                    }
                }
            }
            MemberEffect::Relation {
                slot: relation @ (RelationSlot::Superclass | RelationSlot::Mixin),
            } => self.relation(relation, operation, owner, values, namespace, names),
            _ => {}
        }
    }

    fn relation(
        &mut self,
        relation: RelationSlot,
        operation: SlotOp,
        owner: Owner<'_>,
        values: &[Word<'_>],
        namespace: &str,
        names: &mut Names,
    ) {
        let superclass = relation == RelationSlot::Superclass;
        let adds = !matches!(operation, SlotOp::Remove | SlotOp::Clear);
        let mut related: Vec<String> = Vec::new();
        for word in values.iter().filter(|_| adds) {
            let Some(name) = word.literal.filter(|name| !name.is_empty()) else {
                names.forget_relations(owner.key);
                return;
            };
            let key = names.key(namespace, name);
            let fault = if names.entity(&key) == Some(Entity::Procedure) {
                Some(format!("{name} does not refer to an object"))
            } else if names.entity(&key) == Some(Entity::Object) {
                Some(if superclass {
                    "only a class can be a superclass".to_owned()
                } else {
                    "may only mix in classes".to_owned()
                })
            } else if !owner.own && names.reaches(&key, owner.key) {
                Some(if superclass {
                    "attempt to form circular dependency graph".to_owned()
                } else {
                    "may not mix a class into itself".to_owned()
                })
            } else if related.contains(&key) && operation != SlotOp::AppendIfNew {
                Some(format!(
                    "class should only be a direct {} once",
                    if superclass { "superclass" } else { "mixin" }
                ))
            } else {
                None
            };
            if let Some(fault) = fault {
                self.refuse(word.span, &fault);
                return;
            }
            related.push(key);
        }
        if owner.own {
            return;
        }
        if !adds {
            names.forget_relations(owner.key);
        } else if let Some(relations) = names.relations(owner.key) {
            let list = if superclass {
                &mut relations.superclasses
            } else {
                &mut relations.mixins
            };
            if operation == SlotOp::Set {
                list.clear();
            }
            list.extend(related);
        }
    }
}
