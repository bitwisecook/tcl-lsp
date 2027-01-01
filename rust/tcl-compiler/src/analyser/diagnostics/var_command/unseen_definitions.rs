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

//! Definitions that W308 can't read where they stand: in a file whose path is
//! computed, behind an alias of the definer, or under a computed class name
//! (#3754).
//!
//! No report may rest on a class that such code extends. Each answer is about
//! one method, so that a mistake the code has nothing to do with stays
//! reported.

use std::collections::HashMap;

use tcl_registry::definer::{
    DefinerFamily, DefinitionBodyGrammar, MemberEffect, MethodReach, TclOoDefinitionSide,
};

use crate::analyser::class_hierarchy::ClassHierarchy;
use crate::analyser::scope::command_resolution_namespace_at;
use crate::analyser::state::Analyser;
use crate::naming::{bareword_resolution_candidates, is_dynamic_word};
use crate::segmenter::segment_commands_with_offset_and_config;

/// How many aliases of aliases are followed.
const MAX_ALIASES: usize = 8;

/// The receivers of a call that is checked.
#[derive(Clone, Copy)]
pub(super) enum Receivers<'a> {
    /// Objects of these classes.
    ObjectsOf(&'a [&'a str]),
    /// The class's own object.
    Class(&'a str),
}

impl Analyser {
    /// Whether code that is not read as a definition may give `receivers` the
    /// method `method`.
    pub(super) fn unseen_definition_may_add(
        &self,
        receivers: Receivers<'_>,
        method: &str,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let classes = match receivers {
            Receivers::ObjectsOf(classes) => classes,
            Receivers::Class(ref class) => std::slice::from_ref(class),
        };
        let fallbacks = classes.iter().filter_map(|class| {
            self.class_definer_grammar(class)
                .and_then(|grammar| grammar.unknown_dispatch_method)
        });
        let words: Vec<&str> = std::iter::once(method).chain(fallbacks).collect();
        !self.is_made_in_a_placed_file(classes) && self.sources_a_computed_file()
            || self.is_made_under_a_computed_name(receivers, &words, hierarchy)
            || self.aliased_definition_adds(receivers, &words, hierarchy)
    }

    /// Whether another file of the workspace makes one of `classes`. The host
    /// that gave its record knows which files this one loads.
    fn is_made_in_a_placed_file(&self, classes: &[&str]) -> bool {
        self.workspace_class_defs.as_ref().is_some_and(|defs| {
            (classes.iter().filter_map(|class| defs.get(*class)))
                .any(|records| records.iter().any(|record| !record.via_define))
        })
    }

    /// Whether a `source` has a path that nothing here determines.
    fn sources_a_computed_file(&self) -> bool {
        let mut computed = (self.result.source_targets.iter())
            .filter(|source| !source.is_literal)
            .peekable();
        if computed.peek().is_none() {
            return false;
        }
        let script = self.file_path.as_deref().or(Some("/main.tcl"));
        let constants = crate::auto_path_eval::fold_constant_assignments_with_imports(
            &self.result.path_constant_assignments,
            script,
            &HashMap::<String, String>::new(),
            None,
        );
        computed.any(|source| {
            crate::auto_path_eval::evaluate_auto_path_expr_with_constants(
                &source.raw_path,
                script,
                &constants,
                None,
            )
            .is_none()
        })
    }

    /// Whether `oo::class create $name …` and `oo::define C …` may be about
    /// the same class, and the other one has the method.
    fn is_made_under_a_computed_name(
        &self,
        receivers: Receivers<'_>,
        words: &[&str],
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let classes = &self.result.all_classes;
        let is_computed = |name: &str| is_dynamic_word(crate::naming::key_tail(name));
        let is_only_extended = |name: &str| classes.get(name).is_some_and(|class| class.via_define);
        let (names, on_class) = match receivers {
            Receivers::ObjectsOf(names) => (names, false),
            Receivers::Class(ref name) => (std::slice::from_ref(name), true),
        };
        let has = |name: &str| {
            self.method_set_unknowable(name, Some(hierarchy), MethodReach::SelfDispatch)
                || words.iter().any(|word| {
                    if on_class {
                        classes[name].class_methods.contains_key(*word)
                    } else {
                        hierarchy.method_target(name, word).is_some()
                    }
                })
        };
        let other_has =
            |wanted: &dyn Fn(&str) -> bool| classes.keys().any(|name| wanted(name) && has(name));
        names
            .iter()
            .flat_map(|name| hierarchy.mro_or_self(name))
            .any(|name| {
                is_computed(&name) && other_has(&is_only_extended)
                    || is_only_extended(&name) && other_has(&is_computed)
            })
    }

    /// Whether a call of an alias of `oo::define` or `oo::objdefine` may
    /// define one of `words` for `receivers`.
    fn aliased_definition_adds(
        &self,
        receivers: Receivers<'_>,
        words: &[&str],
        hierarchy: &ClassHierarchy,
    ) -> bool {
        if self.command_aliases.is_empty() {
            return false;
        }
        self.result.command_invocations.iter().any(|call| {
            self.aliased_definition(call.range.start(), &call.name)
                .is_some_and(|(side, grammar, definition)| {
                    self.defines_a_receiver(
                        (side, &definition[0], call.range.start()),
                        receivers,
                        hierarchy,
                    ) && self.definition_names(&definition[1..], grammar, words)
                })
        })
    }

    /// What a call of the alias `head` at `at` defines: the words after the
    /// definer's own name.
    fn aliased_definition(
        &self,
        at: u32,
        head: &str,
    ) -> Option<(
        TclOoDefinitionSide,
        &'static DefinitionBodyGrammar,
        Vec<String>,
    )> {
        let namespace = command_resolution_namespace_at(&self.result.global_scope, at);
        let find =
            |name: &str| crate::alias::resolve_alias(name, &self.command_aliases, &namespace);
        let (mut target, mut words) = find(head)?;
        for _ in 0..MAX_ALIASES {
            let Some((next, mut prepended)) = find(&target) else {
                break;
            };
            prepended.append(&mut words);
            (target, words) = (next, prepended);
        }
        let grammar = (self.definition_grammar(target.trim_start_matches("::")))
            .filter(|grammar| grammar.family == DefinerFamily::TclOo)?;
        let call = self.command_written_at(at)?;
        words.extend(call.texts.into_iter().skip(1));
        let side = self
            .resolve_analyser_hook(&target, &words)
            .and_then(TclOoDefinitionSide::for_hook)?;
        (words.len() > 1).then_some((side, grammar, words))
    }

    /// Whether `target`, defined by a call at `at`, may be one of `receivers`.
    fn defines_a_receiver(
        &self,
        (side, target, at): (TclOoDefinitionSide, &str, u32),
        receivers: Receivers<'_>,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        if is_dynamic_word(target) {
            return true;
        }
        let namespace = command_resolution_namespace_at(&self.result.global_scope, at);
        let named = bareword_resolution_candidates(&namespace, target);
        let is_ancestor = |class: &str| {
            hierarchy
                .mro_or_self(class)
                .iter()
                .any(|name| named.contains(name))
        };
        match (receivers, side) {
            (Receivers::ObjectsOf(classes), TclOoDefinitionSide::Class) => {
                classes.iter().any(|class| is_ancestor(class))
            }
            (Receivers::ObjectsOf(_), TclOoDefinitionSide::Object) => !named
                .iter()
                .any(|name| self.result.all_classes.contains_key(name)),
            (Receivers::Class(class), _) => is_ancestor(class),
        }
    }

    /// Whether the words of a definition, a script or one statement, may give
    /// one of `words` a body.
    fn definition_names(
        &self,
        definition: &[String],
        grammar: &DefinitionBodyGrammar,
        words: &[&str],
    ) -> bool {
        let [script] = definition else {
            return Self::statement_names(definition, grammar, words);
        };
        is_dynamic_word(script)
            || segment_commands_with_offset_and_config(script, 0, self.lexer_config())
                .iter()
                .any(|statement| Self::statement_names(&statement.texts, grammar, words))
    }

    fn statement_names(
        statement: &[String],
        grammar: &DefinitionBodyGrammar,
        words: &[&str],
    ) -> bool {
        let Some((keyword, arguments)) = statement.split_first() else {
            return false;
        };
        let Some(member) = grammar.member_named(keyword, None) else {
            return true;
        };
        match member.effect {
            MemberEffect::StateDeclaration { .. } => false,
            MemberEffect::Callable { name_slot, .. } => name_slot.is_some_and(|slot| {
                arguments
                    .get(usize::from(slot))
                    .is_none_or(|name| is_dynamic_word(name) || words.contains(&name.as_str()))
            }),
            MemberEffect::Forward { name_slot, .. } => arguments
                .get(usize::from(name_slot))
                .is_none_or(|name| is_dynamic_word(name) || words.contains(&name.as_str())),
            MemberEffect::Visibility | MemberEffect::Retraction => arguments
                .iter()
                .any(|name| is_dynamic_word(name) || words.contains(&name.as_str())),
            MemberEffect::Relation { .. }
            | MemberEffect::InitScript { .. }
            | MemberEffect::Configuration => true,
        }
    }
}
