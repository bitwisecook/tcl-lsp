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

//! Original configured pack rows retain selected-word geometry, never rejection.

use crate::segment::SegmentedCommand;
use std::sync::Arc;
use tcl_lexer::{LexerConfig, NativeWord, SourceImage, Span, WordKind};

#[derive(Debug, Clone, PartialEq, Eq)]
struct LocalStatement {
    image: SourceImage,
    config: LexerConfig,
    ordinal: usize,
    row_count: usize,
    words: Arc<[NativeWord]>,
    texts: Arc<[String]>,
}

/// An actual local CST word and complete original statement vector.
/// A detached fragment supplies no original document, DSL role or notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPackSourceWord {
    statement: Arc<LocalStatement>,
    ordinal: usize,
}
impl LocalPackSourceWord {
    /// Original local buffer/config and exact cached statement/word position.
    /// This reborrow verifies syntax provenance, not source-file or loader role.
    #[must_use]
    pub fn matches_fragment(
        &self,
        source: &str,
        config: LexerConfig,
        rows: usize,
        statement: usize,
        word: usize,
    ) -> bool {
        self.statement.image.bytes() == source.as_bytes()
            && self.statement.config == config
            && self.statement.row_count == rows
            && self.statement.ordinal == statement
            && self.ordinal == word
    }
    /// The loader's unchanged captured word text from its actual CST row.
    #[must_use]
    pub fn captured_text(&self) -> &str {
        &self.statement.texts[self.ordinal]
    }
    /// Original braced grouping, independently of evaluated value shape.
    #[must_use]
    pub fn is_braced(&self) -> bool {
        self.native().group().kind == WordKind::Braced
    }
    /// Actual local opening-token line, counting the loader's LF convention.
    #[must_use]
    pub fn local_line(&self) -> Option<u32> {
        line_at(&self.statement.image, self.native().span().start()).map(|line| line - 1)
    }
    fn native(&self) -> &NativeWord {
        &self.statement.words[self.ordinal]
    }
    /// Bind a whole document selected by the caller, without DSL/notice authority.
    #[must_use]
    pub fn in_document(&self) -> OriginalPackSourceWord {
        let word = OriginalPackSourceWord {
            local: self.clone(),
            root: self.statement.image.clone(),
            root_config: self.statement.config,
            base: 0,
            parent: None,
            depth: 0,
        };
        debug_assert!(
            word.matches_source(&word.root, word.root_config),
            "a document word is its own complete original root"
        );
        word
    }
    /// Bind only through the actual original braced parent word. Cooked, changed,
    /// detached or differently configured buffers cannot recover a full source.
    #[must_use]
    pub fn in_body(&self, parent: &OriginalPackSourceWord) -> Option<OriginalPackSourceWord> {
        self.verify_body(parent)?.bind(self)
    }

    /// Check that this word's complete local image is the selected parent's
    /// original braced content. Callers binding several words can retain the
    /// receipt and compare the body's bytes once.
    #[must_use]
    pub fn verify_body(&self, parent: &OriginalPackSourceWord) -> Option<VerifiedPackBody> {
        let container = parent.local.native();
        let config = parent.local.statement.config.nested();
        if parent.depth >= 32
            || container.group().kind != WordKind::Braced
            || self.statement.config != config
        {
            return None;
        }
        let image = &self.statement.image;
        let local = container.content_span().ok()?;
        let absolute = parent.content_span()?;
        if parent.local.captured_text().as_bytes() != image.bytes()
            || parent.local.statement.image.bytes().get(local.as_range()) != Some(image.bytes())
            || parent.root.bytes().get(absolute.as_range()) != Some(image.bytes())
        {
            return None;
        }
        Some(VerifiedPackBody {
            parent: Arc::new(parent.clone()),
            image: image.clone(),
            config,
            base: absolute.start(),
        })
    }
}

/// Checked geometry for words from one immutable body buffer and lexer config.
/// The caller selects the braced parent; the receipt grants source geometry.
#[derive(Debug)]
pub struct VerifiedPackBody {
    parent: Arc<OriginalPackSourceWord>,
    image: SourceImage,
    config: LexerConfig,
    base: u32,
}

impl VerifiedPackBody {
    /// Attach original geometry to a local word from the exact verified image.
    /// A separately allocated image needs its own byte validation.
    #[must_use]
    pub fn bind(&self, word: &LocalPackSourceWord) -> Option<OriginalPackSourceWord> {
        let image = &word.statement.image;
        if word.statement.config != self.config
            || image.channel() != self.image.channel()
            || !std::ptr::eq(image.bytes(), self.image.bytes())
        {
            return None;
        }
        // Both constructions of a parent establish its complete root path.
        // This receipt has already checked the new link against that root.
        debug_assert!(self.parent.depth < 32);
        Some(OriginalPackSourceWord {
            local: word.clone(),
            root: self.parent.root.clone(),
            root_config: self.parent.root_config,
            base: self.base,
            parent: Some(Arc::clone(&self.parent)),
            depth: self.parent.depth + 1,
        })
    }
}

/// Full original document and the actual selected braced-container path to one
/// CST word. This is geometry only: no property/flag role, rejection, diagnostic,
/// Native execution or permission to edit is proved by a parser word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalPackSourceWord {
    local: LocalPackSourceWord,
    root: SourceImage,
    root_config: LexerConfig,
    base: u32,
    parent: Option<Arc<OriginalPackSourceWord>>,
    depth: u8,
}
impl OriginalPackSourceWord {
    /// Whole unchanged source image/channel for the selected original word.
    #[must_use]
    pub const fn image(&self) -> &SourceImage {
        &self.root
    }
    /// Complete original whole-document grammar/configuration.
    #[must_use]
    pub const fn config(&self) -> LexerConfig {
        self.root_config
    }
    /// Original word ordinal in the complete actual statement vector.
    #[must_use]
    pub const fn ordinal(&self) -> usize {
        self.local.ordinal
    }
    /// Original statement ordinal in its actual selected source container.
    #[must_use]
    pub fn statement_ordinal(&self) -> usize {
        self.local.statement.ordinal
    }
    /// Complete local original argv; positions belong to the held local image,
    /// not a fabricated absolute `NativeWord` or an evaluated command vector.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.local.statement.words
    }
    /// The actual loader/CST word text, independently of a source rejection.
    #[must_use]
    pub fn captured_text(&self) -> &str {
        self.local.captured_text()
    }
    /// Exact captured original statement head, independently of DSL vocabulary.
    #[must_use]
    pub fn captured_statement_head(&self) -> &str {
        &self.local.statement.texts[0]
    }
    /// Whether actual captured header/argument values agree with this complete
    /// original literal statement vector. This is source correspondence only,
    /// never a Native invocation, entered frame or loader-role permission.
    #[must_use]
    pub fn matches_literal_statement_capture(&self, head: &str, args: &[String]) -> bool {
        let texts = &self.local.statement.texts;
        texts.len() == args.len() + 1
            && texts.first().is_some_and(|text| text == head)
            && texts
                .iter()
                .skip(1)
                .zip(args)
                .all(|(text, value)| text == value)
            && self
                .local
                .statement
                .words
                .iter()
                .zip(texts.iter())
                .all(|(word, text)| {
                    !word.group().expand
                        && super::pack_source_word_is_literal(
                            text,
                            word.group().kind == WordKind::Braced,
                        )
                })
    }
    /// Check the actual immediate original container receipt, including its
    /// complete source/config/vector/path. None denotes only the root document.
    #[must_use]
    pub fn matches_original_parent(&self, parent: Option<&Self>) -> bool {
        self.parent.as_deref() == parent
    }
    /// Original braced grouping, without interpreting its contents as DSL.
    #[must_use]
    pub fn is_braced(&self) -> bool {
        self.local.is_braced()
    }
    /// Exact absolute original content span, with no cooked offset inverse.
    #[must_use]
    pub fn content_span(&self) -> Option<Span> {
        let span = self.local.native().content_span().ok()?;
        Some(Span::new(
            self.base.checked_add(span.start())?,
            self.base.checked_add(span.end())?,
        ))
    }
    /// Original statement's one-based LF line, independent of the selected word's line.
    #[must_use]
    pub fn statement_line(&self) -> Option<u32> {
        line_at(
            &self.root,
            self.base
                .checked_add(self.local.statement.words.first()?.span().start())?,
        )
    }
    /// Original selected word's one-based LF line.
    #[must_use]
    pub fn word_line(&self) -> Option<u32> {
        line_at(
            &self.root,
            self.base.checked_add(self.local.native().span().start())?,
        )
    }
    /// Plain ASCII content only. Expanded, braced, escaped, computed or whitespace
    /// forms cannot masquerade as a rejected property/flag spelling.
    #[must_use]
    pub fn plain_ascii(&self) -> Option<&str> {
        let word = self.local.native();
        if word.group().expand || word.group().kind == WordKind::Braced {
            return None;
        }
        let bytes = self.root.bytes().get(self.content_span()?.as_range())?;
        if bytes.is_empty()
            || !bytes.is_ascii()
            || bytes
                .iter()
                .any(|b| b.is_ascii_whitespace() || matches!(b, b'\\' | b'$' | b'[' | b']'))
        {
            return None;
        }
        std::str::from_utf8(bytes).ok()
    }
    /// Recheck complete source/configuration and every genuine selected parent.
    /// This does not discover or infer a DSL body role.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, config: LexerConfig) -> bool {
        if &self.root != image || self.root_config != config {
            return false;
        }
        if let Some(parent) = &self.parent {
            parent.matches_source(image, config) && self.matches_parent_link()
        } else {
            self.base == 0
                && self.local.statement.image == self.root
                && self.local.statement.config == config
        }
    }

    /// The link to the immediate parent, against this word's own root image.
    /// A root word has no link and never satisfies it.
    fn matches_parent_link(&self) -> bool {
        let Some(parent) = &self.parent else {
            return false;
        };
        parent.local.is_braced()
            && self.local.statement.config == parent.local.statement.config.nested()
            && parent.content_span().is_some_and(|span| {
                span.start() == self.base
                    && self.root.bytes().get(span.as_range())
                        == Some(self.local.statement.image.bytes())
            })
    }
    /// Reparse only this exact selected original container path under another
    /// independently supplied full config. No recursive brace search or line/name
    /// match is used, and every selected word must retain the same source extent.
    #[must_use]
    pub fn reborrow(&self, image: &SourceImage, config: LexerConfig) -> Option<Self> {
        if image != &self.root {
            return None;
        }
        let source = if let Some(parent) = &self.parent {
            let parent = parent.reborrow(image, config)?;
            let text = parent.captured_text();
            let rows =
                original_pack_source_statements(text, parent.local.statement.config.nested());
            return rows
                .get(self.statement_ordinal())?
                .local_word(self.ordinal())?
                .in_body(&parent)
                .filter(|word| {
                    word.content_span() == self.content_span()
                        && word.captured_text() == self.captured_text()
                });
        } else {
            image.try_text().ok()?
        };
        original_pack_source_statements(source, config)
            .get(self.statement_ordinal())?
            .local_word(self.ordinal())
            .map(|word| word.in_document())
            .filter(|word| {
                word.content_span() == self.content_span()
                    && word.captured_text() == self.captured_text()
            })
    }
    /// One caller-selected original braced child's row/word. Selecting a body
    /// remains the caller's semantic job; this grants only checked geometry.
    #[must_use]
    pub fn body_word(&self, statement: usize, word: usize) -> Option<Self> {
        original_pack_source_statements(self.captured_text(), self.local.statement.config.nested())
            .get(statement)?
            .local_word(word)?
            .in_body(self)
    }
}

/// One actual recovered loader CST row with separately checked original words.
#[derive(Debug, Clone)]
pub struct OriginalPackSourceStatement {
    row: SegmentedCommand,
    original: Option<Arc<LocalStatement>>,
}
impl OriginalPackSourceStatement {
    /// The exact row produced by the existing configured CST parser.
    #[must_use]
    pub const fn row(&self) -> &SegmentedCommand {
        &self.row
    }
    /// Checked complete-vector local syntax, unavailable for malformed rows.
    #[must_use]
    pub fn local_word(&self, ordinal: usize) -> Option<LocalPackSourceWord> {
        let original = self.original.as_ref()?;
        original.words.get(ordinal)?;
        Some(LocalPackSourceWord {
            statement: Arc::clone(original),
            ordinal,
        })
    }
}
fn line_at(image: &SourceImage, offset: u32) -> Option<u32> {
    let prefix = image.bytes().get(..usize::try_from(offset).ok()?)?;
    let line = if u32::try_from(image.len()).is_ok() {
        image.source_map().line_index().line_at(offset)
    } else {
        tcl_lexer::LineIndex::from_bytes(prefix).line_at(offset)
    };
    line.checked_add(1)
}
/// The existing loader CST parser, with original complete row/word geometry.
/// Recovered rows stay readable but cannot lend checked word provenance beyond
/// the first real parse cut; nothing recursively treats all braced data as DSL.
#[must_use]
pub fn original_pack_source_statements(
    source: &str,
    config: LexerConfig,
) -> Vec<OriginalPackSourceStatement> {
    let image = SourceImage::document(source);
    let cut = tcl_lexer::first_parse_cut_image_checked(&image, config).ok();
    let rows = super::pack_source_statements(source, config);
    let row_count = rows.len();
    rows.into_iter()
        .enumerate()
        .map(|(ordinal, row)| {
            let original = (|| {
                let cut = cut.as_ref()?;
                if row.is_partial || cut.as_ref().is_some_and(|cut| ordinal >= cut.command) {
                    return None;
                }
                let groups =
                    tcl_lexer::group_commands_bytes(&row.all_tokens, image.bytes(), config);
                let [command] = groups.as_slice() else {
                    return None;
                };
                if command.words.len() != row.texts.len() || row.texts.len() != row.argv.len() {
                    return None;
                }
                let words = command
                    .words
                    .iter()
                    .map(|word| {
                        NativeWord::from_group(image.clone(), config, &row.all_tokens, word).ok()
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(Arc::new(LocalStatement {
                    image: image.clone(),
                    config,
                    ordinal,
                    row_count,
                    words: Arc::from(words),
                    texts: Arc::from(row.texts.clone()),
                }))
            })();
            OriginalPackSourceStatement { row, original }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_lexer::{LeadingBom, SourceSegmentationPurpose};

    #[test]
    fn pack_line_numbers_keep_lf_coordinates_and_checked_bounds() {
        for channel in [
            tcl_lexer::SourceChannel::Document,
            tcl_lexer::SourceChannel::NativeValue,
        ] {
            let image = SourceImage::from_bytes(&b"a\r\nb\rc\n"[..], channel);
            assert_eq!(
                (0..=7)
                    .map(|offset| line_at(&image, offset))
                    .collect::<Vec<_>>(),
                vec![
                    Some(1),
                    Some(1),
                    Some(1),
                    Some(2),
                    Some(2),
                    Some(2),
                    Some(2),
                    Some(3)
                ]
            );
            assert_eq!(line_at(&image, 8), None);
            let opaque = SourceImage::from_bytes(&b"\xff\nx"[..], channel);
            assert_eq!(line_at(&opaque, 2), Some(2));
            assert_eq!(line_at(&opaque, 3), Some(2));
            assert_eq!(line_at(&opaque, 4), None);
            assert_eq!(
                line_at(&SourceImage::from_bytes(&b""[..], channel), 0),
                Some(1)
            );
        }
    }

    /// Every word bound through `in_body` satisfies the full-chain proof that
    /// `in_body` itself checks inductively (one parent link).
    #[test]
    fn every_bound_body_word_satisfies_the_full_chain_proof() {
        fn walk(
            word: &OriginalPackSourceWord,
            image: &SourceImage,
            config: LexerConfig,
            depth: usize,
            seen: &mut usize,
            deepest: &mut usize,
        ) {
            assert!(
                word.matches_source(image, config),
                "{}",
                word.captured_text()
            );
            *seen += 1;
            *deepest = (*deepest).max(depth);
            if !word.is_braced() {
                return;
            }
            let rows = original_pack_source_statements(
                word.captured_text(),
                word.local.statement.config.nested(),
            );
            for (row, statement) in rows.iter().enumerate() {
                for ordinal in 0..statement.row().argv.len() {
                    if let Some(child) = word.body_word(row, ordinal) {
                        walk(&child, image, config, depth + 1, seen, deepest);
                    }
                }
            }
        }
        for source in [
            "speclib demo 1 {\n  command a {\n    option -x {\n      hover {x}\n      arty {1 {2 {3}}}\n    }\n  }\n  command b {arty 1; arty 2}\n}\n",
            "speclib demo 1 {\r\n  command a {\r\n    option -x {\r\n      hover {x\r\ny}\r\n    }\r\n  }\r\n}\r\n",
        ] {
            let config =
                super::super::pack_source_lexer_config(SourceSegmentationPurpose::WholeInput);
            let image = SourceImage::document(source);
            let (mut seen, mut deepest) = (0, 0);
            for statement in original_pack_source_statements(source, config) {
                for ordinal in 0..statement.row().argv.len() {
                    if let Some(local) = statement.local_word(ordinal) {
                        walk(
                            &local.in_document(),
                            &image,
                            config,
                            0,
                            &mut seen,
                            &mut deepest,
                        );
                    }
                }
            }
            assert!(deepest >= 3, "{source:?} reached depth {deepest}");
            assert!(seen > 10, "{source:?} bound {seen} words");
        }
    }

    #[test]
    fn verified_pack_body_only_binds_its_checked_buffer_and_configuration() {
        let source = "speclib demo 1 {command a; command b}";
        let config = super::super::pack_source_lexer_config(SourceSegmentationPurpose::WholeInput);
        let parent = original_pack_source_statements(source, config)[0]
            .local_word(3)
            .unwrap()
            .in_document();
        let body = parent.captured_text();
        let rows = original_pack_source_statements(body, config.nested());
        let first = rows[0].local_word(0).unwrap();
        let second = rows[1].local_word(1).unwrap();
        let verified = first.verify_body(&parent).unwrap();
        let bound = verified.bind(&second).unwrap();
        assert_eq!(bound.captured_text(), "b");
        assert!(bound.matches_original_parent(Some(&parent)));
        assert!(bound.matches_source(&SourceImage::document(source), config));
        assert_eq!(Some(bound.clone()), second.in_body(&parent));

        let separately_parsed = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    original_pack_source_statements(body, config.nested())[1]
                        .local_word(1)
                        .unwrap()
                })
                .join()
                .unwrap()
        });
        assert!(verified.bind(&separately_parsed).is_none());
        assert_eq!(Some(bound), separately_parsed.in_body(&parent));

        let wrong_config = original_pack_source_statements(body, config)[1]
            .local_word(1)
            .unwrap();
        assert!(verified.bind(&wrong_config).is_none());
        assert!(wrong_config.in_body(&parent).is_none());
    }

    #[test]
    fn original_pack_word_geometry_keeps_selected_rows_parents_and_full_configuration() {
        let source = "\u{feff}speclib demo 1 {command demo {arty 1; arty 2}}";
        let config = super::super::pack_source_lexer_config(SourceSegmentationPurpose::WholeInput);
        let root = original_pack_source_statements(source, config)[0]
            .local_word(3)
            .unwrap()
            .in_document();
        let body = root.body_word(0, 2).unwrap();
        let first = body.body_word(0, 0).unwrap();
        let second = body.body_word(1, 0).unwrap();
        assert_eq!(first.plain_ascii(), Some("arty"));
        assert_eq!(second.plain_ascii(), Some("arty"));
        assert_ne!(first.content_span(), second.content_span());
        assert_eq!(first.original_words().len(), 2);
        assert!(first.matches_source(&SourceImage::document(source), config));
        assert!(!first.matches_source(
            &SourceImage::document(&source.replace("arty 2", "arty 3")),
            config
        ));
        let mut foreign = config;
        foreign.leading_bom = LeadingBom::Content;
        assert!(!first.matches_source(&SourceImage::document(source), foreign));
        let reborrowed = first
            .reborrow(&SourceImage::document(source), foreign)
            .unwrap();
        assert!(reborrowed.matches_source(&SourceImage::document(source), foreign));
        assert_eq!(reborrowed.content_span(), first.content_span());
        assert_eq!(
            second.reborrow(second.image(), config),
            Some(second.clone())
        );
    }

    #[test]
    fn original_pack_word_geometry_never_inverts_cooked_or_malformed_containers() {
        let config = super::super::pack_source_lexer_config(SourceSegmentationPurpose::WholeInput);
        let quoted = original_pack_source_statements("command demo \"arty 1\"", config)[0]
            .local_word(2)
            .unwrap()
            .in_document();
        assert!(!quoted.is_braced());
        assert!(quoted.body_word(0, 0).is_none());
        let malformed = original_pack_source_statements("arty 1; command demo {", config);
        assert!(malformed[0].local_word(0).is_some());
        assert!(
            malformed
                .iter()
                .skip(1)
                .all(|row| row.local_word(0).is_none())
        );
        let computed = original_pack_source_statements("$name 1", config)[0]
            .local_word(0)
            .unwrap()
            .in_document();
        assert!(computed.plain_ascii().is_none());
    }
}
