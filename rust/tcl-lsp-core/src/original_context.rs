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
use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{LexerConfig, SourceChannel};
use tcl_registry::facts::FactView;
use tcl_registry::model::ContextRegistry;

/// Currency of an editor query over the actual Document source channel.
/// Advice purpose is separate; this grants no execution, identity or editing.
pub(crate) struct CurrentSourceContext<'a> {
    config: LexerConfig,
    profile: &'static tcl_dialect::DialectProfile,
    registry: FactView<'a>,
    context: Arc<ContextRegistry>,
}

impl<'a> CurrentSourceContext<'a> {
    pub(crate) const fn config(&self) -> LexerConfig {
        self.config
    }
    pub(crate) const fn profile(&self) -> &'static tcl_dialect::DialectProfile {
        self.profile
    }
    pub(crate) const fn registry(&self) -> FactView<'a> {
        self.registry
    }
    pub(crate) fn context(&self) -> Arc<ContextRegistry> {
        self.context.clone()
    }

    pub(crate) fn capture(source: &str, analysis: &'a AnalysisResult) -> Option<Self> {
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
pub(crate) struct CurrentSourcePosition<'a> {
    current: CurrentSourceContext<'a>,
    source: &'a str,
    analysis: &'a AnalysisResult,
    offset: u32,
}

impl<'a> CurrentSourcePosition<'a> {
    pub(crate) fn capture(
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
    pub(crate) fn capture_variable(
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

    pub(crate) fn line_character(&self) -> (u32, u32) {
        let position =
            tcl_lexer::LineIndex::new_lsp(self.source).position_at_utf16(self.offset, self.source);
        (position.line, position.character.get())
    }

    pub(crate) const fn offset(&self) -> u32 {
        self.offset
    }
    pub(crate) const fn source(&self) -> &'a str {
        self.source
    }
    pub(crate) const fn analysis(&self) -> &'a AnalysisResult {
        self.analysis
    }
    pub(crate) const fn context(&self) -> &CurrentSourceContext<'a> {
        &self.current
    }
}
