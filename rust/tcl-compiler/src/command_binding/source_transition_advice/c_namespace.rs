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

//! Conditional C-policy namespace coordinates retain original source inputs.

use super::{
    AdviceCell, AdviceGraph, AdviceInvocation, AdviceInvocationContext, AdviceNamingPolicy,
    AdvicePublicationPurpose, SourceAdviceNameInput,
};
use tcl_core_types::{ByteCommandSlot, ByteNamespacePath, NameBytes};
use tcl_registry::{NamespaceTransition, NamespaceTransitionTarget, StateTransition, Traits};
use tcl_syntax::naming::{
    NamePolicyProtocol, NativeNameContext, NativeNameProtocol, NativeNamePurpose,
    NativeNameQualification, NativeNamespacePatternSource,
};
use tcl_syntax::native_glob::{NativeGlobProtocol, NativeNameGlobPurpose};

impl AdviceGraph {
    fn c_source_policy(&self) -> Option<NamePolicyProtocol> {
        let policy = self.policy.native()?;
        if !matches!(policy.recipe(), NativeNameProtocol::C(_))
            || self.dialect.family() != Some(tcl_dialect::model::Family::Tcl)
            || self.native_baseline
            || self.c_source_namespace.is_none()
        {
            return None;
        }
        Some(policy)
    }

    pub(super) fn c_source_lookup_namespace(&self) -> Option<&ByteNamespacePath> {
        self.c_source_policy()?;
        self.procedure_namespace
            .as_ref()
            .or(self.c_source_namespace.as_ref())
    }

    fn c_source_input<'a>(&self, input: &'a SourceAdviceNameInput) -> Option<&'a [u8]> {
        let input = input.native_input()?;
        (input.policy() == self.c_source_policy()? && input.original_word_key().is_some())
            .then(|| input.bytes())
    }

    pub(super) fn c_source_namespace_path(
        &self,
        input: &SourceAdviceNameInput,
    ) -> Option<ByteNamespacePath> {
        self.c_source_policy()?
            .recipe()
            .namespace_address_path(
                NativeNameContext::new(self.c_source_lookup_namespace()?),
                self.c_source_input(input)?,
            )
            .ok()
    }

    pub(super) fn c_source_head_key(&self, bytes: &[u8]) -> Option<ByteCommandSlot> {
        let candidates = self.c_source_head_candidates(bytes)?;
        let occupied = |slot: &ByteCommandSlot| {
            self.cells
                .get(slot)
                .is_some_and(|cell| !matches!(cell, AdviceCell::Deleted))
        };
        let (local, fallback) = candidates.split_first()?;
        if fallback.is_empty() || occupied(local) {
            return Some(local.clone());
        }
        if self
            .unknown_paths
            .contains(self.c_source_lookup_namespace()?)
        {
            return None;
        }
        fallback
            .iter()
            .find(|slot| occupied(slot))
            .or(fallback.last())
            .cloned()
    }

    /// The coordinates [`Self::c_source_head_key`] tries, in its order: the
    /// local slot alone for an absolute name, otherwise the local slot, each
    /// `namespace path` entry and the root.
    pub(super) fn c_source_head_candidates(&self, bytes: &[u8]) -> Option<Vec<ByteCommandSlot>> {
        let policy = self.c_source_policy()?;
        let current = self.c_source_lookup_namespace()?;
        let recipe = policy.recipe();
        let context = NativeNameContext::new(current);
        let absolute = recipe
            .command_lookup_input(context, bytes)
            .ok()?
            .qualification()
            == NativeNameQualification::Absolute;
        let mut candidates = vec![recipe.command_lookup_slot(context, bytes).ok()?];
        if absolute {
            return Some(candidates);
        }
        if let Some(path) = self.namespace_paths.get(current) {
            for namespace in path {
                candidates.push(
                    recipe
                        .command_lookup_slot(NativeNameContext::new(namespace), bytes)
                        .ok()?,
                );
            }
        }
        candidates.push(
            recipe
                .command_lookup_slot(NativeNameContext::root(), bytes)
                .ok()?,
        );
        Some(candidates)
    }

    pub(super) fn c_source_publication_key(
        &self,
        bytes: &[u8],
        purpose: AdvicePublicationPurpose,
    ) -> Option<ByteCommandSlot> {
        let recipe = self.c_source_policy()?.recipe();
        let context = NativeNameContext::new(self.c_source_lookup_namespace()?);
        match purpose {
            AdvicePublicationPurpose::Define => recipe.command_publication_slot(context, bytes),
            AdvicePublicationPurpose::Move => recipe.rename_destination_slot(context, bytes),
            AdvicePublicationPurpose::Alias => recipe.alias_publication_slot(context, bytes),
        }
        .ok()
    }

    pub(super) fn source_transition_namespace(
        &self,
        receipt: &super::OriginalSourceCommandTransition,
        target: &NamespaceTransitionTarget,
    ) -> Option<ByteNamespacePath> {
        match &self.policy {
            AdviceNamingPolicy::Logical(_) => self.logical_transition_namespace(receipt, target),
            AdviceNamingPolicy::Native(_) => {
                self.c_source_policy()?;
                match target {
                    NamespaceTransitionTarget::Current => self.c_source_namespace.clone(),
                    NamespaceTransitionTarget::Named(subject) => {
                        self.c_source_namespace_path(receipt.input(subject)?)
                    }
                }
            }
        }
    }

    pub(super) fn source_namespace_pattern(
        &self,
        namespace: &ByteNamespacePath,
        input: &SourceAdviceNameInput,
        purpose: NativeNamePurpose,
    ) -> Option<(Option<ByteNamespacePath>, NameBytes)> {
        match &self.policy {
            AdviceNamingPolicy::Logical(_) => {
                let input = input.logical_input()?;
                let slot =
                    tcl_syntax::naming::authored_source_command_slot(namespace, input.bytes())?;
                let qualified = tcl_syntax::naming::is_absolute_bytes(input.bytes())
                    || tcl_syntax::naming::qualifier_segments(input.bytes()).len() > 1;
                Some((qualified.then_some(slot.namespace), slot.simple))
            }
            AdviceNamingPolicy::Native(_) => {
                let parts = self
                    .c_source_policy()?
                    .recipe()
                    .namespace_pattern_parts(
                        NativeNameContext::new(namespace),
                        self.c_source_input(input)?,
                        purpose,
                    )
                    .ok()?;
                let source = match parts.source {
                    Some(NativeNamespacePatternSource::C(path)) => Some(path),
                    Some(NativeNamespacePatternSource::Jim(_)) => return None,
                    None => None,
                };
                Some((source, parts.tail))
            }
        }
    }

    pub(super) fn source_namespace_match(
        &self,
        purpose: NativeNameGlobPurpose,
        pattern: &[u8],
        name: &[u8],
    ) -> Option<bool> {
        match self.policy {
            AdviceNamingPolicy::Logical(_) => {
                Some(tcl_syntax::glob::string_match_bytes(pattern, name))
            }
            AdviceNamingPolicy::Native(_) => {
                NativeGlobProtocol::from_name_policy(self.c_source_policy()?)
                    .match_name_pattern(purpose, pattern, name)
                    .ok()
            }
        }
    }

    pub(super) fn source_namespace_path_list(
        &self,
        current: &ByteNamespacePath,
        input: &SourceAdviceNameInput,
    ) -> Option<Vec<ByteNamespacePath>> {
        let paths = match self.policy {
            AdviceNamingPolicy::Logical(_) => {
                let input = input.logical_input()?;
                let text = std::str::from_utf8(input.bytes()).ok()?;
                tcl_syntax::word_rules::WordValueRules::from_grammar(&self.dialect.lexer_grammar)
                    .split_list(text)
                    .ok()?
                    .iter()
                    .map(|element| {
                        tcl_syntax::naming::authored_source_namespace_path(
                            current,
                            element.as_bytes(),
                        )
                    })
                    .collect::<Option<Vec<_>>>()?
            }
            AdviceNamingPolicy::Native(_) => {
                let policy = self.c_source_policy()?;
                let elements = tcl_syntax::list::split_native_list_bytes(
                    self.c_source_input(input)?,
                    policy.string_protocol(),
                )
                .ok()?;
                elements
                    .iter()
                    .map(|element| {
                        policy
                            .recipe()
                            .namespace_address_path(NativeNameContext::new(current), element)
                            .ok()
                    })
                    .collect::<Option<Vec<_>>>()?
            }
        };
        match self.policy {
            AdviceNamingPolicy::Logical(_) => paths
                .iter()
                .all(|path| self.namespaces.contains(path))
                .then_some(paths),
            // These are independently projected source coordinates. Missing
            // provider rows remain explicit on each consuming source receipt.
            AdviceNamingPolicy::Native(_) => Some(paths),
        }
    }
}

impl AdviceInvocationContext<'_> {
    pub(super) fn c_source_lifecycle_selection(
        &self,
        graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    ) -> Option<tcl_registry::body_execution::CapturedLifecycleSelection> {
        graph.c_source_policy()?;
        if schema.facts().arity_accepts_frozen_arguments() != Some(true)
            || schema.semantics.body_kind != tcl_registry::BodyKind::Structural
            || schema
                .semantics
                .body_interpreter
                .resolve_with(|ordinal| schema.words.arguments().literal_at(ordinal))
                != tcl_registry::world_effect::InterpreterScope::Current
        {
            return None;
        }
        let tcl_registry::body_execution::BodyExecutionSpec::CapturedLifecycle(lifecycle) =
            schema.semantics.body_execution?
        else {
            return None;
        };
        (self.dialect.family() == Some(lifecycle.provider.required_core_family)).then_some(())?;
        // A source caller coordinate cannot cross a separately compiled procedure
        // frame merely because the descriptor retains the lifecycle grammar.
        (lifecycle.phase_compilation
            == tcl_registry::native_compilation::NativeBodyCompilation::Uplevel)
            .then_some(())?;
        match lifecycle.select(schema.words.arguments()) {
            tcl_registry::body_execution::BodyExecutionSelection::CapturedLifecycle(phases) => {
                Some(phases)
            }
            tcl_registry::body_execution::BodyExecutionSelection::InvalidArguments
            | tcl_registry::body_execution::BodyExecutionSelection::UnknownArguments => None,
        }
    }

    pub(super) fn c_source_namespace_scope(
        &self,
        graph: &AdviceGraph,
        invocation: AdviceInvocation<'_>,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    ) -> Option<ByteNamespacePath> {
        graph.c_source_policy()?;
        if schema.facts().arity_accepts_frozen_arguments() != Some(true)
            || !schema.semantics.traits.contains(Traits::DECLARES_NAMESPACE)
            || schema.semantics.body_kind != tcl_registry::BodyKind::Structural
            || schema.semantics.body_interpreter.resolve_with(|ordinal| {
                std::str::from_utf8(invocation.arguments.get(ordinal)?.value.as_deref()?).ok()
            }) != tcl_registry::world_effect::InterpreterScope::Current
        {
            return None;
        }
        let transitions = schema.state_transitions();
        let mut names = transitions
            .facts()
            .iter()
            .filter_map(|fact| match &fact.transition {
                StateTransition::Namespace(NamespaceTransition::Ensure {
                    namespace: NamespaceTransitionTarget::Named(name),
                }) => Some(name),
                _ => None,
            });
        let name = names.next()?;
        if names.next().is_some() {
            return None;
        }
        let receipt = super::capture_transition(
            self.origin,
            invocation.native,
            schema.canonical_command,
            invocation.arguments,
            transitions.clone(),
            invocation.lineage,
        )?;
        graph.c_source_namespace_path(receipt.input(name)?)
    }
}
