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

//! Hosted source metadata retains its own context and original word vector.

use std::sync::Arc;

use tcl_lexer::NativeWord;
use tcl_registry::InvocationWord;
use tcl_registry::model::{ContextRegistry, ResolvedContext};
use tcl_syntax::naming::VendorSourceNamePurpose;

use crate::signature_scan::vendor_name::VendorSourceNameInput;

/// Authored Registry roles at a genuine hosted source vector.
/// This retains vendor context and original words but supplies no effective
/// native argv, lookup result, shadow closure, Normal or compiler admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorRegistryInvocationShape {
    head: VendorSourceNameInput,
    context: ResolvedContext,
    registry: tcl_registry::RegistrySemanticKey,
    original: Arc<[NativeWord]>,
    command: String,
    roles: Vec<(u8, tcl_registry::ArgRole)>,
    argument_offset: usize,
    roles_complete: bool,
    possible_traits: tcl_registry::Traits,
    navigation: Option<tcl_registry::source_navigation::SourceNavigationOperand>,
    rule_procedure_operand: Option<usize>,
    possible_receivers: Vec<Option<tcl_registry::resolved_invocation::VariableReceiverOperandForm>>,
    source_transitions: Option<tcl_registry::StateTransitions>,
}

impl VendorRegistryInvocationShape {
    /// Genuine complete command-head word and selected hosted context.
    #[must_use]
    pub const fn original_head(&self) -> &VendorSourceNameInput {
        &self.head
    }

    /// Complete availability context supplied by the source analysis owner.
    #[must_use]
    pub const fn context(&self) -> &ResolvedContext {
        &self.context
    }

    /// Exact command-store content used for this metadata selection.
    #[must_use]
    pub const fn registry(&self) -> &tcl_registry::RegistrySemanticKey {
        &self.registry
    }

    /// Unchanged ordered source words, rather than a materialised argv.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.original
    }

    /// Selected authored Registry identity, independently of live presence.
    #[must_use]
    pub fn command(&self) -> &str {
        &self.command
    }

    /// Possible roles relative to the selected member's arguments.
    #[must_use]
    pub fn roles(&self) -> &[(u8, tcl_registry::ArgRole)] {
        &self.roles
    }

    /// Member offset in the source post-head vector.
    #[must_use]
    pub const fn argument_offset(&self) -> usize {
        self.argument_offset
    }

    /// Whether the authored role grammar resolved despite unknown operands.
    #[must_use]
    pub const fn roles_complete(&self) -> bool {
        self.roles_complete
    }

    /// Purpose-selected source navigation operand, without loader capability.
    #[must_use]
    pub const fn source_navigation_operand(
        &self,
    ) -> Option<tcl_registry::source_navigation::SourceNavigationOperand> {
        self.navigation
    }

    /// Possible authored receiver grammar at the source post-head ordinal.
    /// This selects naming shape only; it supplies no live handler, access,
    /// variable storage, Normal or native compiler authority.
    #[must_use]
    pub fn possible_variable_receiver_operand_form(
        &self,
        argument: usize,
    ) -> Option<tcl_registry::resolved_invocation::VariableReceiverOperandForm> {
        self.possible_receivers.get(argument).copied().flatten()
    }

    /// Guarded callers may use this original post-head ordinal for a readonly
    /// rule-reference candidate. It supplies neither an owner nor a live call.
    #[must_use]
    pub const fn source_rule_procedure_operand(&self) -> Option<usize> {
        self.rule_procedure_operand
    }

    /// Authored transition intentions at these exact source operands. These
    /// are source-schema barriers only, without execution or commit authority.
    #[must_use]
    pub fn source_transitions(&self) -> Option<&tcl_registry::StateTransitions> {
        self.source_transitions.as_ref()
    }

    /// Available option descriptors from this exact hosted source selection.
    /// The complete input, configuration, context, Registry and original word
    /// vector are rechecked before projecting source advice, never acceptance.
    #[must_use]
    pub fn source_completion_options(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        context: super::InvocationMetadataContext<'_>,
    ) -> Option<Vec<tcl_registry::hover::OptionSpec>> {
        self.with_source_schema(registry, context, |selected| {
            Some(
                selected
                    .authored_source_available_options()?
                    .into_iter()
                    .cloned()
                    .collect(),
            )
        })
    }

    /// Requery the original hosted source schema under its complete owner.
    /// This grants conditional warning/syntax metadata, not a loaded handler,
    /// accepted argv, physical variable access or Native execution.
    pub fn with_source_schema<T>(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        context: super::InvocationMetadataContext<'_>,
        apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
    ) -> Option<T> {
        let input = context.source_analysis_input()?;
        if !input.has_hosted_source_name_context()
            || input.lexer_config().normalized() != self.head.lexer_config().normalized()
            || input
                .vendor_source_policy()
                .is_some_and(|policy| policy != self.head.policy())
        {
            return None;
        }
        if !context.matches_registry(registry)
            || context.context() != &self.context
            || registry.snapshot().semantic_key() != self.registry
        {
            return None;
        }
        with_vendor_source_schema(
            registry,
            context.context(),
            &self.head,
            &self.original,
            apply,
        )
    }

    /// Nominal traits for source assistance, never actual handler effects.
    #[must_use]
    pub const fn possible_traits(&self) -> tcl_registry::Traits {
        self.possible_traits
    }
}

/// Resolve authored metadata from one complete original hosted command vector.
/// The caller supplies the vector retained by its genuine source owner. Every
/// word must belong to the head's complete image and full configuration.
/// Unsupported values retain one original non-expanded word at their ordinals;
/// expansion retains unknown cardinality. No C/Jim string or naming recipe is
/// selected.
#[must_use]
pub fn vendor_registry_invocation_shape(
    context: &ContextRegistry,
    head: &VendorSourceNameInput,
    original: &[NativeWord],
) -> Option<VendorRegistryInvocationShape> {
    let registry = context.commands();
    with_vendor_source_schema(
        registry.facts(),
        context.context(),
        head,
        original,
        |selected| {
            let (roles, roles_complete) = selected.authored_source_argument_roles();
            let facts = selected.facts();
            Some(VendorRegistryInvocationShape {
                head: head.clone(),
                context: context.context().clone(),
                registry: registry.facts().snapshot().semantic_key(),
                original: Arc::from(original),
                command: facts.canonical_command.clone(),
                roles,
                argument_offset: facts.argument_offset,
                roles_complete,
                possible_traits: facts.traits,
                source_transitions: selected
                    .semantics
                    .state_transitions
                    .is_declared()
                    .then(|| selected.state_transitions()),
                navigation: selected.authored_source_navigation_operand(),
                rule_procedure_operand: selected.authored_source_rule_procedure_operand(),
                possible_receivers: (0..original.len().saturating_sub(1))
                    .map(|argument| {
                        selected.authored_source_variable_receiver_operand_form(argument)
                    })
                    .collect(),
            })
        },
    )
}

fn with_vendor_source_schema<T>(
    registry: tcl_registry::facts::FactView<'_>,
    context: &ResolvedContext,
    head: &VendorSourceNameInput,
    original: &[NativeWord],
    apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
) -> Option<T> {
    // Implementation contract: naming.vendor.original-registry-metadata
    // docs/design/analysis/name-resolution-proofs/vendor-original-registry-metadata.md
    if tcl_dialect::model::bigip_execution_context::BigIpExecutionContext::for_environment(
        &context.environment.id,
    ) != Some(head.policy().context())
        || original.first()? != head.original_word()
        || original.iter().any(|word| {
            word.image() != head.source_image()
                || word.executable_parts().config() != head.lexer_config()
        })
        || original
            .windows(2)
            .any(|words| words[0].span().end() > words[1].span().start())
    {
        return None;
    }
    // The original input owns the authored coordinate purpose. Compatibility
    // Registry spelling lookup is not the parser for a written Tcl head.
    let arguments = original
        .iter()
        .skip(1)
        .map(|word| {
            if word.group().expand {
                return InvocationWord::Expanded;
            }
            tcl_syntax::naming::vendor_source_literal_units(
                head.policy(),
                word,
                VendorSourceNamePurpose::SourceName,
            )
            .or_else(|| tcl_syntax::naming::vendor_braced_source_text(word))
            .and_then(|value| std::str::from_utf8(value).ok())
            .map_or(InvocationWord::Dynamic, InvocationWord::Literal)
        })
        .collect::<Vec<_>>();
    with_vendor_source_arguments(registry, context, head, &arguments, apply)
}

/// A distinct source composition: the target and captured words belong to the
/// alias declaration, while the following argv keeps its own original owner.
pub(super) fn with_vendor_alias_source_schema<T>(
    context: &ContextRegistry,
    alternative: &super::vendor_source_barriers::OriginalNominalAliasSourceAlternative,
    following: &super::source_structure::OriginalRegistryWords,
    apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
) -> Option<T> {
    let target = &alternative.target;
    if !following.matches_source(target.source_image(), target.lexer_config())
        || !following.matches_registry(context.commands().facts())
        || following.context() != Some(context.context())
    {
        return None;
    }
    let mut arguments = alternative
        .prefix
        .iter()
        .map(|word| {
            if word.image() != target.source_image()
                || word.config() != target.lexer_config()
                || word.group().expand
            {
                return None;
            }
            let literal = tcl_syntax::naming::vendor_source_literal_units(
                target.policy(),
                word,
                VendorSourceNamePurpose::SourceName,
            )?;
            Some(InvocationWord::Literal(std::str::from_utf8(literal).ok()?))
        })
        .collect::<Option<Vec<_>>>()?;
    arguments.extend(
        following
            .arguments()
            .iter()
            .map(|word| super::source_structure::source_schema_word(word.as_registry_word())),
    );
    with_vendor_source_arguments(
        context.commands().facts(),
        context.context(),
        target,
        &arguments,
        apply,
    )
}

fn with_vendor_source_arguments<T>(
    registry: tcl_registry::facts::FactView<'_>,
    context: &ResolvedContext,
    head: &VendorSourceNameInput,
    arguments: &[InvocationWord<'_>],
    apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
) -> Option<T> {
    if tcl_dialect::model::bigip_execution_context::BigIpExecutionContext::for_environment(
        &context.environment.id,
    ) != Some(head.policy().context())
    {
        return None;
    }
    let coordinate = head.root_command_coordinate()?;
    let command = std::str::from_utf8(coordinate.as_bytes()).ok()?;
    let selected = tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
        registry,
        Some(context),
        tcl_registry::InvocationWords::structured(InvocationWord::Literal(command), arguments),
        tcl_dialect::model::InvocationRealm::RuleLoader,
    );
    apply(&selected.resolved()?)
}
