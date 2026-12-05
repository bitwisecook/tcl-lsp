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

//! Current complete source and metadata, independently of a consumer's purpose.

use std::sync::Arc;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::{LexerConfig, SourceChannel};
use tcl_registry::facts::FactView;
use tcl_registry::model::ContextRegistry;

/// Currency of an editor query over the actual Document source channel.
/// Advice purpose is separate; this grants no execution, identity or editing.
pub struct CurrentSourceContext<'a> {
    config: LexerConfig,
    profile: &'static tcl_dialect::DialectProfile,
    registry: FactView<'a>,
    context: Arc<ContextRegistry>,
}

impl<'a> CurrentSourceContext<'a> {
    #[must_use]
    pub const fn config(&self) -> LexerConfig {
        self.config
    }
    #[must_use]
    pub const fn profile(&self) -> &'static tcl_dialect::DialectProfile {
        self.profile
    }
    #[must_use]
    pub const fn registry(&self) -> FactView<'a> {
        self.registry
    }
    #[must_use]
    pub fn context(&self) -> Arc<ContextRegistry> {
        self.context.clone()
    }

    pub fn capture(source: &str, analysis: &'a AnalysisResult) -> Option<Self> {
        let input = analysis.resolved_input.as_ref()?;
        let config = analysis.body_lexer_config?;
        let realm = analysis.retained_command_realm()?;
        let image = realm.original_source_image()?;
        if image.channel() != SourceChannel::Document
            || image.bytes() != source.as_bytes()
            || input.lexer_config() != config
            || !analysis.matches_original_source_image(image, config)
            || !realm.matches_resolved_analysis_input(input)
        {
            return None;
        }
        Some(Self {
            config,
            profile: analysis.resolved_profile()?,
            registry: analysis.resolved_registry()?,
            context: input.context_registry(),
        })
    }
}

/// Exact readonly selection position in one retained current Document source.
/// A clamped line/column or surrogate interior cannot select another occurrence.
/// This supplies no declaration, lookup, frame, source absence or edit authority.
pub struct CurrentSourcePosition<'a> {
    current: CurrentSourceContext<'a>,
    source: &'a str,
    analysis: &'a AnalysisResult,
    offset: u32,
}

impl<'a> CurrentSourcePosition<'a> {
    pub fn capture(
        source: &'a str,
        analysis: &'a AnalysisResult,
        line: u32,
        character: u32,
    ) -> Option<Self> {
        let current = CurrentSourceContext::capture(source, analysis)?;
        let index = tcl_lexer::LineIndex::new_lsp(source);
        let offset = index.offset_at_utf16(line, tcl_lexer::Utf16Col::new(character), source);
        let position = index.position_at_utf16(offset, source);
        if position.line != line || position.character.get() != character {
            return None;
        }
        Some(Self {
            current,
            source,
            analysis,
            offset,
        })
    }

    /// A caret exactly after a complete original variable word may select its
    /// last name character. Current right-hand roots, literal tails, malformed
    /// words and invalid UTF-16 positions cannot borrow this affinity.
    pub fn capture_variable(
        source: &'a str,
        analysis: &'a AnalysisResult,
        line: u32,
        character: u32,
    ) -> Option<Self> {
        let mut position = Self::capture(source, analysis, line, character)?;
        if let Some(offset) = position.variable_word_end_offset() {
            position.offset = offset;
        }
        Some(position)
    }

    fn variable_word_end_offset(&self) -> Option<u32> {
        let image = tcl_lexer::SourceImage::document(self.source);
        let config = self.current.config();
        if self
            .analysis
            .original_variable_root_in_source(&image, config, self.offset)
            .is_some()
            || self
                .analysis
                .original_variable_symbol_conflicts
                .iter()
                .any(|span| span.start() <= self.offset && self.offset < span.end())
        {
            return None;
        }
        let prefix = self.source.get(..usize::try_from(self.offset).ok()?)?;
        let previous = prefix.chars().next_back()?;
        let previous_offset = self
            .offset
            .checked_sub(u32::try_from(previous.len_utf8()).ok()?)?;
        let root =
            self.analysis
                .original_variable_root_in_source(&image, config, previous_offset)?;
        crate::source_structure::original_variable_word_end(
            self.source,
            self.analysis,
            root,
            self.offset,
        )?;
        let name = root.name_span()?;
        let last = self
            .source
            .get(name.as_range())?
            .char_indices()
            .next_back()?
            .0;
        let offset = name.start().checked_add(u32::try_from(last).ok()?)?;
        (self
            .analysis
            .original_variable_root_in_source(&image, config, offset)
            == Some(root))
        .then_some(offset)
    }

    #[must_use]
    pub fn line_character(&self) -> (u32, u32) {
        let position =
            tcl_lexer::LineIndex::new_lsp(self.source).position_at_utf16(self.offset, self.source);
        (position.line, position.character.get())
    }

    #[must_use]
    pub const fn offset(&self) -> u32 {
        self.offset
    }
    #[must_use]
    pub const fn source(&self) -> &'a str {
        self.source
    }
    #[must_use]
    pub const fn analysis(&self) -> &'a AnalysisResult {
        self.analysis
    }
    #[must_use]
    pub const fn context(&self) -> &CurrentSourceContext<'a> {
        &self.current
    }
}

/// Exact source/configuration/Registry currency and selected declaration advice.
/// This readonly invalidation context supplies no lookup, publication, Normal
/// completion, execution frame or native command-table capability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceDiagnosticSourceContext {
    image: tcl_lexer::SourceImage,
    config: tcl_lexer::LexerConfig,
    registry: tcl_registry::RegistrySemanticKey,
    original_names: bool,
}

impl WorkspaceDiagnosticSourceContext {
    /// Retain complete source/configuration, Registry identity and advice mode.
    /// This readonly currency does not issue a lookup or native capability.
    #[must_use]
    pub fn for_analysis(analysis: &AnalysisResult) -> Option<Self> {
        let config = analysis.body_lexer_config?;
        let registry = analysis.resolved_registry()?.snapshot().semantic_key();
        let image = analysis
            .retained_command_realm()?
            .original_source_image()?
            .clone();
        analysis
            .matches_original_source_image(&image, config)
            .then_some(Self {
                image,
                config,
                registry,
                original_names: !analysis.allows_lexical_declaration_advice(),
            })
    }
    /// Complete actual source bytes and input channel retained at ingress.
    #[must_use]
    pub fn image(&self) -> &tcl_lexer::SourceImage {
        &self.image
    }
    /// Full scanner configuration, without profile-name reconstruction.
    #[must_use]
    pub const fn config(&self) -> tcl_lexer::LexerConfig {
        self.config
    }
    /// Independently selected original versus logical compatibility advice.
    #[must_use]
    pub const fn uses_original_names(&self) -> bool {
        self.original_names
    }

    /// Command facts under the exact retained scanner configuration and registry.
    #[must_use]
    pub fn registry_for_input<'a>(
        &self,
        input: &'a tcl_model::input::ResolvedAnalysisInput,
    ) -> Option<FactView<'a>> {
        let registry = input.borrowed_context_registry().commands().as_ref();
        (input.lexer_config() == self.config && registry.snapshot().semantic_key() == self.registry)
            .then_some(registry.facts())
    }
}
