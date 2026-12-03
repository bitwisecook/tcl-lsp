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

//! Host token projection for a document with embedded Tcl regions.

use std::ops::Range;

use tcl_dialect::DialectProfile;
use tcl_ide_model::positions::LspRange;
use tcl_ide_tokens::semantic_tokens::projection as walker;
use tcl_lexer::Span;
use tcl_registry::facts::FactView;

use super::{SemanticTokens, TokenHighlighter, standalone_token_analysis};

pub use walker::TokenKind;

/// Project source classifications and embedded Tcl onto one editor document.
pub struct SemanticTokenProjection<'a> {
    source: &'a str,
    projection: walker::SemanticTokenProjection<'a>,
}

impl<'a> SemanticTokenProjection<'a> {
    /// Start a projection for a document.
    #[must_use]
    pub fn new(source: &'a str) -> Self {
        Self::with_highlighter(source, TokenHighlighter::default())
    }

    /// Use the caller's token contributors for embedded scripts.
    #[must_use]
    pub fn with_highlighter(source: &'a str, highlighter: TokenHighlighter<'a>) -> Self {
        Self {
            source,
            projection: walker::SemanticTokenProjection::with_highlighter(source, highlighter.0),
        }
    }

    /// Append a token over an extent in the document's original UTF-8 text.
    /// Returns `None` when the extent is outside that source or splits a character.
    pub fn push_span(&mut self, span: Range<usize>, kind: TokenKind) -> Option<()> {
        self.projection.push_span(span, kind)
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
        u32::try_from(span.start).ok()?;
        let analysis = standalone_token_analysis(body, dialect, registry);
        self.projection.push_script(span, &analysis)
    }

    /// Overlay an object reference on a generic string token.
    /// Returns `None` when the reference does not select an extent in this document.
    pub fn push_object(&mut self, span: Span) -> Option<()> {
        self.projection.push_object(span)
    }

    /// Encode the requested viewport, or the whole document.
    #[must_use]
    pub fn finish(self, range: Option<LspRange>) -> SemanticTokens {
        self.projection.finish(range)
    }
}
