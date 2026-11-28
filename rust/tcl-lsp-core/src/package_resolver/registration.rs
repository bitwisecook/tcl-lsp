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

//! Explicit standalone package-registration source data, without loading authority.

use tcl_lexer::{LexerConfig, NativeWord, SourceImage, Token};
use tcl_registry::CommandRegistry;

pub(super) struct Registration {
    name: Option<String>,
    version: Option<String>,
    body: usize,
    image: SourceImage,
    config: LexerConfig,
    registry: tcl_registry::RegistrySemanticKey,
    words: Vec<NativeWord>,
    local: Option<(String, Vec<Vec<Token>>)>,
    _premise: Option<
        std::sync::Arc<
            tcl_compiler::registry_invocation::source_structure::OriginalPackageIndexAdvertisement,
        >,
    >,
}

impl Registration {
    /// Reborrow this selected survey result only at its complete original script
    /// and word vector. It supplies no reached lookup or package installation.
    pub(super) fn advertisement(
        &self,
        source: &str,
        tokens: &[Vec<Token>],
        registry: &CommandRegistry,
        config: LexerConfig,
    ) -> Option<(&str, &str, usize)> {
        if let Some((text, shown)) = &self.local {
            if text != source
                || shown != tokens
                || self.config != config
                || self.registry != registry.snapshot().semantic_key()
            {
                return None;
            }
            return Some((self.name.as_deref()?, self.version.as_deref()?, self.body));
        }
        if self.image.bytes() != source.as_bytes()
            || self.config != config
            || self.registry != registry.snapshot().semantic_key()
            || self.words.len() != tokens.len()
            || self.words.iter().zip(tokens).any(|(word, tokens)| {
                word.image() != &self.image
                    || word.config() != config
                    || word.tokens() != tokens.as_slice()
            })
        {
            return None;
        }
        Some((self.name.as_deref()?, self.version.as_deref()?, self.body))
    }
}

/// Join callback presentation coordinates to the actual retained original vector.
/// No Document reconstruction, source-channel conversion or inverse identity.
pub(super) fn select_original_advertisement(
    source: &str,
    tokens: &[Vec<Token>],
    image: &SourceImage,
    region: tcl_lexer::Span,
    registry: &CommandRegistry,
    config: LexerConfig,
    premise: std::sync::Arc<
        tcl_compiler::registry_invocation::source_structure::OriginalPackageIndexAdvertisement,
    >,
) -> Option<Registration> {
    use tcl_compiler::registry_invocation::source_structure::OriginalRegistrySource;
    let OriginalRegistrySource::SourceTransitions(advice) = premise.words().source() else {
        return None;
    };
    let original = advice.original_words();
    let source_end = u32::try_from(source.len()).ok()?;
    if image.try_text().ok()?.get(region.as_range())? != source
        || original.len() != tokens.len()
        || original.iter().zip(tokens).any(|(word, shown)| {
            word.image() != image
                || word.config() != config
                || word.span().start() < region.start()
                || word.span().end() > region.end()
                || word.tokens().len() != shown.len()
                || word.tokens().iter().zip(shown).any(|(actual, shown)| {
                    shown.span.end() > source_end
                        || actual.kind != shown.kind
                        || actual.content_offset != shown.content_offset
                        || Some(actual.span.start())
                            != region.start().checked_add(shown.span.start())
                        || Some(actual.span.end()) != region.start().checked_add(shown.span.end())
                })
        })
    {
        return None;
    }
    Some(Registration {
        name: premise.name().filter(|value| !value.contains('\0')),
        version: premise.version().filter(|value| !value.contains('\0')),
        body: premise.body_argument().checked_add(1)?,
        image: image.clone(),
        config,
        registry: registry.snapshot().semantic_key(),
        words: original.to_vec(),
        local: Some((source.to_owned(), tokens.to_vec())),
        _premise: Some(premise),
    })
}
