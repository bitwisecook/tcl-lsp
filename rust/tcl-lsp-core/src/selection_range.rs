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

//! Selection-range provider.
//!
//! Builds a chain of nested ranges that grow outward from the
//! cursor: word at cursor → command segment on the line →
//! enclosing line → entire document.  The command-segment
//! link is omitted when the segment would coincide with the
//! enclosing line (no `;` separators and no leading / trailing
//! whitespace), so the chain stays strictly outward-growing.
//!
//! Enclosing-body ranges: when the
//! caller threads an [`AnalysisResult`] through, the chain
//! grows with one link per containing proc / class body,
//! ordered innermost first.  This makes `Ctrl-Shift-Right`
//! step from a statement to its proc body, then to the
//! enclosing class body, then to the document.
//!
//! Limitations:
//!
//! * Namespace bodies contribute no enclosing link: their spans
//!   live only in the analyser's scope tree, which this provider
//!   does not walk.
//! * Partial commands use the segmenter's recovery span; an unfinished edit
//!   may therefore have a wider command link until its closer is written.

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{LineIndex, Span};

use crate::definition::{LspRange, byte_offset_at, utf16_len};

/// One link in the selection-range chain.
///
/// A range and an optional parent. The chain runs from
/// innermost (word at cursor) outward (whole document).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionRange {
    /// Range covered by this link.
    pub range: LspRange,
    /// Index of the parent link in the same `Vec`, or `None`
    /// for the outermost element.
    pub parent_index: Option<usize>,
}

/// Compute the selection-range chain for a position.
///
/// The returned vector lists every link in the chain ordered
/// innermost first.  Parent links are wired so each child's
/// `parent_index` points to the next outward link in the
/// chain.  The server is responsible for materialising the
/// recursive `ls_types::SelectionRange` tree from
/// this flat representation.
///
/// Chain order (each link strictly contains the next):
///
/// 1. Word at cursor — when the cursor sits on an identifier.
/// 2. Segmented command — when distinct from the enclosing line.
/// 3. Enclosing line.
/// 4. Enclosing proc / class bodies — one link per containing
///    body, innermost first.  Only present when `analysis`
///    is `Some`.
/// 5. Entire document.
#[must_use]
pub fn selection_range(
    source: &str,
    line: u32,
    character: u32,
    analysis: Option<&AnalysisResult>,
) -> Vec<SelectionRange> {
    selection_range_for_dialect(
        source,
        line,
        character,
        analysis,
        analysis
            .and_then(AnalysisResult::resolved_profile)
            .unwrap_or_else(|| crate::profile_for_dialect("tcl9.0")),
    )
}

/// Compute the selection-range chain using the document's resolved dialect.
///
/// The command link is a segmented CST command span, not a source scan for
/// semicolons, so literal separators inside Tcl words cannot truncate it.
#[must_use]
pub fn selection_range_for_dialect(
    source: &str,
    line: u32,
    character: u32,
    analysis: Option<&AnalysisResult>,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<SelectionRange> {
    // Implementation contract: naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md

    let mut ranges: Vec<LspRange> = Vec::new();

    let line_range = source.split('\n').nth(line as usize).map(|line_text| {
        let line_len = utf16_len(line_text);
        LspRange {
            start_line: line,
            start_character: 0,
            end_line: line,
            end_character: line_len,
        }
    });

    // The command-segment link normally sits between the word and the line.
    // It is dropped when it coincides with the line range, which would leave
    // the chain with two identical links — a no-op grow to the LSP client.
    // A multiline command instead becomes the direct parent; a physical line
    // cannot contain it.
    let line_index = LineIndex::new(source);
    let cursor_offset = byte_offset_at(&line_index, source, line, character);
    let mut command_is_multiline = false;
    let owned_analysis = analysis.is_none().then(|| {
        crate::source_structure::analyse_document(
            source,
            dialect,
            crate::registry_for_dialect_profile(dialect).facts(),
            tcl_lexer::LexerConfig::for_profile(Some(dialect)),
        )
    });
    let current_analysis = analysis.or(owned_analysis.as_ref()).filter(|analysis| {
        analysis
            .resolved_profile()
            .is_some_and(|profile| profile.cache_key() == dialect.cache_key())
            && analysis.body_lexer_config.is_some_and(|config| {
                analysis.matches_original_source_image(
                    &tcl_lexer::SourceImage::document(source),
                    config,
                )
            })
    });
    if let Some(word) = current_analysis.and_then(|analysis| {
        crate::source_structure::original_complete_cursor_word(source, analysis, cursor_offset)
    }) {
        ranges.push(span_to_range(
            source,
            &line_index,
            word.selection_span(cursor_offset),
        ));
    }
    let command_config = current_analysis
        .and_then(|analysis| analysis.body_lexer_config)
        .unwrap_or_else(|| tcl_lexer::LexerConfig::for_file_grammar(dialect.grammar));
    if let Some(span) =
        crate::source_structure::SourceStructure::capture(source, current_analysis, command_config)
            .and_then(|structure| structure.command_at(cursor_offset))
    {
        let seg_range = span_to_range(source, &line_index, span);
        command_is_multiline = seg_range.start_line != seg_range.end_line;
        let coincident_with_line = line_range.as_ref().is_some_and(|lr| {
            lr.start_line == seg_range.start_line
                && lr.end_line == seg_range.end_line
                && lr.start_character == seg_range.start_character
                && lr.end_character == seg_range.end_character
        });
        if !coincident_with_line {
            ranges.push(seg_range);
        }
    }

    // A physical line cannot contain a multiline command.  Omitting it keeps
    // every LSP parent link a true containing range.
    if !command_is_multiline && let Some(lr) = line_range {
        ranges.push(lr);
    }

    // Enclosing-body links — one per proc / class body whose
    // span contains the cursor's byte offset.  Order is
    // innermost first so the chain stays outward-growing.
    if let Some(analysis) = current_analysis {
        for span in enclosing_body_spans(source, analysis, cursor_offset).unwrap_or_default() {
            ranges.push(span_to_range(source, &line_index, span));
        }
    }

    let total_lines = source.split('\n').count();
    if total_lines > 0 {
        let last_line_idx = u32::try_from(total_lines.saturating_sub(1)).unwrap_or(0);
        let last_line = source.split('\n').next_back().unwrap_or("");
        let last_line_len = utf16_len(last_line);
        ranges.push(LspRange {
            start_line: 0,
            start_character: 0,
            end_line: last_line_idx,
            end_character: last_line_len,
        });
    }

    selection_chain(ranges)
}

fn selection_chain(mut ranges: Vec<LspRange>) -> Vec<SelectionRange> {
    // Enforce the LSP parent-contains-child invariant: every range must lie
    // within its outward neighbour. A full-width *line* range can stick out of
    // an enclosing body that starts/ends mid-line (e.g. `proc foo {} {\n set x 1
    // }` — the line's end column exceeds the body's), which VS Code rejects.
    // Clamp each range to its parent, processing
    // outermost→innermost so the chain stays strictly nested. Every range
    // contains the cursor, so the intersection is never empty (no inversion).
    for i in (0..ranges.len().saturating_sub(1)).rev() {
        let parent_start = {
            let p = &ranges[i + 1];
            (p.start_line, p.start_character)
        };
        let parent_end = {
            let p = &ranges[i + 1];
            (p.end_line, p.end_character)
        };
        let r = &mut ranges[i];
        if (r.start_line, r.start_character) < parent_start {
            r.start_line = parent_start.0;
            r.start_character = parent_start.1;
        }
        if (r.end_line, r.end_character) > parent_end {
            r.end_line = parent_end.0;
            r.end_character = parent_end.1;
        }
    }

    // Clamping can collapse a command/body link onto its parent. LSP ranges
    // must grow strictly at every parent edge, so discard equal neighbours.
    ranges.dedup();

    // Wire `parent_index` so each link points to its outward
    // neighbour.  The outermost link has `None`.
    let len = ranges.len();
    ranges
        .into_iter()
        .enumerate()
        .map(|(i, range)| SelectionRange {
            range,
            parent_index: (i + 1 < len).then_some(i + 1),
        })
        .collect()
}

/// Current readonly declaration-body geometry. Each original declaration owns
/// its own source site; names, installed tables and later routes supply no join.
/// Missing currency or non-nested containing spans declines semantic links.
fn enclosing_body_spans(
    source: &str,
    analysis: &AnalysisResult,
    cursor_offset: u32,
) -> Option<Vec<Span>> {
    let config = analysis.body_lexer_config?;
    let image = tcl_lexer::SourceImage::document(source);
    analysis
        .matches_original_source_image(&image, config)
        .then_some(())?;
    let contains = |s: Span| s.start() < cursor_offset && cursor_offset < s.end();
    let mut spans: Vec<Span> = Vec::new();
    let mut retain = |span: Span| {
        if span.start() > span.end() || source.get(span.as_range()).is_none() {
            return None;
        }
        if contains(span) {
            spans.push(span);
        }
        Some(())
    };
    if analysis.allows_lexical_declaration_advice() {
        // Explicit logical compatibility, independently selected at ingress.
        // A missing original/native inventory cannot enable this branch.
        retain_logical_body_spans(analysis, &mut retain)?;
    } else {
        use crate::original_declaration::OriginalDeclarationIdentity;
        for declaration in analysis.original_procedure_declarations() {
            OriginalDeclarationIdentity::for_procedure("", source, analysis, declaration)?;
            retain(declaration.metadata().body_span)?;
        }
        for class in analysis.original_class_declarations() {
            OriginalDeclarationIdentity::for_class("", source, analysis, class)?;
            retain(class.metadata().body_span)?;
            for method in class.metadata().original_members.declarations() {
                OriginalDeclarationIdentity::for_method("", source, analysis, class, method)?;
                if method.forward_prefix().is_none() {
                    retain(method.metadata().body_span)?;
                }
            }
            for special in class.metadata().original_special_members.declarations() {
                OriginalDeclarationIdentity::for_special("", source, analysis, class, special)?;
                let body = special.body_word();
                (body.image() == &image && body.config() == config).then_some(())?;
                retain(body.content_span().ok()?)?;
            }
        }
        // Independently selected definition workers own their body syntax even
        // when the target remains an external declaration obligation. Their
        // body spans do not select a class, object allocation or native entry.
        for configuration in analysis.original_class_configurations() {
            (configuration.target().site().source.source_image() == &image).then_some(())?;
            retain_original_member_bodies(
                configuration.members(),
                configuration.special_members(),
                &image,
                config,
                &mut retain,
            )?;
        }
        for configuration in analysis.original_object_configurations() {
            (configuration.target().site().source.source_image() == &image).then_some(())?;
            retain_original_member_bodies(
                configuration.members(),
                configuration.special_members(),
                &image,
                config,
                &mut retain,
            )?;
        }
    }
    // Innermost first — sort by span width ascending.
    spans.sort_by_key(|s| s.end() - s.start());
    spans.dedup();
    if spans
        .windows(2)
        .any(|pair| pair[1].start() > pair[0].start() || pair[1].end() < pair[0].end())
    {
        return None;
    }
    Some(spans)
}

fn retain_logical_body_spans(
    analysis: &AnalysisResult,
    retain: &mut impl FnMut(Span) -> Option<()>,
) -> Option<()> {
    for proc_def in analysis.all_procs.values() {
        retain(proc_def.body_span)?;
    }
    for class_def in analysis.all_classes.values() {
        retain(class_def.body_span)?;
        for method in class_def
            .methods
            .values()
            .chain(class_def.class_methods.values())
            .chain(class_def.constructors.iter())
            .chain(class_def.destructor.iter())
        {
            retain(method.body_span)?;
        }
    }
    Some(())
}

fn retain_original_member_bodies(
    methods: &tcl_compiler::analyser::types::OriginalSourceMemberLedger,
    specials: &tcl_compiler::analyser::types::OriginalSourceSpecialMemberLedger,
    image: &tcl_lexer::SourceImage,
    config: tcl_lexer::LexerConfig,
    retain: &mut impl FnMut(Span) -> Option<()>,
) -> Option<()> {
    for method in methods.declarations() {
        let declaration = method.declaration();
        let word = declaration.original_word();
        (word.image() == image
            && word.config() == config
            && declaration.site().source.source_image() == image)
            .then_some(())?;
        if method.forward_prefix().is_none() {
            retain(method.metadata().body_span)?;
        }
    }
    for special in specials.declarations() {
        let body = special.body_word();
        (body.image() == image
            && body.config() == config
            && special.site().source.source_image() == image)
            .then_some(())?;
        retain(body.content_span().ok()?)?;
    }
    Some(())
}

fn span_to_range(source: &str, line_index: &LineIndex, span: Span) -> LspRange {
    let start = line_index.position_at_utf16(span.start(), source);
    let end = line_index.position_at_utf16(span.end(), source);
    LspRange {
        start_line: start.line,
        start_character: start.character.get(),
        end_line: end.line,
        end_character: end.character.get(),
    }
}
