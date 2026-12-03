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

//! Editor token projection for a document with independently classified regions.

use std::ops::Range;

use tcl_dialect::DialectProfile;
use tcl_ide_model::positions::LspRange;
use tcl_lexer::{LineIndex, Span};
use tcl_registry::facts::FactView;

use super::emission::{Entry, encode_entries, push_object_token, push_span_entries};
use super::{SemanticTokens, TokenHighlighter, WorkspaceTokenFacts, collect_entries};

pub use super::legend::TokenKind;

/// Project source classifications and embedded Tcl onto one editor document.
pub struct SemanticTokenProjection<'a> {
    source: &'a str,
    lines: LineIndex,
    entries: Vec<Entry>,
    highlighter: TokenHighlighter<'a>,
}

impl<'a> SemanticTokenProjection<'a> {
    #[must_use]
    pub fn new(source: &'a str) -> Self {
        Self::with_highlighter(source, TokenHighlighter::default())
    }

    /// Use the caller's token contributors for embedded scripts.
    #[must_use]
    pub fn with_highlighter(source: &'a str, highlighter: TokenHighlighter<'a>) -> Self {
        Self {
            source,
            lines: LineIndex::new(source),
            entries: Vec::new(),
            highlighter,
        }
    }

    /// Append a token over an extent in the document's original UTF-8 text.
    /// Returns `None` when the extent is outside that source or splits a character.
    pub fn push_span(&mut self, span: Range<usize>, kind: TokenKind) -> Option<()> {
        let text = self.source.get(span.clone())?;
        push_span_entries(
            self.source,
            &self.lines,
            span.start,
            text,
            kind,
            0,
            &mut self.entries,
        );
        Some(())
    }

    /// Append an independently identified Tcl region using its caller-supplied dialect.
    /// Returns `None` when the region is outside the document or splits a character.
    pub fn push_script(
        &mut self,
        span: Range<usize>,
        dialect: &'static DialectProfile,
        registry: FactView<'_>,
    ) -> Option<()> {
        let body = self.source.get(span.clone())?;
        let origin = self
            .lines
            .position_at_utf16(u32::try_from(span.start).ok()?, self.source);
        self.entries.extend(
            collect_entries(
                body,
                dialect,
                registry,
                None,
                WorkspaceTokenFacts::default(),
                self.highlighter,
            )
            .into_iter()
            .map(|(line, col, len, kind, modifiers)| {
                let (line, col) = if line == 0 {
                    (origin.line, origin.character.get() + col)
                } else {
                    (origin.line + line, col)
                };
                (line, col, len, kind, modifiers)
            }),
        );
        Some(())
    }

    /// Overlay an object reference on a generic string token.
    /// Returns `None` when the reference does not select an extent in this document.
    pub fn push_object(&mut self, span: Span) -> Option<()> {
        self.source.get(span.as_range())?;
        push_object_token(self.source, &self.lines, span, &mut self.entries);
        Some(())
    }

    /// Encode the requested viewport, or the whole document.
    #[must_use]
    pub fn finish(mut self, range: Option<LspRange>) -> SemanticTokens {
        if let Some(range) = range {
            let start = (range.start_line, range.start_character);
            let end = (range.end_line, range.end_character);
            self.entries
                .retain(|(line, col, _, _, _)| (start..end).contains(&(*line, *col)));
        }
        self.entries
            .sort_by_key(|(line, col, _, _, _)| (*line, *col));
        encode_entries(&self.entries)
    }
}
