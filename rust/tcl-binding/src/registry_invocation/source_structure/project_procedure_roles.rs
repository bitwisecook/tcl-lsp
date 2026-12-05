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

//! Conditional cross-document procedure roles with original formal ownership.

use super::{OriginalOperandSource, effective_operand_sources};
use crate::command_binding::BodyReport;
use crate::command_binding::SourceOriginLexical;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::declarations::LogicalSourceProcedureDeclaration;
use crate::declarations::ProcDef;
use crate::registry_invocation::EffectiveInvocationWord;
use crate::signature_scan::formal_parameters::SignatureSourceFormalParameters;
use crate::signature_scan::original_name::SourceDeclarationMetadata;
use crate::signature_scan::scope::SignatureSourceCommand;
use tcl_lexer::{LexerConfig, SourceImage};
use tcl_model::input::ResolvedAnalysisInput;

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProcedureHeader {
    name: SignatureSourceCommand,
    logical_slot: Option<tcl_core_types::ByteCommandSlot>,
    metadata: Option<SourceDeclarationMetadata<ProcDef>>,
    logical: Option<LogicalSourceProcedureDeclaration>,
    native_formals: Option<SignatureSourceFormalParameters>,
}

/// Genuine source declarations and their original formal topology. Class rows
/// retain blockers. No project loading, dispatch or entered callee follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalProjectProcedureRoles {
    input: ResolvedAnalysisInput,
    image: SourceImage,
    /// The declaring realm, named without keeping it alive: salsa memoises
    /// one capture per workspace file. Its owner checks are fixed at capture.
    realm: crate::realm::RealmIdentity,
    realm_owns_source: bool,
    headers: Vec<ProcedureHeader>,
}

impl OriginalProjectProcedureRoles {
    /// Capture from the declaring analysis's actual immutable source and input.
    /// Missing formal ownership retains a blocking declaration, never roles.
    #[must_use]
    pub fn capture(analysis: &dyn BodyReport) -> Option<Self> {
        let input = analysis.resolved_input()?;
        let realm = analysis.retained_command_realm()?;
        let image = realm.original_source_image()?;
        if !analysis.matches_original_source_image(image, input.lexer_config())
            || !realm.matches_resolved_analysis_input(input)
            || !analysis.command_aliases().is_empty()
        {
            return None;
        }
        let registry = analysis.resolved_registry()?;
        let mut headers = Vec::new();
        for record in analysis.original_procedure_declarations() {
            if record.name_input().source_image() != image
                || record.name_input().lexer_config() != input.lexer_config()
            {
                return None;
            }
            let logical = analysis
                .logical_source_procedure_declaration(record.metadata())
                .cloned();
            let logical_slot = if input.has_logical_source_name_context() {
                Some(logical.as_ref()?.source_candidate_coordinate()?)
            } else {
                None
            };
            headers.push(ProcedureHeader {
                name: record.name().clone(),
                logical_slot,
                metadata: Some(record.clone()),
                logical,
                native_formals: analysis.original_procedure_formals(record, registry),
            });
        }
        for record in analysis.original_class_declarations() {
            let logical_slot = if input.has_logical_source_name_context() {
                Some(
                    analysis
                        .logical_source_class_declaration(record.metadata())?
                        .source_candidate_coordinate()?
                        .clone(),
                )
            } else {
                None
            };
            headers.push(ProcedureHeader {
                name: record.name().clone(),
                logical_slot,
                metadata: None,
                logical: None,
                native_formals: None,
            });
        }
        Some(Self {
            input: input.clone(),
            image: image.clone(),
            realm_owns_source: realm.matches_original_source_image(image, input.lexer_config()),
            realm: crate::realm::RealmIdentity::new(analysis.retained_command_realm_arc()?),
            headers,
        })
    }

    /// The declaring input and immutable interpretation remain independent of
    /// the caller. Distinct packs/availability may infer different source roles;
    /// the caller's own lookup still selects policy and source applicability.
    fn matches_declaring_owner(&self) -> bool {
        self.realm_owns_source
            && self.headers.iter().all(|header| {
                header.metadata.as_ref().is_none_or(|record| {
                    record.name_input().source_image() == &self.image
                        && record.name_input().lexer_config() == self.input.lexer_config()
                }) && header
                    .logical
                    .as_ref()
                    .is_none_or(|logical| logical.matches_source(&self.image, &self.input))
                    && header.native_formals.as_ref().is_none_or(|formals| {
                        formals.matches_source(&self.image, self.input.lexer_config())
                    })
            })
    }

    /// Whether any genuine procedure carries inferred source-display traits.
    #[must_use]
    pub fn has_roles(&self) -> bool {
        self.headers.iter().any(|header| {
            header.metadata.as_ref().is_some_and(|row| {
                use tcl_model::procedure::ProcArgTrait;
                row.metadata().param_traits.values().any(|traits| {
                    traits.iter().any(|kind| {
                        matches!(
                            kind,
                            ProcArgTrait::VarWrite
                                | ProcArgTrait::VarRead
                                | ProcArgTrait::DynamicNameLocal
                                | ProcArgTrait::Command
                        )
                    })
                })
            })
        })
    }
}

/// One original call and uniquely selected foreign declaration/formal owner.
/// These source-display ordinals supply no Native command, activation or cell.
pub struct OriginalProjectProcedureArguments<'a> {
    declaration: &'a SourceDeclarationMetadata<ProcDef>,
    bindings: Vec<tcl_syntax::formal_params::FormalByteArgumentBinding>,
    arguments: Vec<EffectiveInvocationWord>,
    operands: Vec<Option<OriginalOperandSource>>,
    input: ResolvedAnalysisInput,
    image: SourceImage,
    config: LexerConfig,
}

impl OriginalProjectProcedureArguments<'_> {
    /// The selected foreign procedure declaration with its original source metadata.
    #[must_use]
    pub fn declaration(&self) -> &SourceDeclarationMetadata<ProcDef> {
        self.declaration
    }
    /// Original formal topology bound to this unchanged written argument vector.
    #[must_use]
    pub fn bindings(&self) -> &[tcl_syntax::formal_params::FormalByteArgumentBinding] {
        &self.bindings
    }
    /// Effective argument words retaining their actual written correspondence.
    #[must_use]
    pub fn arguments(&self) -> &[EffectiveInvocationWord] {
        &self.arguments
    }
    /// Original source operands at their corresponding effective argument positions.
    #[must_use]
    pub fn operands(&self) -> &[Option<OriginalOperandSource>] {
        &self.operands
    }
    /// Exact current caller interpretation and immutable source.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, input: &ResolvedAnalysisInput) -> bool {
        image == &self.image && input == &self.input && input.lexer_config() == self.config
    }
}

fn project_procedure_geometry_matches(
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

fn project_procedure_argument_values(
    input: &ResolvedAnalysisInput,
    binding: &crate::command_binding::SourceInvocationBinding,
    tokens: &crate::command_binding::ir::CommandTokens,
    native: &[tcl_lexer::NativeWord],
) -> Vec<EffectiveInvocationWord> {
    native
        .iter()
        .enumerate()
        .skip(1)
        .map(|(ordinal, word)| {
            if input.has_logical_source_name_context() {
                tcl_syntax::word_rules::original_static_word_unicode_value(word)
                    .map_or(EffectiveInvocationWord::Dynamic, |value| {
                        EffectiveInvocationWord::from_bytes(&value)
                    })
            } else {
                binding
                    .original_written_name_input(tokens, ordinal)
                    .map_or(EffectiveInvocationWord::Dynamic, |input| {
                        EffectiveInvocationWord::from_bytes(input.bytes())
                    })
            }
        })
        .collect::<Vec<_>>()
}

fn project_procedure_has_duplicate_formals(formals: &SignatureSourceFormalParameters) -> bool {
    formals
        .parameters()
        .iter()
        .enumerate()
        .any(|(index, parameter)| {
            formals.parameters()[..index]
                .iter()
                .any(|earlier| earlier.name == parameter.name)
        })
}

/// Select a foreign source header through genuine original occurrence occupancy,
/// then bind only its retained formal topology to the unchanged written argv.
#[must_use]
pub fn original_project_procedure_arguments<'a>(
    source: &str,
    analysis: &dyn BodyReport,
    segment: &tcl_source::segment::SegmentedCommand,
    providers: &'a [OriginalProjectProcedureRoles],
) -> Option<OriginalProjectProcedureArguments<'a>> {
    let input = analysis.resolved_input()?;
    let config = analysis.body_lexer_config()?;
    let image = SourceImage::document(source);
    if config != input.lexer_config()
        || !analysis.matches_original_source_image(&image, config)
        || segment
            .expand_word
            .as_ref()
            .is_some_and(|expanded| expanded.iter().any(|expanded| *expanded))
    {
        return None;
    }
    let realm = analysis.retained_command_realm()?;
    realm.matches_resolved_analysis_input(input).then_some(())?;
    analysis.resolved_registry()?;
    let offset = segment.argv.first()?.span.start();
    let mut tokens = crate::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::from_image(&image),
        config,
        segment,
    );
    realm.stamp_original_tokens(&mut tokens);
    let binding = tokens.source_binding()?;
    let projection = if input.has_logical_source_name_context() {
        // Nested Logical bodies retain their actual complete source vector in
        // the tape even when no invocation/declaration point exists. Geometry
        // stays separate from the selected occupancy and formal checks below.
        realm
            .source_bindings_ref()
            .original_logical_source_command_at_in_source(input, &image, offset, config)?
    } else {
        binding.invocation_site()?.source.original_lexical_command(
            tokens.words(),
            offset,
            config,
        )?
    };
    let actual = projection.command();
    if !project_procedure_geometry_matches(actual, segment) {
        return None;
    }
    if projection.native_words().iter().any(|word| {
        word.executable_parts()
            .all_parts()
            .any(|part| !matches!(part.part, tcl_lexer::ExecutablePart::Text(_)))
    }) {
        return None;
    }
    if !crate::command_binding::SourceCommandBindings::original_source_prefix_arity_debts(
        realm.source_bindings_ref(),
        input,
        projection.native_words(),
    )?
    .is_empty()
    {
        return None;
    }
    let selected = select_project_procedure_header(
        (source, analysis, offset),
        &tokens,
        projection.native_words(),
        providers,
    )?;
    let declaration = selected.metadata.as_ref()?;
    // The selected foreign header supplies conditional source topology only.
    // Execution composition requires a proved target that this purpose never
    // grants. Preserve this already-checked full Written vector instead: alias
    // occupants, expansion and effectful operands were refused above.
    let effective = crate::registry_invocation::EffectiveCommandWords {
        words: tokens.words().to_vec(),
        origins: (0..tokens.words().len())
            .map(crate::registry_invocation::InvocationWordOrigin::Written)
            .collect(),
        binding_prefix: Vec::new(),
    };
    let arguments =
        project_procedure_argument_values(input, binding, &tokens, projection.native_words());
    let bindings = if input.has_logical_source_name_context() {
        selected
            .logical
            .as_ref()?
            .source_argument_bindings(arguments.len())?
    } else {
        let formals = selected.native_formals.as_ref()?;
        if project_procedure_has_duplicate_formals(formals) {
            return None;
        }
        formals.bindings(arguments.len()).ok()?
    };
    let operands = effective_operand_sources(
        segment,
        &tokens,
        &effective,
        &arguments,
        Some(projection.native_words()),
    )?;
    Some(OriginalProjectProcedureArguments {
        declaration,
        bindings,
        arguments,
        operands,
        input: input.clone(),
        image,
        config,
    })
}

fn select_project_procedure_header<'a>(
    call: (&str, &dyn BodyReport, u32),
    tokens: &crate::command_binding::ir::CommandTokens,
    native: &[tcl_lexer::NativeWord],
    providers: &'a [OriginalProjectProcedureRoles],
) -> Option<&'a ProcedureHeader> {
    let (source, analysis, offset) = call;
    let input = analysis.resolved_input()?;
    let registry = analysis.resolved_registry()?;
    let binding = tokens.source_binding()?;
    if providers
        .iter()
        .any(|provider| !provider.matches_declaring_owner())
    {
        return None;
    }
    let headers = providers
        .iter()
        .filter(|provider| provider.image != SourceImage::document(source))
        .flat_map(|provider| &provider.headers)
        .collect::<Vec<_>>();
    let selected = if input.has_logical_source_name_context() {
        let candidates = super::source_logical_command_candidates_at(source, analysis, offset)?;
        if candidates.has_earlier_unknown_mutations()
            || candidates.has_lookup_operand_effects()
            || candidates.original_words() != native
        {
            return None;
        }
        let mut selected = None;
        for slot in candidates.external_header_coordinates()? {
            let matches = headers
                .iter()
                .copied()
                .filter(|header| header.logical_slot.as_ref() == Some(slot))
                .collect::<Vec<_>>();
            if !matches.is_empty() {
                selected = Some(matches);
                break;
            }
        }
        selected?
    } else {
        let lookup = binding.original_static_head_lookup_for_tokens(tokens)?;
        lookup.matching_external_source_advice_publications(
            registry,
            headers.iter().map(|header| (&header.name, *header)),
        )?
    };
    let [selected] = selected.as_slice() else {
        return None;
    };
    Some(*selected)
}
