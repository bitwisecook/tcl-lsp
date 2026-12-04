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

//! Original body word geometry survives unavailable command selection.

use super::{
    AdviceInvocationContext, AdviceNamingPolicy, OriginalSourceCatalogueBody,
    OriginalSourceTransitionAdviceTape,
};
use std::sync::Arc;
use tcl_lexer::{NativeWord, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_names::origin::SourceOriginId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OriginalLogicalBodyWords {
    origin: Arc<SourceOriginId>,
    input: ResolvedAnalysisInput,
    body: OriginalSourceCatalogueBody,
    original: Arc<[NativeWord]>,
}
impl OriginalLogicalBodyWords {
    fn capture(
        context: &AdviceInvocationContext<'_>,
        original: &[NativeWord],
        body: OriginalSourceCatalogueBody,
    ) -> Option<Self> {
        let AdviceNamingPolicy::Logical(input) = context.policy else {
            return None;
        };
        let head = original.first()?;
        if input.lexer_config() != context.config
            || !std::ptr::eq(input.borrowed_context_registry(), context.context)
            || head.image() != context.origin.source_image()
            || !body.matches_source(head.image(), context.config)
            || !body.matches_context(context.context)
            || head.span().start() < body.content_span().start()
            || original.last()?.span().end() > body.content_span().end()
            || original
                .iter()
                .any(|word| word.image() != head.image() || word.config() != context.config)
        {
            return None;
        }
        Some(Self {
            origin: Arc::clone(context.origin),
            input: input.clone(),
            body,
            original: Arc::from(original),
        })
    }
    pub(super) fn original_words(
        &self,
        origin: &Arc<SourceOriginId>,
        input: &ResolvedAnalysisInput,
    ) -> Option<&[NativeWord]> {
        if !Arc::ptr_eq(&self.origin, origin)
            || &self.input != input
            || !input.has_logical_source_name_context()
            || !self
                .body
                .matches_source(origin.source_image(), input.lexer_config())
            || !self.body.matches_context(input.borrowed_context_registry())
            || self.original.iter().any(|word| {
                word.image() != origin.source_image() || word.config() != input.lexer_config()
            })
        {
            return None;
        }
        Some(&self.original)
    }

    pub(super) fn original_member_body(
        &self,
        origin: &Arc<SourceOriginId>,
        input: &ResolvedAnalysisInput,
    ) -> Option<Arc<crate::registry_invocation::OriginalSourceDefinitionMemberScriptBody>> {
        self.original_words(origin, input)?;
        let OriginalSourceCatalogueBody::Member(body) = &self.body else {
            return None;
        };
        body.receiver_grammar(input.borrowed_context_registry())?;
        Some(Arc::clone(body))
    }

    fn original_word(
        &self,
        origin: &Arc<SourceOriginId>,
        input: &ResolvedAnalysisInput,
        span: Span,
    ) -> Option<(NativeWord, u32)> {
        let original = self.original_words(origin, input)?;
        let mut words = original.iter().filter(|word| {
            word.span() == span
                || word
                    .tokens()
                    .first()
                    .is_some_and(|token| token.span == span)
        });
        let word = words.next()?;
        words
            .next()
            .is_none()
            .then_some((word.clone(), self.original.first()?.span().start()))
    }
}
impl OriginalSourceTransitionAdviceTape {
    pub(super) fn retain_logical_body_words(
        &mut self,
        context: &AdviceInvocationContext<'_>,
        original: &[NativeWord],
        body: OriginalSourceCatalogueBody,
    ) {
        let Some(receipt) = OriginalLogicalBodyWords::capture(context, original, body) else {
            return;
        };
        let Some(head) = original.first() else {
            return;
        };
        super::source_class::merge_receipt(
            &mut self.logical_body_words,
            head.span().start(),
            Some(receipt),
        );
    }
    pub(super) fn logical_body_original_word_at_span(
        &self,
        origin: &Arc<SourceOriginId>,
        input: &ResolvedAnalysisInput,
        span: Span,
    ) -> Option<(NativeWord, u32)> {
        let mut selected = None;
        for (&offset, receipt) in &self.logical_body_words {
            let receipt = receipt.as_ref()?;
            if receipt.original.first()?.span().start() != offset {
                return None;
            }
            let Some(current) = receipt.original_word(origin, input, span) else {
                continue;
            };
            if selected
                .as_ref()
                .is_some_and(|previous| previous != &current)
            {
                return None;
            }
            selected = Some(current);
        }
        selected
    }
}
