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
//! Original source positions of a literal pattern's characters.

use std::ops::Range;

use tcl_lexer::{LexerConfig, NativeWord, Span, WordKind};
use tcl_syntax::word_rules::OriginalSourceListElement;

/// The original source bytes that supply each cooked byte. Identity spans
/// need only a base offset. A Tcl escape may supply several cooked bytes,
/// all of which still point at the entire escape that produced them.
#[derive(Clone)]
pub(in crate::analyser) struct PatternSource {
    base: u32,
    origins: Option<Vec<Span>>,
}

impl PatternSource {
    /// Source of a pattern written verbatim at `base`.
    pub(in crate::analyser) const fn at(base: u32) -> Self {
        Self {
            base,
            origins: None,
        }
    }

    /// Source of `value`, the static value of `word`.
    pub(in crate::analyser) fn of_word(word: &NativeWord, value: &str) -> Option<Self> {
        let content = word.content_span().ok()?;
        let raw = std::str::from_utf8(word.image().bytes().get(content.as_range())?).ok()?;
        Self::at(content.start()).project(
            raw,
            value,
            word.group().kind == WordKind::Braced,
            word.config(),
        )
    }

    /// Source of a list element of the value this source describes.
    pub(in crate::analyser) fn of_element(
        &self,
        parent: &str,
        element: &OriginalSourceListElement,
        config: LexerConfig,
    ) -> Option<Self> {
        let range = element.parent_value_range();
        self.slice(range.clone())?
            .project(parent.get(range)?, element.value(), false, config)
    }

    pub(in crate::analyser) fn span(&self, bytes: Range<usize>) -> Option<Span> {
        if bytes.is_empty() {
            return None;
        }
        if let Some(origins) = &self.origins {
            return Some(Span::new(
                origins.get(bytes.start)?.start(),
                origins.get(bytes.end - 1)?.end(),
            ));
        }
        Some(Span::new(
            self.base.checked_add(u32::try_from(bytes.start).ok()?)?,
            self.base.checked_add(u32::try_from(bytes.end).ok()?)?,
        ))
    }

    fn slice(&self, bytes: Range<usize>) -> Option<Self> {
        let span = self.span(bytes.clone())?;
        Some(Self {
            base: span.start(),
            origins: self.origins.as_ref().map(|origins| origins[bytes].to_vec()),
        })
    }

    /// Compose with one more substitution, for example Tcl word substitution
    /// followed by list element substitution in a switch clause.
    pub(super) fn project(
        self,
        raw: &str,
        cooked: &str,
        braced: bool,
        config: LexerConfig,
    ) -> Option<Self> {
        if raw == cooked {
            return Some(self);
        }
        let mut origins = Vec::with_capacity(cooked.len());
        let mut start = 0;
        while let Some(ch) = raw.get(start..)?.chars().next() {
            let mut end = start + ch.len_utf8();
            let mut replacement = None;
            if ch == '\\' {
                if !braced {
                    end = tcl_lexer::backslash_escape_end_in(raw, start, config.escapes);
                    replacement = Some(tcl_lexer::backslash_subst_in(
                        &raw[start..end],
                        config.escapes,
                    ));
                } else if config.brace_backslash_newline.folds() {
                    if let Some(next) = tcl_lexer::backslash_continuation_end(raw.as_bytes(), start)
                    {
                        end = next;
                        replacement = Some(std::borrow::Cow::Borrowed(" "));
                    } else if let Some(next) = raw[end..].chars().next() {
                        end += next.len_utf8();
                    }
                }
            }
            let expected = replacement.as_deref().unwrap_or(&raw[start..end]);
            if !cooked.get(origins.len()..)?.starts_with(expected) {
                return None;
            }
            if replacement.is_some() {
                origins.extend(std::iter::repeat_n(self.span(start..end)?, expected.len()));
            } else {
                for byte in start..end {
                    origins.push(self.span(byte..byte + 1)?);
                }
            }
            start = end;
        }
        (origins.len() == cooked.len()).then_some(Self {
            base: self.base,
            origins: Some(origins),
        })
    }
}
