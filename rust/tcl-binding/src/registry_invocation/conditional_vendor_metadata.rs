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

//! Hosted conditional source roles share the catalogue barrier owner.

use super::VendorRegistryInvocationShape;
use super::source_structure::{trace_remote_source_flag, trace_remote_source_option};
use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::{VendorCatalogueSourceCandidate, VendorCatalogueSourceObligation};
use crate::signature_scan::vendor_name::VendorSourceNameInput;
use tcl_lexer::{LexerConfig, NativeWord, SourceImage};
use tcl_registry::model::ContextRegistry;

/// Authored hosted Registry shape with explicit source applicability obligations.
/// This is suitable for MAY source advice only, not handler effects or execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalConditionalVendorRegistryMetadata {
    catalogue: VendorCatalogueSourceCandidate,
    shape: VendorRegistryInvocationShape,
    authored_barriers: super::VendorSourceCatalogueBarriers,
}
impl OriginalConditionalVendorRegistryMetadata {
    /// Actual full context and purpose-selected hosted source schema.
    #[must_use]
    pub const fn shape(&self) -> &VendorRegistryInvocationShape {
        &self.shape
    }
    /// Separately retained source-written barriers and unknown mutation
    /// residuals. Neither supplies a current runtime publication or Native slot.
    #[must_use]
    pub const fn authored_barriers(&self) -> &super::VendorSourceCatalogueBarriers {
        &self.authored_barriers
    }

    /// Authored coordinate and unknown/alternate applicability obligations.
    #[must_use]
    pub fn obligations(&self) -> &[VendorCatalogueSourceObligation] {
        self.catalogue.obligations()
    }
    /// Separate vendor source coordinates, without a native slot projection.
    #[must_use]
    pub const fn catalogue(&self) -> &VendorCatalogueSourceCandidate {
        &self.catalogue
    }
    /// Exact source/channel and full configuration correspondence.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, config: LexerConfig) -> bool {
        self.catalogue.matches_source(image, config)
    }
    /// Same independently selected Registry semantic store.
    #[must_use]
    pub fn matches_registry(&self, registry: tcl_registry::facts::FactView<'_>) -> bool {
        self.catalogue.matches_registry(registry)
    }
}
/// Guard hosted source metadata with the same cell-barrier classifier used by
/// Native source cards, while retaining vendor input and coordinate purposes.
#[must_use]
pub fn original_conditional_vendor_registry_metadata(
    context: &ContextRegistry,
    tokens: &CommandTokens,
    head: &VendorSourceNameInput,
    original: &[NativeWord],
) -> Option<OriginalConditionalVendorRegistryMetadata> {
    let shape = trace_remote_source_option(
        "metadata.shape",
        tokens.argv.first().map(|word| word.start()),
        super::vendor_registry_invocation_shape(context, head, original),
    )?;
    let catalogue = trace_remote_source_option(
        "metadata.lookup_catalogue",
        tokens.argv.first().map(|word| word.start()),
        tokens
            .source_binding()?
            .original_vendor_catalogue_source_candidate(
                tokens,
                head,
                original,
                context.commands().facts(),
            ),
    )?;
    if !trace_remote_source_flag(
        "metadata.catalogue_shape",
        tokens.argv.first().map(|word| word.start()),
        catalogue.command() == shape.command(),
    ) {
        return None;
    }
    let authored_barriers = trace_remote_source_option(
        "metadata.prefix_barriers",
        tokens.argv.first().map(|word| word.start()),
        super::vendor_source_barriers::capture(
            context,
            head,
            &trace_remote_source_option(
                "metadata.prefixes",
                tokens.argv.first().map(|word| word.start()),
                catalogue.selected_source_prefixes(),
            )?,
        ),
    )?;
    Some(OriginalConditionalVendorRegistryMetadata {
        catalogue,
        shape,
        authored_barriers,
    })
}

/// Genuine retained occurrence, optionally beneath an independently selected
/// original script body. Unavailable child lookup stays an explicit premise.
#[must_use]
pub fn original_vendor_occurrence_registry_metadata(
    context: &ContextRegistry,
    tokens: &CommandTokens,
    occurrence: &crate::signature_scan::vendor_name::VendorSourceNameOccurrence,
) -> Option<OriginalConditionalVendorRegistryMetadata> {
    let binding = trace_remote_source_option(
        "metadata.binding",
        tokens.argv.first().map(|word| word.start()),
        tokens.source_binding(),
    )?;
    let body = trace_remote_source_option(
        "metadata.body_origin",
        tokens.argv.first().map(|word| word.start()),
        occurrence.body_origin(),
    );
    if body.is_some_and(|body| {
        !trace_remote_source_flag(
            "metadata.current_child",
            tokens.argv.first().map(|word| word.start()),
            body.matches_child(context, occurrence.original_words()),
        )
    }) {
        return None;
    }
    let mut metadata = if trace_remote_source_flag(
        "metadata.lookup_state_present",
        tokens.argv.first().map(|word| word.start()),
        binding.lookup_state.is_some(),
    ) {
        // A present lookup cannot fall through when its own cell classifier
        // rejects the descriptor. The script receipt supplies no other table.
        trace_remote_source_option(
            "metadata.lookup_classifier",
            tokens.argv.first().map(|word| word.start()),
            original_conditional_vendor_registry_metadata(
                context,
                tokens,
                occurrence.name_input(),
                occurrence.original_words(),
            ),
        )?
    } else {
        let body = body?;
        let shape = trace_remote_source_option(
            "metadata.shape",
            tokens.argv.first().map(|word| word.start()),
            super::vendor_registry_invocation_shape(
                context,
                occurrence.name_input(),
                occurrence.original_words(),
            ),
        )?;
        let catalogue = trace_remote_source_option(
            "metadata.body_catalogue",
            tokens.argv.first().map(|word| word.start()),
            binding.original_vendor_script_body_source_candidate(
                context,
                tokens,
                &shape,
                occurrence.site(),
                body,
            ),
        )?;
        let authored_barriers = trace_remote_source_option(
            "metadata.prefix_barriers",
            tokens.argv.first().map(|word| word.start()),
            super::vendor_source_barriers::capture(
                context,
                occurrence.name_input(),
                &trace_remote_source_option(
                    "metadata.prefixes",
                    tokens.argv.first().map(|word| word.start()),
                    catalogue.selected_source_prefixes(),
                )?,
            ),
        )?;
        OriginalConditionalVendorRegistryMetadata {
            catalogue,
            shape,
            authored_barriers,
        }
    };
    if let Some(body) = body {
        metadata.catalogue.retain_script_body_origin(body);
        metadata.authored_barriers = trace_remote_source_option(
            "metadata.body_barriers",
            tokens.argv.first().map(|word| word.start()),
            super::vendor_source_barriers::capture_in_script_body(
                context,
                occurrence.name_input(),
                &trace_remote_source_option(
                    "metadata.retained_prefixes",
                    tokens.argv.first().map(|word| word.start()),
                    metadata.catalogue.selected_source_prefixes(),
                )?,
                body,
            ),
        )?;
    }
    Some(metadata)
}
