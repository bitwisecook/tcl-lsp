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

//! `next` and `nextto` in a class of this document where no further
//! implementation exists.

use tcl_binding::declarations::{ClassDef, MethodDef};
use tcl_registry::definer::{DefinitionSpecialMemberKind, MethodReach};
use tcl_registry::{ArgRole, MethodDispatchKind, Traits};

use super::Reading;
use crate::analyser::Analyser;
use crate::analyser::class_hierarchy::{
    ClassHierarchy, SourceMemberKind, build_class_hierarchy, is_empty_method_body,
};
use tcl_model::class_members::MemberSide;

/// The class body a `next` stands in.
struct Member<'d> {
    class: &'d ClassDef,
    kind: SourceMemberKind,
}

impl Reading<'_> {
    /// Judge only a class the document makes a plain object of and that no
    /// other class inherits from or mixes in: elsewhere the object's own class
    /// decides what comes next.
    pub(super) fn next_calls(&mut self) {
        let analyser = self.analyser;
        if self.instantiated.is_empty()
            || !analyser.objdefined_vars.is_empty()
            || analyser.objdefine_unresolved_receiver
        {
            return;
        }
        let hierarchy = build_class_hierarchy(analyser.result.all_classes.clone());
        let mut classes = std::mem::take(&mut self.instantiated);
        classes.sort();
        classes.dedup();
        for name in &classes {
            let Some(class) = hierarchy.classes.get(name) else {
                continue;
            };
            let related = hierarchy
                .mro_map
                .iter()
                .any(|(other, order)| other != name && order.contains(name));
            let plain = std::iter::once(name)
                .chain(hierarchy.mro_map.get(name).into_iter().flatten())
                .filter_map(|ancestor| hierarchy.classes.get(ancestor))
                .all(is_plain);
            if related || !plain || analyser.method_set_unknowable(class) {
                continue;
            }
            for (kind, method) in analyser.members_with_a_body(class) {
                self.next_in(&hierarchy, &Member { class, kind }, method);
            }
        }
    }

    /// Read the commands of a method body that surely run once it is called.
    fn next_in(&mut self, hierarchy: &ClassHierarchy, member: &Member<'_>, method: &MethodDef) {
        let span = method.body_span;
        let Some(text) = self.analyser.source.get(span.as_range()) else {
            return;
        };
        if is_empty_method_body(&self.analyser.source, span) {
            return;
        }
        // The span of a braced body leaves out the closing brace.
        let script = text
            .strip_prefix('{')
            .map_or((span.start(), text), |inner| (span.start() + 1, inner));
        let mut unset = Vec::new();
        for command in self.commands(script, 1) {
            let head = command.name();
            let texts: Vec<&str> = command.args().iter().map(String::as_str).collect();
            if command.is_partial || self.analyser.recovered_tail_head_is_rebound(head) {
                return;
            }
            if self.registry.method_dispatch_keyword(head) == Some(MethodDispatchKind::NextChain) {
                let reader = self.fresh();
                let words = reader.words(&command);
                let fault = self.next_fault(hierarchy, member, &words);
                if let Some(fault) = fault {
                    self.refuse(words[0].span, &fault);
                }
                return;
            }
            if self.reads_unset(&command, &unset) {
                return;
            }
            unset.extend(self.unset_class_variables(&command));
            let leaves = self
                .registry
                .call_traits(head, &texts)
                .contains(Traits::TERMINATES_BLOCK);
            let branches = !self
                .registry
                .arg_indices_for_role(head, &texts, ArgRole::Body)
                .is_empty();
            if leaves || branches {
                return;
            }
        }
    }

    fn next_fault(
        &self,
        hierarchy: &ClassHierarchy,
        member: &Member<'_>,
        words: &[super::Word<'_>],
    ) -> Option<String> {
        let class = member.class.qualified_name.as_str();
        let named = self.registry.get(words[0].literal?)?.arity.min > 0;
        let start = if named {
            let name = words.get(1)?.literal?;
            let key = tcl_syntax::naming::qualify("::", name);
            hierarchy.classes.get(&key)?;
            Some((name, key))
        } else {
            None
        };
        let from = start.as_ref().map(|(_, key)| key.as_str());
        if hierarchy
            .member_next_provider(class, &member.kind, class, from, &self.analyser.source)
            .is_some()
        {
            return None;
        }
        let what = match &member.kind {
            SourceMemberKind::Special(DefinitionSpecialMemberKind::Constructor) => "constructor",
            SourceMemberKind::Special(DefinitionSpecialMemberKind::Destructor) => "destructor",
            _ => "method",
        };
        Some(match start {
            Some((name, _)) => format!("{what} has no non-filter implementation by \"{name}\""),
            None => format!("no next {what} implementation"),
        })
    }
}

/// Whether nothing but the document and `oo::object` gives `class` members.
fn is_plain(class: &ClassDef) -> bool {
    let of_the_core = |name: &str| {
        let name = tcl_syntax::naming::without_leading_colons(name).to_owned();
        (name.starts_with("oo::"), name)
    };
    // registry-axis-ok: definition_body — the two root classes of the core, whose members `next` never reaches; until class records name their stock ancestors
    of_the_core(&class.metaclass).1 == "oo::class"
        && class
            .superclasses
            .iter()
            .chain(&class.mixins)
            .map(|written| of_the_core(written))
            // registry-axis-ok: definition_body — the root class of the core; until class records name their stock ancestors
            .all(|(core, name)| !core || name == "oo::object")
}

impl Analyser {
    /// The members of `class` that have a body and that `oo::object` lacks.
    fn members_with_a_body<'d>(
        &self,
        class: &'d ClassDef,
    ) -> Vec<(SourceMemberKind, &'d MethodDef)> {
        let special = |kind| move |method| (SourceMemberKind::Special(kind), method);
        let grammar = self.class_definer_grammar(&class.qualified_name);
        let mut members: Vec<_> = class
            .methods
            .iter()
            .filter(|(name, method)| {
                method.body_span != method.name_span
                    && grammar.is_some_and(|grammar| {
                        grammar
                            .builtin_object_method(name, MethodReach::SelfDispatch)
                            .is_none()
                    })
            })
            .map(|(name, method)| {
                let kind = SourceMemberKind::Method {
                    name: name.clone(),
                    side: MemberSide::Instance,
                };
                (kind, method)
            })
            .collect();
        members.sort_by_key(|(_, method)| method.name_span.start());
        members.extend(
            class
                .constructors
                .last()
                .map(special(DefinitionSpecialMemberKind::Constructor)),
        );
        members.extend(
            class
                .destructor
                .as_ref()
                .map(special(DefinitionSpecialMemberKind::Destructor)),
        );
        members
    }
}
