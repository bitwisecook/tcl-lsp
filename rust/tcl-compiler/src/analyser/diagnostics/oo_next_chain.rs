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

//! **W159.** A `next` or `nextto` that finds nothing to call.
//!
//! Tcl looks for the next implementation in the class chain of the *object*,
//! so a class that is only mixed in elsewhere may call `next` rightly. The
//! check speaks only when this document makes an object of the class, every
//! class the object can be of was read, and none of them has a further
//! implementation (tclsh 8.6.18, 9.0.4: `no next method implementation`,
//! `method has no non-filter implementation by "B"`).

use std::collections::HashSet;

use tcl_core_types::DiagCode;
use tcl_lexer::{Span, TokenType};
use tcl_registry::Traits;
use tcl_registry::definer::{MethodReach, TclOoDefinitionSide};

use crate::analyser::class_hierarchy::{
    CONSTRUCTOR_MEMBER, ClassHierarchy, DESTRUCTOR_MEMBER, class_member_def,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::{ClassDef, Diagnostic, PendingNextArity, Severity};
use crate::naming::is_dynamic_word;
use crate::segmenter::segment_commands_with_offset_and_config;
use crate::signature_scan::types::SignatureCommandInvocation;

use super::oo_load::is_braced;
use super::validity::qualify_candidates;
use super::var_command::is_oo_base;

impl Analyser {
    /// Report each unconditional `next` / `nextto` that must fail.
    pub(in crate::analyser) fn emit_w159_nothing_to_call_next(&mut self) {
        if self.pending_next_arity.is_empty() {
            return;
        }
        let hierarchy = self.result.class_hierarchy();
        let made = self.classes_with_objects();
        let found: Vec<Diagnostic> = self
            .pending_next_arity
            .iter()
            .filter(|call| self.next_finds_nothing(call, &made, hierarchy))
            .map(|call| {
                let member = match call.method_name.as_str() {
                    CONSTRUCTOR_MEMBER => "constructor".to_owned(),
                    DESTRUCTOR_MEMBER => "destructor".to_owned(),
                    name => format!("method '{name}'"),
                };
                let class = &call.class_qualified;
                let message = match &call.target_class {
                    Some(target) => format!(
                        "'{}' cannot run: '{target}' has no {member} that comes after the one of \
                         '{class}'",
                        call.display_name
                    ),
                    None => format!(
                        "'{}' cannot run: no superclass or mixin of '{class}' has a {member}",
                        call.display_name
                    ),
                };
                Diagnostic::new(DiagCode::W159, call.full_span, message, Severity::Warning)
            })
            .collect();
        self.result.diagnostics.extend(found);
    }

    /// The classes this document makes an object of.
    pub(super) fn classes_with_objects(&self) -> HashSet<String> {
        self.pending_ctor_arity
            .iter()
            .filter_map(|call| {
                qualify_candidates(&call.ns, &call.class_name)
                    .into_iter()
                    .find(|name| self.result.all_classes.contains_key(name))
            })
            .collect()
    }

    fn next_finds_nothing(
        &self,
        call: &PendingNextArity,
        made: &HashSet<String>,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        let (class, member) = (call.class_qualified.as_str(), call.method_name.as_str());
        let Some(class_def) = self.result.all_classes.get(class) else {
            return false;
        };
        let Some(method) = class_member_def(class_def, member) else {
            return false;
        };
        // A `classmethod` continues in the class of the class object.
        if !self.stands_alone(method.body_span, call.full_span.start())
            || class_def.class_methods.contains_key(member)
            || self.is_a_filter_somewhere(member)
        {
            return false;
        }
        let target = match &call.target_class {
            Some(written) => {
                let resolved = qualify_candidates(&call.ns, written)
                    .into_iter()
                    .find(|name| self.result.all_classes.contains_key(name));
                match resolved {
                    Some(name) => Some(name),
                    None => return false,
                }
            }
            None => None,
        };
        let heirs: Vec<&String> = self
            .result
            .all_classes
            .keys()
            .filter(|heir| hierarchy.mro_or_self(heir).iter().any(|name| name == class))
            .collect();
        heirs.iter().any(|heir| made.contains(*heir))
            && !self.unread_definition_may_add(&heirs, member, hierarchy)
            && heirs
                .into_iter()
                .all(|heir| self.chain_ends_at(heir, (class, member), target.as_deref(), hierarchy))
    }

    /// Whether every class after `class` in the chain of an object of `heir`
    /// was read and does not implement `member` (`target` alone, when given).
    fn chain_ends_at(
        &self,
        heir: &str,
        (class, member): (&str, &str),
        target: Option<&str>,
        hierarchy: &ClassHierarchy,
    ) -> bool {
        if self.is_created_twice(heir, hierarchy)
            || self.method_set_unknowable(heir, Some(hierarchy), MethodReach::SelfDispatch)
            || self.instances_are_classes(heir, Some(hierarchy))
            || hierarchy.is_property_accessor(self.registry.as_deref(), heir, member)
        {
            return false;
        }
        let special = matches!(member, CONSTRUCTOR_MEMBER | DESTRUCTOR_MEMBER);
        let built_in = !special
            && self
                .registry
                .as_deref()
                .zip(self.result.all_classes.get(class))
                .and_then(|(registry, def)| registry.get(&def.metaclass)?.definition_body)
                .is_none_or(|grammar| {
                    grammar
                        .builtin_object_methods
                        .iter()
                        .any(|method| method.name == member)
                });
        if built_in && target.is_none() {
            return false;
        }
        hierarchy
            .mro_or_self(heir)
            .iter()
            .skip_while(|name| *name != class)
            .skip(1)
            .filter(|name| target.is_none_or(|target| target == *name))
            .all(|name| match self.result.all_classes.get(name) {
                Some(def) => !may_implement(def, member),
                None => is_oo_base(name),
            })
    }

    /// Whether the command at `offset` is one of the commands of `body`, or
    /// substituted into one: no `if`, `catch` or other script around it.
    fn stands_alone(&self, body: Span, offset: u32) -> bool {
        let inside = |span: Span| span.start() <= offset && offset < span.end();
        let start = body.start() as usize;
        let open = usize::from(self.source.as_bytes().get(start) == Some(&b'{'));
        let Some(text) = self
            .source
            .get(start + open..body.end() as usize)
            .filter(|_| inside(body))
        else {
            return false;
        };
        let base = u32::try_from(start + open).unwrap_or(u32::MAX);
        segment_commands_with_offset_and_config(text, base, self.lexer_config())
            .iter()
            .find(|command| inside(command.span))
            .is_some_and(|command| {
                !command
                    .argv
                    .iter()
                    .any(|token| token.kind == TokenType::Str && inside(token.span))
            })
    }

    /// Whether the document creates `class` or an ancestor more than once.
    /// Only the last definition is on record, and it says nothing about an
    /// object of an earlier one.
    pub(super) fn is_created_twice(&self, class: &str, hierarchy: &ClassHierarchy) -> bool {
        hierarchy.mro_or_self(class).iter().any(|name| {
            self.command_establishments
                .get(name)
                .is_some_and(|sites| sites.len() > 1)
        })
    }

    /// Whether some class or object may run `method` as a filter: `next` then
    /// goes on to the filtered method.
    fn is_a_filter_somewhere(&self, method: &str) -> bool {
        let of_a_class = self.result.all_classes.values().any(|class| {
            class
                .filters
                .iter()
                .chain(&class.class_filters)
                .any(|filter| filter == method || is_dynamic_word(filter))
        });
        // An object with a filter has `members_unread`.
        let mut objects = self.result.object_member_state.values().flatten();
        of_a_class
            || objects.any(|state| state.members_unread)
            || self.computed_script_may_define_objects()
    }

    /// Whether the document runs a script that it computes, and a command
    /// holds the name of the definer of objects as text for one.
    fn computed_script_may_define_objects(&self) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return true;
        };
        let runs_computed = |call: &SignatureCommandInvocation| {
            let runs = registry
                .get(&call.name)
                .is_some_and(|spec| spec.traits.contains(Traits::DYNAMIC_EVAL_BODY));
            let Some(command) = runs
                .then(|| self.command_written_at(call.range.start()))
                .flatten()
            else {
                return false;
            };
            command
                .texts
                .iter()
                .zip(&command.argv)
                .any(|(text, token)| is_dynamic_word(text) && !is_braced(&self.source, *token))
        };
        let is_definer = |word: &str| {
            registry
                .get(word)
                .and_then(|spec| spec.analyser_hook)
                .and_then(TclOoDefinitionSide::for_hook)
                == Some(TclOoDefinitionSide::Object)
        };
        let names_definer = |call: &SignatureCommandInvocation| {
            let command = self.command_written_at(call.range.start());
            command.is_some_and(|command| {
                command.texts.iter().skip(1).any(|text| {
                    text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | ':')))
                        .any(is_definer)
                })
            })
        };
        let calls = &self.result.command_invocations;
        calls.iter().any(runs_computed) && calls.iter().any(names_definer)
    }
}

fn may_implement(class: &ClassDef, member: &str) -> bool {
    class_member_def(class, member).is_some() || class.exports.contains(member)
}
