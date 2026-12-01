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

//! Diagnostic-only ordering evidence for an overwritten original local store.
//!
//! This projection leaves command dispatch, observer schedules and executable
//! stores unchanged. It is not a dead-store elimination or replay contract.

use super::InvocationMetadataContext;
use crate::ir::CommandTokens;
use crate::var_resolve::ContentsOrigin;
use tcl_names::command::CommandAllocationSite;
use tcl_names::place::{CellGeneration, CellOwner, Place, PlaceKind};
use tcl_registry::CommandRegistry;
use tcl_source::words::WordExpr;

/// Original declared setter ordering, independent of physical store entry.
/// No cell, contents version, successful completion or edit escapes this type.
pub(crate) struct ConditionalDeclaredLocalOverwriteAdvice {
    first: CommandAllocationSite,
    next: CommandAllocationSite,
    name: String,
    target: tcl_lexer::Span,
}

impl ConditionalDeclaredLocalOverwriteAdvice {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn target(&self) -> tcl_lexer::Span {
        self.target
    }

    pub(crate) fn owns_source(&self, source: &tcl_lexer::SourceImage) -> bool {
        self.first.source == self.next.source
            && self.first.offset < self.next.offset
            && matches!(self.first.source.kind(), tcl_names::origin::SourceOriginKind::Authored(image) if image == source)
    }
}

/// The declaration graph owns adjacency, native setter operands and prefix
/// availability. This adapter exposes only explicitly conditional warnings.
pub(crate) fn conditional_declared_overwrite_advice(
    report: &crate::command_binding::DeclarationFlowReport,
) -> impl Iterator<Item = ConditionalDeclaredLocalOverwriteAdvice> + '_ {
    report
        .conditional_overwrite_occurrences()
        .map(
            |(first, next, name, target)| ConditionalDeclaredLocalOverwriteAdvice {
                first: first.clone(),
                next: next.clone(),
                name: name.to_owned(),
                target,
            },
        )
}

/// An original literal local setter with no read in its complete conditional
/// native declaration layout. Runtime callback and observation alternatives
/// remain present, so this receipt permits only a conditional warning.
pub(crate) struct ConditionalUnreadLocalStoreAdvice {
    site: CommandAllocationSite,
    name: String,
}

impl ConditionalUnreadLocalStoreAdvice {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn owns(&self, tokens: &CommandTokens) -> bool {
        tokens
            .source_binding
            .as_ref()
            .and_then(|binding| binding.invocation_site())
            == Some(&self.site)
    }
}

/// Require an unobserved original setter and a complete declaration graph.
/// Explicit reads, aliases, unknown command/script paths and dynamic read
/// operands withdraw this diagnostic projection. It changes no liveness or
/// dead-store removal permission.
pub(crate) fn conditional_unread_local_store_advice(
    registry: &CommandRegistry,
    context: Option<InvocationMetadataContext<'_>>,
    tokens: &CommandTokens,
    report: &crate::command_binding::DeclarationFlowReport,
) -> Option<ConditionalUnreadLocalStoreAdvice> {
    if tokens.synthetic.is_some() {
        return None;
    }
    let binding = tokens.source_binding.as_ref()?;
    if !binding.unobserved_native_dispatch() {
        return None;
    }
    let place = original_literal_store(registry, context, tokens)?;
    let site = binding.invocation_site()?;
    report
        .local_store_may_be_unread(site, &place.name)
        .then(|| ConditionalUnreadLocalStoreAdvice {
            site: site.clone(),
            name: place.name,
        })
}

/// Two unobserved original setters on one physical local cell. Private
/// construction retains the exact source-instance order and intervening
/// contents origin; a later read of the second value cannot read the first.
pub(crate) struct OverwrittenLocalStoreAdvice {
    first: CommandAllocationSite,
    next: CommandAllocationSite,
    place: Place,
}

impl OverwrittenLocalStoreAdvice {
    /// Diagnostic target. This grants no executable removal of either setter.
    pub(crate) fn name(&self) -> &str {
        &self.place.name
    }

    pub(crate) fn owns(&self, first: &CommandTokens, next: &CommandTokens) -> bool {
        first
            .source_binding
            .as_ref()
            .and_then(|b| b.invocation_site())
            == Some(&self.first)
            && next
                .source_binding
                .as_ref()
                .and_then(|b| b.invocation_site())
                == Some(&self.next)
    }
}

/// Project adjacent original setter observations. Missing dispatch, source,
/// physical origin or object-effect evidence declines rather than inventing
/// an observer-free interval. Callers must additionally prove adjacency in
/// their original statement sequence, without crossing a branch or callback.
pub(crate) fn overwritten_local_store_advice(
    registry: &CommandRegistry,
    context: Option<InvocationMetadataContext<'_>>,
    first: &CommandTokens,
    next: &CommandTokens,
) -> Option<OverwrittenLocalStoreAdvice> {
    overwrite_interval(registry, context, first, next, true)
}

/// A local overwrite if native object conversion and release hooks do not
/// observe the intermediate value. Runtime callback uncertainty stays open;
/// only a diagnostic phrased as a possible overwrite may consume this type.
pub(crate) struct ConditionalOverwrittenLocalStoreAdvice(OverwrittenLocalStoreAdvice);

impl ConditionalOverwrittenLocalStoreAdvice {
    pub(crate) fn name(&self) -> &str {
        self.0.name()
    }

    pub(crate) fn owns(&self, first: &CommandTokens, next: &CommandTokens) -> bool {
        self.0.owns(first, next)
    }
}

/// Preserve original source, dispatch, physical cell and contents-order
/// requirements while retaining the explicit object-callback condition.
pub(crate) fn conditional_overwritten_local_store_advice(
    registry: &CommandRegistry,
    context: Option<InvocationMetadataContext<'_>>,
    first: &CommandTokens,
    next: &CommandTokens,
) -> Option<ConditionalOverwrittenLocalStoreAdvice> {
    overwrite_interval(registry, context, first, next, false)
        .map(ConditionalOverwrittenLocalStoreAdvice)
}

fn overwrite_interval(
    registry: &CommandRegistry,
    context: Option<InvocationMetadataContext<'_>>,
    first: &CommandTokens,
    next: &CommandTokens,
    closed_object_effects: bool,
) -> Option<OverwrittenLocalStoreAdvice> {
    if first.synthetic.is_some() || next.synthetic.is_some() {
        return None;
    }
    let first_binding = first.source_binding.as_ref()?;
    let next_binding = next.source_binding.as_ref()?;
    let first_site = first_binding.invocation_site()?;
    let next_site = next_binding.invocation_site()?;
    if first_site.source != next_site.source
        || first_site.offset >= next_site.offset
        || first_binding.variable_frame != next_binding.variable_frame
        || !original_gap_is_empty(first, next)
        || !first_binding.unobserved_native_dispatch()
        || !next_binding.unobserved_native_dispatch()
        || (closed_object_effects
            && (!first_binding.object_callback_effects_closed()
                || !next_binding.object_callback_effects_closed()))
    {
        return None;
    }
    let first_place = original_literal_store(registry, context, first)?;
    let next_place = original_literal_store(registry, context, next)?;
    let mut published = first_place.cell.clone()?;
    let next_cell = next_place.cell.as_ref()?;
    if published.generation == CellGeneration::Incoming
        && next_cell.generation == CellGeneration::After(first_site.offset)
    {
        published.generation = next_cell.generation;
    }
    if &published != next_cell
        || first_place.name != next_place.name
        || next_binding.variable_context.contents_origin(&next_place)
            != ContentsOrigin::WrittenAt(first_site.offset)
        || next_binding
            .variable_context
            .contents_stock_literal_object_at(&next_place, registry)
            .is_none()
    {
        return None;
    }
    Some(OverwrittenLocalStoreAdvice {
        first: first_site.clone(),
        next: next_site.clone(),
        place: first_place,
    })
}

fn original_literal_store(
    registry: &CommandRegistry,
    context: Option<InvocationMetadataContext<'_>>,
    tokens: &CommandTokens,
) -> Option<Place> {
    let context = context?;
    let binding = tokens.source_binding.as_ref()?;
    if let Some(input) = context.source_analysis_input()
        && binding
            .original_lexer_config_for_tokens(tokens)?
            .normalized()
            != input.lexer_config().normalized()
    {
        return None;
    }
    let normal =
        super::normal_transfer_invocation_with_metadata_context(registry, Some(context), tokens)?;
    if normal.stored_value_argument()? != 1 || normal.written_argument(1)? != 1 {
        return None;
    }
    let word = normal.stored_value_word(&binding.variable_context, registry)?;
    if !matches!(
        word,
        WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
    ) {
        return None;
    }
    normal.stored_value_literal(&binding.variable_context, registry)?;
    let places = normal.mutation_places(&binding.variable_context, registry);
    let [place] = places.as_slice() else {
        return None;
    };
    let cell = place.cell.as_ref()?;
    if place.kind != PlaceKind::Scalar
        || place.is_global()
        || place.dynamic
        || place.observed
        || !matches!(cell.owner, CellOwner::Activation(_))
        || cell.generation == CellGeneration::Unknown
    {
        return None;
    }
    Some(place.clone())
}

fn original_gap_is_empty(first: &CommandTokens, next: &CommandTokens) -> bool {
    let Some(binding) = first.source_binding.as_ref() else {
        return false;
    };
    let Some(site) = binding.invocation_site() else {
        return false;
    };
    let Some(next_site) = next
        .source_binding
        .as_ref()
        .and_then(|b| b.invocation_site())
    else {
        return false;
    };
    let Some(end) = first.words().last().map(|word| word.source().span.end()) else {
        return false;
    };
    let image = site.source.source_image();
    let Some(gap) = image.bytes().get(end as usize..next_site.offset as usize) else {
        return false;
    };
    let Some(dialect) = binding.variable_context.invocation_dialect else {
        return false;
    };
    let gap = tcl_lexer::SourceImage::from_bytes(gap, image.channel());
    tcl_lexer::Lexer::with_source_map(
        gap.source_map(),
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
    )
    .tokenise_all()
    .is_ok_and(|tokens| {
        tokens.iter().all(|token| {
            matches!(
                token.kind,
                tcl_lexer::TokenType::Sep
                    | tcl_lexer::TokenType::Eol
                    | tcl_lexer::TokenType::Comment,
            )
        })
    })
}
