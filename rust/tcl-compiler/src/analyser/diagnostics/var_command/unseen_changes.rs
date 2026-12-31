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

//! Whether something that this document does not show, or shows only with
//! computed words, can change its classes and commands.
//!
//! The method and argument checks that came with #3619 speak only where this
//! is ruled out: `proc ext {c d} {oo::define $c $d}` can give any class any
//! method, and so can a sourced file.

use tcl_registry::definer::MethodReach;
use tcl_registry::{CommandRegistry, StateTransitionDomain, Traits};

use crate::analyser::class_hierarchy::ClassHierarchy;
use crate::analyser::state::Analyser;
use crate::analyser::types::MethodDef;
use crate::signature_scan::types::SignatureCommandInvocation;

impl Analyser {
    /// Whether a computed or loaded definition may replace a class, a method
    /// or a command of this document.
    pub(in crate::analyser::diagnostics) fn definitions_may_change_unseen(&self) -> bool {
        let Some(registry) = self.registry.as_deref() else {
            return true;
        };
        !self.command_aliases.is_empty()
            || !self.renamed_commands.is_empty()
            || !self.deleted_commands.is_empty()
            || (self.result.command_invocations.iter())
                .any(|call| self.may_change_definitions(call, registry))
    }

    fn may_change_definitions(
        &self,
        call: &SignatureCommandInvocation,
        registry: &CommandRegistry,
    ) -> bool {
        let first_word = call
            .subcommand_word
            .and_then(|word| self.source.get(word.start() as usize..word.end() as usize));
        let computed = first_word.is_none_or(crate::naming::is_dynamic_word);
        if crate::naming::is_dynamic_word(&call.name) {
            return computed;
        }
        let Some(spec) = registry.get(&call.name) else {
            return false;
        };
        if spec
            .traits
            .intersects(Traits::DYNAMIC_EVAL_BODY.union(Traits::LOADS_EXTERNAL_UNIT))
        {
            return true;
        }
        let changes = |domain| {
            spec.state_transitions
                .is_some_and(|changes| changes.may_touch(domain))
        };
        let defines =
            spec.definition_body.is_some() || spec.traits.contains(Traits::DEFINES_PROCEDURE);
        changes(StateTransitionDomain::CommandBindings) && (computed || !defines)
            || changes(StateTransitionDomain::ObjectDispatch) && computed
    }

    /// Whether `method` runs its own body, or a command that is certainly
    /// known and takes no options.
    pub(super) fn runs_a_certain_target(&self, method: &MethodDef) -> bool {
        let Some((target, prepended)) = &method.forward_target else {
            return true;
        };
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let looks_elsewhere = self.result.command_invocations.iter().any(|call| {
            let word = call
                .subcommand_word
                .and_then(|word| self.source.get(word.start() as usize..word.end() as usize));
            registry
                .get(&call.name)
                .zip(word)
                .and_then(|(spec, word)| spec.resolve_subcommand(word))
                .and_then(|sub| sub.state_transitions)
                .is_some_and(|changes| changes.may_touch(StateTransitionDomain::CommandResolution))
        });
        if looks_elsewhere {
            return false;
        }
        let bare = target.trim_start_matches("::");
        let made = self
            .command_establishments
            .get(&format!("::{bare}"))
            .map_or(0, |sites| sites.len());
        if self.result.all_procs.contains_key(&format!("::{bare}")) {
            return made <= 1;
        }
        made == 0
            && registry.get(bare).is_some_and(|spec| {
                let member = prepended
                    .first()
                    .and_then(|word| spec.resolve_subcommand(word));
                spec.options.is_empty() && member.is_none_or(|member| member.options.is_empty())
            })
    }

    /// Whether this document makes an object of `class` or of an heir.
    pub(super) fn has_an_object_here(&self, class: &str, hierarchy: &ClassHierarchy) -> bool {
        self.classes_with_objects()
            .iter()
            .any(|made| hierarchy.mro_or_self(made).iter().any(|name| name == class))
    }

    /// Whether every way to give `class` methods is visible here.
    pub(super) fn methods_are_settled(&self, class: &str, hierarchy: &ClassHierarchy) -> bool {
        !self.definitions_may_change_unseen()
            && !self.is_created_twice(class, hierarchy)
            && !self.method_set_unknowable(class, Some(hierarchy), MethodReach::SelfDispatch)
    }
}
