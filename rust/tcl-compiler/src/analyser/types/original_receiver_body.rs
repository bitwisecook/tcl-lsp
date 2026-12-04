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

//! Original method source bodies without an allocated class or receiver frame.

use std::sync::Arc;
use tcl_binding::declarations::{ClassDef, OriginalSourceMethodMetadata};
use tcl_lexer::{NativeWord, SourceImage, Token};
use tcl_model::class_members::MemberSide;
use tcl_model::input::ResolvedAnalysisInput;

/// A selected original method declaration owns its borrowed literal body.
/// This receipt issues no runtime class, method, activation, namespace or cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceReceiverBodyDeclaration {
    method: Box<OriginalSourceMethodMetadata>,
    parameters: NativeWord,
    body: NativeWord,
    input: ResolvedAnalysisInput,
}
impl OriginalSourceReceiverBodyDeclaration {
    pub(crate) fn from_class_body(
        class: &ClassDef,
        body: &Token,
        parameters: Option<&Token>,
        input: ResolvedAnalysisInput,
        image: &SourceImage,
    ) -> Option<Arc<Self>> {
        // naming.tcloo.original-source-receiver-body-declaration
        // docs/design/analysis/name-resolution-proofs/tcloo-original-source-receiver-body-declaration.md
        let parameters = parameters?;
        let config = input.lexer_config();
        let mut candidates = class.original_members.declarations().filter(|method| {
            method.name_purpose() == tcl_registry::definer::DefinitionMemberNamePurpose::TclOoMethod
                && method.source_dialect().is_some()
                && method.body_word().is_some_and(|word| {
                    word.image() == image
                        && word.config() == config
                        && !word.group().expand
                        && word.tokens().contains(body)
                })
                && method.parameters_word().is_some_and(|word| {
                    word.image() == image
                        && word.config() == config
                        && !word.group().expand
                        && word.tokens().contains(parameters)
                })
        });
        let method = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        let parameters = method.parameters_word()?.clone();
        let body = method.body_word()?.clone();
        let span = body.content_span().ok()?;
        // This owner retains source script bytes, not an engine string or
        // executed receiver. Unicode source data does not require ASCII.
        let value = tcl_syntax::word_rules::original_static_word_unicode_value(&body)?;
        if image.bytes().get(span.as_range())? != value.as_slice() {
            return None;
        }
        Some(Arc::new(Self {
            method: Box::new(method.clone()),
            parameters,
            body,
            input,
        }))
    }

    /// Canonical selected method metadata, independent of a runtime allocation.
    #[must_use]
    pub fn method(&self) -> &OriginalSourceMethodMetadata {
        &self.method
    }
    /// Original declaration worker site; no dispatch point is fabricated.
    #[must_use]
    pub fn declaration_site(&self) -> &tcl_names::command::CommandAllocationSite {
        self.method.declaration().site()
    }
    /// Independently retained member side, without an entered receiver.
    #[must_use]
    pub fn side(&self) -> MemberSide {
        self.method.side()
    }
    /// Actual complete parameter-list source role, without installed formals.
    #[must_use]
    pub const fn parameters_word(&self) -> &NativeWord {
        &self.parameters
    }
    /// Actual borrowed literal script argument and its original delimiters.
    #[must_use]
    pub const fn body_word(&self) -> &NativeWord {
        &self.body
    }
    /// Exact immutable source, Registry, availability context and full grammar.
    #[must_use]
    pub const fn resolved_input(&self) -> &ResolvedAnalysisInput {
        &self.input
    }
    /// Same source channel/image and complete current analysis input.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, input: &ResolvedAnalysisInput) -> bool {
        self.input == *input
            && self.body.image() == image
            && self.parameters.image() == image
            && self.body.config() == input.lexer_config()
            && self.parameters.config() == input.lexer_config()
            && self.declaration_site().source.source_image() == image
    }
    /// A complete original invocation belongs to this exact borrowed body.
    /// Containment supplies source applicability only, never body execution.
    #[must_use]
    pub fn owns_invocation(&self, original: &[NativeWord], input: &ResolvedAnalysisInput) -> bool {
        let Ok(span) = self.body.content_span() else {
            return false;
        };
        !original.is_empty()
            && self.matches_source(self.body.image(), input)
            && original.iter().all(|word| {
                word.image() == self.body.image()
                    && word.config() == input.lexer_config()
                    && word.span().start() >= span.start()
                    && word.span().end() <= span.end()
            })
            && tcl_lexer::native_script_words_in(
                self.body.image().clone(),
                span,
                input.lexer_config(),
            )
            .is_ok_and(|plan| {
                plan.fatal_tail.is_none()
                    && plan
                        .commands
                        .iter()
                        .any(|command| command.words == original)
            })
    }
}
