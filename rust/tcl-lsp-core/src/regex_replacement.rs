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

//! Projection of cooked `regsub` replacement references back to Tcl source.

use tcl_compiler::regex_source::PatternSource;
use tcl_lexer::{LexerConfig, Span};
use tcl_syntax::text::TclText;

pub(crate) struct LocatedReplacementReference {
    /// Referenced capture number; zero denotes the whole match.
    pub group: u8,
    /// The reference spelling after Tcl word substitutions.
    pub text: String,
    /// Exact source bytes that produced this reference.
    pub source_span: Span,
}

/// Decode a literal Tcl word, scan the runtime replacement text, and project
/// reference byte ranges back to the source bytes that supplied them.
pub(crate) fn replacement_references_in_literal(
    base: u32,
    raw: &str,
    braced: bool,
    config: LexerConfig,
    model: tcl_dialect::StringCharacterModel,
) -> Option<Vec<LocatedReplacementReference>> {
    let (cooked, projection) = PatternSource::from_literal_word(base, raw, braced, config)?;
    let mut references = Vec::new();
    for reference in tcl_cmd_core::regex::replacement_references(cooked.as_bytes()) {
        let start = byte_offset_to_units(&cooked, reference.range.start, model)?;
        let end = byte_offset_to_units(&cooked, reference.range.end, model)?;
        let source_span = projection.regex_span(&cooked, model, tcl_regex::Span { start, end })?;
        references.push(LocatedReplacementReference {
            group: reference.group,
            text: cooked.get(reference.range)?.to_owned(),
            source_span,
        });
    }
    Some(references)
}

fn byte_offset_to_units(
    text: &str,
    byte_offset: usize,
    model: tcl_dialect::StringCharacterModel,
) -> Option<usize> {
    let prefix = text.get(..byte_offset)?;
    Some(TclText::from(prefix).index_units(model).len())
}
