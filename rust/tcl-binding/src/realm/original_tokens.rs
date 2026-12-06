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

//! Bounded original command preparation under one immutable retained realm.

use crate::command_binding::SourceOriginLexical;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tcl_lexer::{LexerConfig, SourceImage, SourceMap, Token};

use super::CommandBindingRealm;
use crate::command_binding::ir::CommandTokens;

const MAX_RETAINED_COMMANDS: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OriginalCommandTokenKey {
    image: SourceImage,
    config: LexerConfig,
    offset: u32,
    representatives: Vec<Token>,
}

/// Clones belong to the same immutable interpretation and may share derived
/// tokens. A newly constructed realm receives an independent bounded cache.
#[derive(Debug, Clone, Default)]
pub(super) struct OriginalCommandTokenCache {
    entries: Arc<Mutex<HashMap<OriginalCommandTokenKey, Option<Arc<CommandTokens>>>>>,
}

impl OriginalCommandTokenCache {
    pub(super) fn clear(&self) {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    fn get_or_prepare(
        &self,
        key: OriginalCommandTokenKey,
        prepare: impl FnOnce() -> Option<Arc<CommandTokens>>,
    ) -> Option<Arc<CommandTokens>> {
        // Implementation contract: naming.source.original-command-token-memo
        // docs/design/analysis/name-resolution-proofs/original-command-token-memo.md
        if let Some(retained) = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key)
            .cloned()
        {
            return retained;
        }
        // Preparation calls the ordinary lookup owners without retaining a lock.
        let prepared = prepare();
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(retained) = entries.get(&key) {
            return retained.clone();
        }
        if entries.len() < MAX_RETAINED_COMMANDS {
            entries.insert(key, prepared.clone());
        }
        prepared
    }
}

impl CommandBindingRealm {
    /// Reborrow the real representative tokens from the exact original word
    /// projection. Compatibility spans and kinds cannot create a token owner.
    pub(crate) fn retained_original_tokens_for_command(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        offset: u32,
        tokens: &CommandTokens,
    ) -> Option<Arc<CommandTokens>> {
        if tokens.synthetic.is_some() || !self.matches_original_source_image(image, config) {
            return None;
        }
        let origin = self.bindings.source_origin()?;
        let original = origin.original_lexical_command(tokens.words(), offset, config)?;
        let command = original.command();
        if tokens.argv.len() != command.argv.len()
            || tokens.argv_kinds.len() != command.argv.len()
            || tokens
                .argv
                .iter()
                .zip(&command.argv)
                .any(|(span, token)| *span != token.span)
            || tokens
                .argv_kinds
                .iter()
                .zip(&command.argv)
                .any(|(kind, token)| *kind != token.kind)
        {
            return None;
        }
        self.retained_original_tokens(image, config, offset, &command.argv)
    }

    /// Retain the existing original lexical preparation and source stamping
    /// under this immutable realm. Complete image/channel, full config, site
    /// and representative tokens distinguish queries; no reporting name,
    /// digest-only identity or newly inferred entry replaces those inputs.
    pub fn retained_original_tokens(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        offset: u32,
        representatives: &[Token],
    ) -> Option<Arc<CommandTokens>> {
        // Implementation contract: naming.source.original-command-token-memo
        // docs/design/analysis/name-resolution-proofs/original-command-token-memo.md
        let key = OriginalCommandTokenKey {
            image: image.clone(),
            config,
            offset,
            representatives: representatives.to_vec(),
        };
        self.original_tokens.get_or_prepare(key, || {
            #[cfg(debug_assertions)]
            let started = tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_SOURCE_PHASES")
                .is_some()
                .then(std::time::Instant::now);
            let source_map = SourceMap::from_image(image);
            let end = if let Some(last) = representatives.last() {
                tcl_lexer::word_span(&source_map, *last).end()
            } else {
                self.original_zero_argument_head_end(image, config, offset)?
            };
            let text = image.try_text().ok()?.get(offset as usize..end as usize)?;
            // This is an original command slice, including at site zero.
            // Its file prologue has already been handled by the parent producer.
            let segmented = tcl_source::segment::segment_commands_with_offset_and_config(
                text,
                offset,
                config.nested(),
            )
            .into_iter()
            .next()?;
            let mut tokens = CommandTokens::from_segmented(&source_map, config, &segmented);
            self.stamp_original_tokens(&mut tokens);
            #[cfg(debug_assertions)]
            if let Some(started) = started {
                use crate::command_binding::ir_facts::CommandTokensBinding;

                eprintln!(
                    "ANALYSER_TOKEN_PREPARE bytes={} site={offset} ms={} nested={}",
                    image.bytes().len(),
                    started.elapsed().as_millis(),
                    tokens.nested_bindings().len()
                );
            }
            Some(Arc::new(tokens))
        })
    }
    /// An empty written-argument vector still has one original head. The
    /// positioned whole source owner supplies its extent, never a captured
    /// prefix or an arbitrary later word in a reconstructed argv.
    fn original_zero_argument_head_end(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        offset: u32,
    ) -> Option<u32> {
        self.source_bindings_ref()
            .matches_original_source_image(image, config)
            .then_some(())?;
        let binding = self.invocation_at_source("", offset);
        let (command, tokens) = binding.original_recorded_command()?;
        if command.argv.len() != 1 || command.argv.first()?.span.start() != offset {
            return None;
        }
        let original = crate::registry_invocation::original_native_compiler_words(
            image,
            tokens.words(),
            offset,
            config,
        )?;
        (original.len() == 1).then(|| original[0].span().end())
    }
}
