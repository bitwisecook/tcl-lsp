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

//! One conditional Registry schema owner for source cards and variable advice.

use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::{OriginalCatalogueSourceCandidate, OriginalCatalogueSourceObligation};
use crate::signature_scan::original_name::SourceOriginalNameOccurrence;
use tcl_lexer::{LexerConfig, NativeWord, SourceImage};
use tcl_names::namespace::SignatureNamespaceScope;
use tcl_registry::model::{ContextRegistry, ResolvedContext};
use tcl_registry::{ArgRole, InvocationWord, Traits};

/// Registry-authored source schema with independently retained applicability
/// obligations. Roles describe conditional source syntax only; this grants no
/// execution, entered frame, command publication, cell, CPP, Normal or edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalConditionalRegistryMetadata {
    catalogue: OriginalCatalogueSourceCandidate,
    context: ResolvedContext,
    command: String,
    roles: Vec<(u8, ArgRole)>,
    argument_offset: usize,
    roles_complete: bool,
    traits: Traits,
    receivers: Vec<Option<tcl_registry::resolved_invocation::VariableReceiverOperandForm>>,
    symbol: Option<tcl_registry::SymbolDef>,
}
impl OriginalConditionalRegistryMetadata {
    /// Complete genuine original source head and site.
    #[must_use]
    pub const fn original_head(&self) -> &SourceOriginalNameOccurrence {
        self.catalogue.original_head()
    }
    /// Complete unchanged original native word vector.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        self.catalogue.original_words()
    }
    /// Independently retained original source grammar, without compiler admission.
    #[must_use]
    pub fn original_source_dialect(&self) -> Option<tcl_native_model::InvocationDialect> {
        self.catalogue.original_source_dialect()
    }

    /// Source namespace geometry, independent of executing holders.
    #[must_use]
    pub const fn original_namespace(&self) -> &SignatureNamespaceScope {
        self.catalogue.original_namespace()
    }
    /// Every ordered source-coordinate alternative retained by this exact
    /// catalogue candidate. These paths and the accompanying obligations do
    /// not prove runtime lookup, namespace entry or workspace absence.
    #[must_use]
    pub fn possible_source_command_paths(&self) -> &[Vec<tcl_core_types::ByteCommandSlot>] {
        self.catalogue.paths()
    }

    /// Actual full analysis availability and package context.
    #[must_use]
    pub const fn context(&self) -> &ResolvedContext {
        &self.context
    }
    /// Canonical authored Registry descriptor; no runtime target is supplied.
    #[must_use]
    pub fn command(&self) -> &str {
        &self.command
    }
    /// Selected authored source roles, with original post-head ordinals.
    #[must_use]
    pub fn roles(&self) -> &[(u8, ArgRole)] {
        &self.roles
    }
    /// Whether the authored source-role grammar is determinate.
    #[must_use]
    pub const fn roles_complete(&self) -> bool {
        self.roles_complete
    }
    /// Selected member's offset in the unchanged post-head vector.
    #[must_use]
    pub const fn argument_offset(&self) -> usize {
        self.argument_offset
    }
    /// Nominal source-schema traits, without an actual effect assertion.
    #[must_use]
    pub const fn possible_traits(&self) -> Traits {
        self.traits
    }
    /// Conditional receiver form at one exact original post-head ordinal.
    #[must_use]
    pub fn possible_variable_receiver_operand_form(
        &self,
        argument: usize,
    ) -> Option<tcl_registry::resolved_invocation::VariableReceiverOperandForm> {
        self.receivers.get(argument).copied().flatten()
    }
    /// The independently selected source `SymbolDef` descriptor, if applicable.
    #[must_use]
    pub const fn symbol_definition(&self) -> Option<tcl_registry::SymbolDef> {
        self.symbol
    }
    /// Unknown or alternative applicability remains explicit on this schema.
    #[must_use]
    pub fn obligations(&self) -> &[OriginalCatalogueSourceObligation] {
        self.catalogue.obligations()
    }
    /// Exact source/channel and full grammar correspondence only.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, config: LexerConfig) -> bool {
        self.catalogue.matches_source(image, config)
    }
    /// Same actual command-store contents, independent of presentation labels.
    #[must_use]
    pub fn matches_registry(&self, registry: tcl_registry::facts::FactView<'_>) -> bool {
        self.catalogue.matches_registry(registry)
    }
}

/// Conditional source schema from a genuine original source/vector, actual
/// context, byte catalogue coordinates and independent shadow barriers.
/// Missing original owners never fall back to a reporting command spelling.
#[must_use]
pub fn original_conditional_registry_metadata(
    context: &ContextRegistry,
    tokens: &CommandTokens,
    head: &SourceOriginalNameOccurrence,
    namespace: Option<&SignatureNamespaceScope>,
) -> Option<OriginalConditionalRegistryMetadata> {
    let registry = context.commands();
    let catalogue = tokens
        .source_binding()?
        .original_catalogue_source_candidate(tokens, head, namespace, registry.facts())?;
    original_catalogue_registry_metadata(context, catalogue)
}

pub(crate) fn original_catalogue_registry_metadata(
    context: &ContextRegistry,
    catalogue: OriginalCatalogueSourceCandidate,
) -> Option<OriginalConditionalRegistryMetadata> {
    let registry = context.commands();
    let head = catalogue.original_head();
    context
        .context()
        .resolve_spec(registry.facts(), &catalogue.candidate().name)?;
    let captured = tcl_registry::native_compiler_words::NativeCompilerWords::capture(
        catalogue.original_words(),
        head.name_input().policy().string_protocol(),
    )
    .ok()?;
    let mut words = vec![InvocationWord::Literal(&catalogue.candidate().name)];
    words.extend(
        catalogue
            .original_words()
            .iter()
            .enumerate()
            .skip(1)
            .map(|(ordinal, word)| {
                if word.group().expand {
                    InvocationWord::Expanded
                } else {
                    super::source_structure::source_schema_word(
                        captured
                            .literal(ordinal)
                            .map_or(InvocationWord::Dynamic, InvocationWord::KnownBytes),
                    )
                }
            }),
    );
    let resolution =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            registry.facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(words[0], &words[1..]),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        );
    let selected = resolution.resolved()?;
    let (roles, roles_complete) = selected.authored_source_argument_roles();
    let facts = selected.facts();
    let symbol = registry
        .facts()
        .defines_symbol(
            &facts.canonical_command,
            Some(context.context().authoring_query()),
        )
        .copied();
    Some(OriginalConditionalRegistryMetadata {
        context: context.context().clone(),
        command: facts.canonical_command,
        roles,
        roles_complete,
        argument_offset: facts.argument_offset,
        traits: facts.traits,
        receivers: (0..catalogue.original_words().len().saturating_sub(1))
            .map(|ordinal| selected.authored_source_variable_receiver_operand_form(ordinal))
            .collect(),
        symbol,
        catalogue,
    })
}

impl crate::analyser::AnalysisResult {
    /// Readonly conditional Registry syntax at an actual original command
    /// head. This uses the retained pre-walk source/vector and schema; stale
    /// images, config changes, conflicts and blocked candidates abstain.
    /// Applicability obligations remain on the metadata and supply no runtime
    /// lookup, entered frame, cell, Normal, compiler or edit permission.
    #[must_use]
    pub fn original_conditional_registry_metadata_in_source(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        head_offset: u32,
    ) -> Option<&OriginalConditionalRegistryMetadata> {
        self.matches_original_source_image(image, config)
            .then_some(())?;
        let metadata = self
            .original_conditional_registry_metadata
            .get(&head_offset)?
            .as_ref()?;
        let context = self.resolved_input.as_ref()?.context_registry();
        (metadata.matches_source(image, config)
            && metadata.matches_registry(context.commands().facts())
            && metadata.context() == context.context()
            && metadata.original_words().first().is_some_and(|word| {
                word.span().start() == head_offset
                    || word
                        .tokens()
                        .first()
                        .is_some_and(|token| token.span.start() == head_offset)
            }))
        .then_some(metadata)
    }
}
