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

//! Original selected procedure signatures before successful argc binding.

use super::{OriginalOperandSource, effective_operand_sources};
use crate::analyser::ProcDef;
use crate::command_binding::BodyReport;
use crate::command_binding::SourceCommandReference;
use crate::command_binding::SourceOriginLexical;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::registry_invocation::EffectiveInvocationWord;
use crate::signature_scan::formal_parameters::SignatureSourceFormalParameters;
use crate::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_lexer::{LexerConfig, NativeWord, SourceImage};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::RegistrySemanticKey;
use tcl_registry::facts::FactView;

/// Authentic selected procedure declaration and complete original call.
/// Formal syntax is retained before argc binding: this grants no callee entry,
/// values, local cells, successful call, Normal result or edit permission.
pub struct OriginalProcedureSourceDescriptor<'a> {
    pub(super) declaration: &'a SourceDeclarationMetadata<ProcDef>,
    pub(super) formals: SignatureSourceFormalParameters,
    reference: SourceCommandReference,
    original: Vec<NativeWord>,
    input: ResolvedAnalysisInput,
    pub(super) arguments: Vec<EffectiveInvocationWord>,
    pub(super) operands: Vec<Option<OriginalOperandSource>>,
    pub(super) image: SourceImage,
    pub(super) config: LexerConfig,
    pub(super) registry: RegistrySemanticKey,
}
impl<'a> OriginalProcedureSourceDescriptor<'a> {
    /// Exact immutable declaration joined to the current implementation allocation.
    #[must_use]
    pub const fn declaration(&self) -> &'a SourceDeclarationMetadata<ProcDef> {
        self.declaration
    }
    /// Current original reference, independently of eventual argc success.
    #[must_use]
    pub const fn reference(&self) -> &SourceCommandReference {
        &self.reference
    }
    /// Original parsed parameter-list and its independently retained grammar.
    #[must_use]
    pub const fn formals(&self) -> &SignatureSourceFormalParameters {
        &self.formals
    }
    /// Complete original written invocation, including the actual head.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.original
    }
    /// Actual complete interpretation and Registry availability context.
    #[must_use]
    pub const fn resolved_input(&self) -> &ResolvedAnalysisInput {
        &self.input
    }
    /// Effective post-head operands, retaining captured and expanded origins.
    #[must_use]
    pub fn arguments(&self) -> &[EffectiveInvocationWord] {
        &self.arguments
    }
    /// Original written anchors; captured prefix values never borrow call spans.
    #[must_use]
    pub fn operands(&self) -> &[Option<OriginalOperandSource>] {
        &self.operands
    }
    /// Same complete immutable source/channel and full lexer configuration.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, config: LexerConfig) -> bool {
        self.image == *image && self.config == config && self.formals.matches_source(image, config)
    }
    /// Same Registry semantic contents used by the retained formal owner.
    #[must_use]
    pub fn matches_registry(&self, registry: FactView<'_>) -> bool {
        self.registry == registry.snapshot().semantic_key()
    }
}

/// Select the genuine current procedure allocation and original formals before
/// argument binding. Replacements, foreign inputs, lost projection correspondence
/// and unknown lookup remain terminal; failing argc cannot fabricate a schema.
#[must_use]
pub fn original_procedure_source_descriptor<'a>(
    source: &str,
    analysis: &'a dyn BodyReport,
    segment: &tcl_source::segment::SegmentedCommand,
) -> Option<OriginalProcedureSourceDescriptor<'a>> {
    // naming.source.original-procedure-argument-topology
    // docs/design/analysis/name-resolution-proofs/original-procedure-argument-topology.md
    let config = analysis.body_lexer_config()?;
    let input = analysis.resolved_input()?;
    (input.lexer_config() == config).then_some(())?;
    let image = tcl_lexer::SourceImage::document(source);
    analysis
        .matches_original_source_image(&image, config)
        .then_some(())?;
    let registry = analysis.resolved_registry()?;
    let realm = analysis.retained_command_realm()?;
    realm.matches_resolved_analysis_input(input).then_some(())?;
    let mut tokens = crate::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        segment,
    );
    realm.stamp_original_tokens(&mut tokens);
    let binding = tokens.source_binding()?;
    let head = binding.original_head_name_input(&tokens)?;
    let lookup = binding.original_command_lookup(&tokens, &head)?;
    let reference = binding.original_command_reference(&tokens)?;
    if lookup.name_input() != &head
        || lookup.site().source.source_image() != &image
        || !reference.matches_original_invocation_site(lookup.site())
    {
        return None;
    }
    // A present analysis projection cannot lose its original correspondence
    // and silently borrow the realm's other receipt. Reporting rows may be
    // absent entirely; the retained binding then remains the genuine owner.
    for invocation in analysis
        .command_invocations()
        .iter()
        .filter(|invocation| invocation.range.start() == lookup.site().offset)
    {
        let projected_input = invocation.original_name_input.as_ref()?;
        let projected_lookup = invocation.original_lookup.as_ref()?;
        let projected_reference = invocation.resolved_command_reference.as_ref()?;
        if projected_input != &head
            || projected_lookup.name_input() != projected_input
            || projected_lookup.site() != lookup.site()
            || projected_reference != &reference
        {
            return None;
        }
    }
    let definition = reference
        .linked_definition()
        .or_else(|| reference.definition())?;
    if definition.kind() != crate::command_binding::SourceCommandDefinitionKind::Procedure {
        return None;
    }
    let mut declarations = analysis
        .original_procedure_declarations()
        .filter(|row| row.declaration_site() == &definition.allocation().site);
    let declaration = declarations.next()?;
    if declarations.any(|other| other != declaration)
        || declaration.name().policy() != head.policy()
    {
        return None;
    }
    let formals = analysis.original_procedure_formals(declaration, registry)?;
    formals.matches_source(&image, config).then_some(())?;
    let effective = crate::registry_invocation::effective_command_words(&tokens)?;
    let arguments = crate::registry_invocation::frozen_argument_words(&tokens, &effective);
    let native = crate::registry_invocation::original_native_compiler_words(
        &image,
        tokens.words(),
        segment.argv.first()?.span.start(),
        config,
    )?;
    let operands =
        effective_operand_sources(segment, &tokens, &effective, &arguments, Some(&native))?;
    Some(OriginalProcedureSourceDescriptor {
        declaration,
        reference,
        original: native,
        input: input.clone(),
        formals,
        arguments,
        operands,
        image,
        config,
        registry: registry.snapshot().semantic_key(),
    })
}

/// Conditional Logical procedure-role geometry at one original call. Agreement
/// supplies source-display ordinals, never dispatch, activation or edit authority.
pub struct OriginalLogicalProcedureArguments<'a> {
    declaration: &'a crate::analyser::types::LogicalSourceProcedureDeclaration,
    candidates: crate::command_binding::OriginalLogicalCommandCandidates,
    target: crate::command_binding::SourceCommandTarget,
    bindings: Vec<tcl_syntax::formal_params::FormalByteArgumentBinding>,
    arguments: Vec<EffectiveInvocationWord>,
    origins: Vec<crate::registry_invocation::InvocationWordOrigin>,
    operands: Vec<Option<OriginalOperandSource>>,
    input: ResolvedAnalysisInput,
    image: SourceImage,
    config: LexerConfig,
    registry: RegistrySemanticKey,
}

impl<'a> OriginalLogicalProcedureArguments<'a> {
    /// Current original header metadata selected by its actual allocation card.
    #[must_use]
    pub const fn declaration(
        &self,
    ) -> &'a crate::analyser::types::LogicalSourceProcedureDeclaration {
        self.declaration
    }
    /// Conditional argv ordinals on which both formal grammars agree.
    #[must_use]
    pub fn bindings(&self) -> &[tcl_syntax::formal_params::FormalByteArgumentBinding] {
        &self.bindings
    }
    /// Original written and separately captured prefix values.
    #[must_use]
    pub fn arguments(&self) -> &[EffectiveInvocationWord] {
        &self.arguments
    }
    /// Original written positions and separately retained captured-prefix slots.
    #[must_use]
    pub fn origins(&self) -> &[crate::registry_invocation::InvocationWordOrigin] {
        &self.origins
    }
    /// Captured prefix operands have no borrowed call-site source anchor.
    #[must_use]
    pub fn operands(&self) -> &[Option<OriginalOperandSource>] {
        &self.operands
    }
    /// Complete original invocation, including the original selector.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        self.candidates.original_words()
    }
    /// Actual source interpretation, without a Native execution grant.
    #[must_use]
    pub const fn resolved_input(&self) -> &ResolvedAnalysisInput {
        &self.input
    }
    /// Current source and full configuration of both call and selected header.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, config: LexerConfig) -> bool {
        self.image == *image
            && self.config == config
            && self.candidates.matches_source(image, &self.input)
            && self.declaration.matches_source(image, &self.input)
            && self.target.implementation_allocation.is_some()
    }
    /// Registry semantic contents retained with the source-role interpretation.
    #[must_use]
    pub fn matches_registry(&self, registry: FactView<'_>) -> bool {
        self.registry == registry.snapshot().semantic_key()
    }
}

fn original_procedure_segment_geometry_matches(
    actual: &tcl_source::segment::SegmentedCommand,
    segment: &tcl_source::segment::SegmentedCommand,
) -> bool {
    actual.span == segment.span
        && actual.argv == segment.argv
        && actual.texts == segment.texts
        && actual.word_fragments == segment.word_fragments
        && actual.single_token_word == segment.single_token_word
        && actual.expand_word == segment.expand_word
        && actual.is_partial == segment.is_partial
        && actual.partial_delimiter == segment.partial_delimiter
}

/// Join an authentic Logical occurrence to its selected source allocation and
/// same current declaration card. Missing selection, effects, expansion or formal
/// disagreement withholds source roles without changing Native lookup purposes.
#[must_use]
pub fn original_logical_procedure_arguments<'a>(
    source: &str,
    analysis: &'a dyn BodyReport,
    segment: &tcl_source::segment::SegmentedCommand,
) -> Option<OriginalLogicalProcedureArguments<'a>> {
    let config = analysis.body_lexer_config()?;
    let input = analysis.resolved_input()?;
    (input.has_logical_source_name_context() && input.lexer_config() == config).then_some(())?;
    let image = SourceImage::document(source);
    analysis
        .matches_original_source_image(&image, config)
        .then_some(())?;
    let registry = analysis.resolved_registry()?;
    let realm = analysis.retained_command_realm()?;
    realm.matches_resolved_analysis_input(input).then_some(())?;
    let offset = segment.argv.first()?.span.start();
    let candidates = super::source_logical_command_candidates_at(source, analysis, offset)?;
    if candidates.has_earlier_unknown_mutations()
        || candidates.has_lookup_operand_effects()
        || !candidates.matches_source(&image, input)
    {
        return None;
    }
    candidates.argument_count()?;
    let mut tokens = crate::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        segment,
    );
    realm.stamp_original_tokens(&mut tokens);
    let binding = tokens.source_binding()?;
    let projection = binding.invocation_site()?.source.original_lexical_command(
        tokens.words(),
        offset,
        config,
    )?;
    let actual = projection.command();
    if !original_procedure_segment_geometry_matches(actual, segment) {
        return None;
    }
    let native = projection.native_words();
    (native == candidates.original_words()).then_some(())?;
    let roles = binding.original_source_procedure_argument_roles(&tokens, input, registry)?;
    let target = roles.target()?.clone();
    let allocation = target.implementation_allocation.as_ref()?;
    let cards = realm.original_logical_procedure_body_cards(input)?;
    let mut selected = cards.iter().filter(|card| card.site() == &allocation.site);
    let body = selected.next()?;
    if selected.next().is_some()
        || !body.matches_source(&image, input)
        || body.has_earlier_unknown_mutations()
    {
        return None;
    }
    let declaration = analysis.logical_source_procedure_declaration_for_body(body)?;
    if !target.prepended.is_empty() {
        crate::registry_invocation::original_logical_prefix_for_tokens(&tokens, &target, input)?;
    }
    let effective = crate::registry_invocation::compose_original_effective_words(
        &tokens,
        &target.command,
        &target.prepended,
    )?;
    let arguments = effective
        .origins
        .iter()
        .skip(1)
        .map(|origin| match origin {
            crate::registry_invocation::InvocationWordOrigin::Written(written) => binding
                .original_written_name_input(&tokens, *written)
                .map_or(EffectiveInvocationWord::Dynamic, |input| {
                    EffectiveInvocationWord::from_bytes(input.bytes())
                }),
            crate::registry_invocation::InvocationWordOrigin::BindingPrefix(index) => target
                .prepended
                .get(*index)
                .cloned()
                .unwrap_or(EffectiveInvocationWord::Dynamic),
            _ => EffectiveInvocationWord::Dynamic,
        })
        .collect::<Vec<_>>();
    let operands =
        effective_operand_sources(segment, &tokens, &effective, &arguments, Some(native))?;
    let bindings = crate::signature_scan::formal_count::logical_formal_argument_bindings(
        body.parameters_text(),
        body.parameters(),
        arguments.len(),
    )?;
    Some(OriginalLogicalProcedureArguments {
        declaration,
        candidates,
        target,
        bindings,
        arguments,
        origins: effective.origins.into_iter().skip(1).collect(),
        operands,
        input: input.clone(),
        image,
        config,
        registry: registry.snapshot().semantic_key(),
    })
}
