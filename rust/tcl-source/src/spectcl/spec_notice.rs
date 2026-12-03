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

//! Source geometry for closed-vocabulary pack notices.

use std::collections::BTreeMap;

use tcl_lexer::{LexerConfig, NativeWord, SourceImage, Span};

use super::OriginalPackSourceWord;

/// Property/flag position metadata, independent of diagnostic prose.
/// Actual loader rejection remains the producer's separately owned fact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecPackNoticeKind {
    /// Property-position metadata for the current definition row.
    Property,
    /// Flag-position metadata for a particular definition row vocabulary.
    Flag {
        /// The supplied row whose flag vocabulary the consumer must validate.
        row: String,
    },
    /// The head word of a definition row a notice is about as a whole (a
    /// dormant hook body, a refused stamp). The word is not a mistake, so no
    /// did-you-mean fix is derived from it.
    Row,
}

/// Original source geometry and supplied notice-kind metadata. This does not
/// certify that the loader rejected the word or grant an edit: diagnostic and
/// actual current document grammar admission remain independent.
#[derive(Clone, PartialEq, Eq)]
pub struct SpecPackNoticeSubject {
    image: SourceImage,
    config: LexerConfig,
    kind: SpecPackNoticeKind,
    word: String,
    span: Span,
    line: u32,
    original: Option<OriginalPackSourceWord>,
}

impl std::fmt::Debug for SpecPackNoticeSubject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpecPackNoticeSubject")
            .field("kind", &self.kind)
            .field("word", &self.word)
            .field("line", &self.line)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Copy)]
struct LoaderNoticeSite<'a> {
    line: Option<u32>,
    newlines: &'a [u32],
    wanted: Option<&'a str>,
    kind: &'a SpecPackNoticeKind,
}
fn newline_offsets(image: &SourceImage) -> Vec<u32> {
    image
        .bytes()
        .iter()
        .enumerate()
        .filter(|&(_, &b)| b == b'\n')
        .filter_map(|(offset, _)| u32::try_from(offset).ok())
        .collect()
}
fn loader_notice_plain_word(word: &NativeWord) -> Option<&str> {
    if word.group().expand {
        return None;
    }
    let bytes = word
        .image()
        .bytes()
        .get(word.content_span().ok()?.as_range())?;
    if bytes
        .iter()
        .any(|b| matches!(b, b'\\' | b'$' | b'[' | b']'))
    {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}
fn collect_loader_notice_sites(
    image: &SourceImage,
    region: Span,
    config: LexerConfig,
    depth: u32,
    site: LoaderNoticeSite<'_>,
    sites: &mut Vec<(u32, u32, Span)>,
) -> Option<()> {
    let LoaderNoticeSite {
        line,
        newlines,
        wanted,
        kind,
    } = site;
    if depth > 32 {
        return None;
    }
    let plan =
        tcl_lexer::native_script_words_in(image.clone(), region, config.at_depth(depth)).ok()?;
    if plan.fatal_tail.is_some() {
        return None;
    }
    for command in plan.commands {
        let head = command.words.first()?;
        let head_text = loader_notice_plain_word(head);
        for (ordinal, word) in command.words.iter().enumerate() {
            let word_line = u32::try_from(newlines.partition_point(|&n| n < word.span().start()))
                .ok()?
                .checked_add(1)?;
            let position = match kind {
                SpecPackNoticeKind::Property | SpecPackNoticeKind::Row => ordinal == 0,
                SpecPackNoticeKind::Flag { row } => {
                    ordinal > 0
                        && head_text == Some(row.as_str())
                        && wanted.is_some_and(|wanted| wanted.starts_with('-'))
                }
            };
            if position
                && line.is_none_or(|line| word_line == line)
                && loader_notice_plain_word(word)
                    .is_some_and(|text| wanted.is_none_or(|wanted| wanted == text))
                && word.group().kind != tcl_lexer::WordKind::Braced
            {
                sites.push((word_line, depth, word.content_span().ok()?));
            }
            if word.group().kind == tcl_lexer::WordKind::Braced {
                let _ = collect_loader_notice_sites(
                    image,
                    word.content_span().ok()?,
                    config,
                    depth + 1,
                    site,
                    sites,
                );
            }
        }
    }
    Some(())
}

impl SpecPackNoticeSubject {
    /// Legacy unpositioned geometry lookup; this does not authenticate a loader rejection.
    /// Computed, escaped, ambiguous and absent sites cannot issue a geometry subject.
    #[must_use]
    pub fn from_loader(
        source: &str,
        config: LexerConfig,
        line: u32,
        word: &str,
        kind: SpecPackNoticeKind,
    ) -> Option<Self> {
        if word.is_empty() || !word.is_ascii() || word.contains(char::is_whitespace) {
            return None;
        }
        let image = SourceImage::document(source);
        let newlines = newline_offsets(&image);
        let mut sites = Vec::new();
        collect_loader_notice_sites(
            &image,
            Span::new(0, u32::try_from(image.len()).ok()?),
            config,
            0,
            LoaderNoticeSite {
                line: Some(line),
                newlines: &newlines,
                wanted: Some(word),
                kind: &kind,
            },
            &mut sites,
        )?;
        let [(_, _, span)] = sites.as_slice() else {
            return None;
        };
        Some(Self {
            image,
            config,
            kind,
            word: word.into(),
            span: *span,
            line,
            original: None,
        })
    }

    /// The subject of a notice about each row of `source`, by the line its
    /// head word starts on: a line with exactly one plain literal row head
    /// has an entry, taken at the shallowest nesting that starts on the line;
    /// computed, escaped and several-per-line heads have none.
    #[must_use]
    pub fn for_rows(source: &str, config: LexerConfig) -> BTreeMap<u32, Self> {
        let image = SourceImage::document(source);
        let Ok(end) = u32::try_from(image.len()) else {
            return BTreeMap::new();
        };
        let newlines = newline_offsets(&image);
        let mut sites = Vec::new();
        if collect_loader_notice_sites(
            &image,
            Span::new(0, end),
            config,
            0,
            LoaderNoticeSite {
                line: None,
                newlines: &newlines,
                wanted: None,
                kind: &SpecPackNoticeKind::Row,
            },
            &mut sites,
        )
        .is_none()
        {
            return BTreeMap::new();
        }
        let mut by_line = BTreeMap::<u32, (u32, Vec<Span>)>::new();
        for (line, depth, span) in sites {
            let entry = by_line.entry(line).or_insert((depth, Vec::new()));
            if depth < entry.0 {
                *entry = (depth, Vec::new());
            }
            if depth == entry.0 {
                entry.1.push(span);
            }
        }
        by_line
            .into_iter()
            .filter_map(|(line, (_, spans))| {
                let [span] = spans.as_slice() else {
                    return None;
                };
                let word = std::str::from_utf8(image.bytes().get(span.as_range())?).ok()?;
                word.is_ascii().then(|| {
                    (
                        line,
                        Self {
                            word: word.into(),
                            kind: SpecPackNoticeKind::Row,
                            image: image.clone(),
                            config,
                            span: *span,
                            line,
                            original: None,
                        },
                    )
                })
            })
            .collect()
    }

    /// Retain an actual selected source word and explicit notice-kind metadata.
    /// The caller must own the rejection separately. No line/name search,
    /// inferred DSL body or loader-causality/edit permission is supplied here.
    #[must_use]
    pub fn from_original_word(
        original: OriginalPackSourceWord,
        word: &str,
        kind: SpecPackNoticeKind,
    ) -> Option<Self> {
        if original.plain_ascii()? != word {
            return None;
        }
        match &kind {
            SpecPackNoticeKind::Property | SpecPackNoticeKind::Row if original.ordinal() != 0 => {
                return None;
            }
            SpecPackNoticeKind::Flag { row } => {
                if original.ordinal() == 0
                    || !word.starts_with('-')
                    || original.captured_statement_head() != row
                {
                    return None;
                }
            }
            SpecPackNoticeKind::Property | SpecPackNoticeKind::Row => {}
        }
        let line = original.statement_line()?;
        let span = original.content_span()?;
        let image = original.image().clone();
        let config = original.config();
        original.matches_source(&image, config).then_some(Self {
            image,
            config,
            kind,
            word: word.into(),
            span,
            line,
            original: Some(original),
        })
    }
    /// The complete original pack image retained by this source subject.
    #[must_use]
    pub fn image(&self) -> &SourceImage {
        &self.image
    }
    /// Supplied vocabulary-position metadata, not loader-causality proof.
    #[must_use]
    pub fn kind(&self) -> &SpecPackNoticeKind {
        &self.kind
    }
    /// The original literal source word, independently of notice text.
    #[must_use]
    pub fn word(&self) -> &str {
        &self.word
    }
    /// The unique original word extent in the retained image.
    #[must_use]
    pub const fn span(&self) -> Span {
        self.span
    }
    /// The original one-based source line retained by the source subject.
    #[must_use]
    pub const fn line(&self) -> u32 {
        self.line
    }

    /// Check that the consumer grammar selects the same literal source site.
    #[must_use]
    pub fn matches_source_site(&self, image: &SourceImage, config: LexerConfig) -> bool {
        if image != &self.image {
            return false;
        }
        // Producer and consumer syntax configurations are independent. Both
        // must select the same exact literal extent in the unchanged image.
        let current = if let Some(original) = &self.original {
            let Some(original) = original.reborrow(image, config) else {
                return false;
            };
            SpecPackNoticeSubject::from_original_word(original, &self.word, self.kind.clone())
        } else {
            let Ok(source) = image.try_text() else {
                return false;
            };
            SpecPackNoticeSubject::from_loader(
                source,
                config,
                self.line,
                &self.word,
                self.kind.clone(),
            )
        };
        current.is_some_and(|subject| subject.span == self.span)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_head_alone_on_its_line_has_a_row_subject() {
        let source = "\nspeclib folder 1 {\n    command f::s {\n        arity 1\n        arg 0 -role Value\n        const_fold -inputs {words} {words ctx} {\n            set x 1\n        }\n        a 1; b 2\n    }\n}\n";
        let config = crate::spectcl::pack_source_lexer_config(
            tcl_lexer::SourceSegmentationPurpose::WholeInput,
        );
        let rows = SpecPackNoticeSubject::for_rows(source, config);
        let heads: Vec<(u32, &str)> = rows.iter().map(|(line, s)| (*line, s.word())).collect();
        assert_eq!(
            heads,
            [
                (2, "speclib"),
                (3, "command"),
                (4, "arity"),
                (5, "arg"),
                (6, "const_fold"),
                (7, "set")
            ]
        );
        assert!(rows.values().all(|s| *s.kind() == SpecPackNoticeKind::Row));
    }

    #[test]
    fn original_spec_notice_selected_geometry_keeps_duplicate_sites_distinct() {
        let source = "speclib demo 1 {command demo {arty 1; arty 2}}";
        let config = crate::spectcl::pack_source_lexer_config(
            tcl_lexer::SourceSegmentationPurpose::WholeInput,
        );
        let root = crate::spectcl::original_pack_source_statements(source, config)[0]
            .local_word(3)
            .unwrap()
            .in_document();
        let body = root.body_word(0, 2).unwrap();
        let first = SpecPackNoticeSubject::from_original_word(
            body.body_word(0, 0).unwrap(),
            "arty",
            SpecPackNoticeKind::Property,
        )
        .unwrap();
        let second = SpecPackNoticeSubject::from_original_word(
            body.body_word(1, 0).unwrap(),
            "arty",
            SpecPackNoticeKind::Property,
        )
        .unwrap();
        assert_ne!(first.span(), second.span());
        assert_eq!(first.line(), second.line());
        assert!(
            SpecPackNoticeSubject::from_original_word(
                body.body_word(0, 1).unwrap(),
                "1",
                SpecPackNoticeKind::Property
            )
            .is_none()
        );
        assert!(
            SpecPackNoticeSubject::from_original_word(
                body.body_word(0, 0).unwrap(),
                "arity",
                SpecPackNoticeKind::Property
            )
            .is_none()
        );
        assert!(
            SpecPackNoticeSubject::from_original_word(
                body.body_word(0, 1).unwrap(),
                "1",
                SpecPackNoticeKind::Flag {
                    row: "other".into()
                }
            )
            .is_none()
        );
    }
}
