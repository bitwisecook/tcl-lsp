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

//! Folding range provider.
//!
//! Emits LSP folding ranges for proc bodies, namespace bodies, comment
//! blocks, and control-structure bodies (`if`, `while`, `for`,
//! `foreach`, `switch`, …). The algorithm combines original body regions
//! from the shared source-structure owner with comment and continuation
//! collectors under the retained [`AnalysisResult`], followed by an overlap
//! normalisation post-pass that trims partially overlapping
//! siblings so VS Code's folding tree-builder doesn't drop them.
//!
//! The result is a fully line-resolved `Vec<FoldingRange>`.  The
//! normalisation pass is idempotent, so running it again over this
//! output is harmless.  The Rust LSP server (`tcl-lsp-server`) gets
//! the normalised output it needs directly from this function.
//!
//! [`AnalysisResult`]: tcl_compiler::analyser::AnalysisResult

use std::collections::BTreeSet;

use rustc_hash::FxHashSet;

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::{Lexer, LexerConfig, LineIndex, TokenType};
use tcl_registry::CommandRegistry;

/// LSP folding-range kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FoldKind {
    /// Generic foldable region (proc/namespace/control body).
    Region,
    /// Consecutive `#` comment lines.
    Comment,
}

impl FoldKind {
    /// Lower-case wire form the LSP `FoldingRange.kind` field takes
    /// (`"region"`, `"comment"`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Comment => "comment",
        }
    }
}

/// A single folding range — start/end lines (inclusive, 0-based) and
/// the LSP kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldingRange {
    /// First line of the fold (0-based, inclusive).
    pub start_line: u32,
    /// Last line of the fold (0-based, inclusive).
    pub end_line: u32,
    /// LSP fold kind.
    pub kind: FoldKind,
}

/// Compute folding ranges for a Tcl source document.
///
/// Retains the supplied profile, Registry store and full grammar at explicit
/// analysis ingress, then delegates to [`folding_ranges_with_analysis`].
///
/// `registry` is the [`CommandRegistry`] consulted for body-arg
/// roles. The caller owns the registry — typically the LSP server's
/// `Backend` builds and dialect-loads it once per session, and the
/// `PyO3` binding caches a default instance — so this function never
/// rebuilds it. The supplied `dialect` enters the analyser together with
/// this actual store and its complete lexer configuration.
///
/// Overlap normalisation runs as a post-pass via
/// [`normalise_overlaps`] so the returned vector is always disjoint or
/// properly nested — VS Code's folding tree-builder rejects
/// partially overlapping siblings, and the Rust LSP server consumes
/// this output directly.  The pass is idempotent.
#[must_use]
pub fn folding_ranges(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> Vec<FoldingRange> {
    if source.is_empty() {
        return Vec::new();
    }

    let analysis = crate::source_structure::analyse_document(
        source,
        dialect,
        registry,
        LexerConfig::for_profile(Some(dialect)),
    );
    folding_ranges_with_analysis(source, &analysis)
}

/// Folding geometry from the document's retained complete source, full lexer
/// configuration and actual Registry/context generation. Source roles and
/// declarations are readonly applicability; they grant no runtime body entry.
#[must_use]
pub fn folding_ranges_with_analysis(source: &str, analysis: &AnalysisResult) -> Vec<FoldingRange> {
    // Implementation contract: naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md

    let Some(config) = analysis.body_lexer_config else {
        return Vec::new();
    };
    if !analysis.matches_original_source_image(&tcl_lexer::SourceImage::document(source), config) {
        return Vec::new();
    }
    if analysis.resolved_registry().is_none() {
        return Vec::new();
    }
    let line_index = LineIndex::new(source);
    let mut seen: FxHashSet<(u32, u32)> = FxHashSet::default();
    let mut ranges = Vec::new();
    collect_comment_folds(source, config, &mut seen, &mut ranges);
    collect_continuation_folds(source, config, &line_index, &mut seen, &mut ranges);
    if let Some(structure) =
        crate::source_structure::SourceStructure::capture(source, Some(analysis), config)
    {
        for body in structure.bodies {
            emit_body_span_fold(body, source, &line_index, &mut seen, &mut ranges);
        }
        for (region, depth) in structure.scripts {
            if let Some(script) = source.get(region.as_range()) {
                let comments = tcl_lexer::comment_line_starts(script, config.at_depth(depth))
                    .into_iter()
                    .collect();
                collect_comment_folds_from_facts(
                    script,
                    line_index.line_at(region.start()),
                    &comments,
                    &mut seen,
                    &mut ranges,
                );
            }
        }
    }
    normalise_overlaps(ranges)
}

/// Return a fold end line that leaves the closing ``}`` visible.
///
/// When a braced body's last content byte sits on the same line as
/// its closing ``}``, trim the fold end up by one so sibling folds
/// remain disjoint (the `} else {` regression — VS Code's folding
/// tree-builder rejects partially overlapping siblings).  Bodies
/// terminated by a newline before ``}`` keep their end line as-is;
/// unterminated bodies (no closing ``}`` yet — common while the
/// user is mid-edit) also keep their end line.
fn adjust_body_end_line(source: &str, end_offset: usize, end_line: u32) -> u32 {
    let bytes = source.as_bytes();
    if end_offset >= bytes.len() {
        return end_line;
    }
    if bytes[end_offset] == b'\n' {
        return end_line;
    }
    if end_offset + 1 < bytes.len() && bytes[end_offset + 1] == b'}' {
        return end_line.saturating_sub(1);
    }
    end_line
}

fn push_unique(
    seen: &mut FxHashSet<(u32, u32)>,
    ranges: &mut Vec<FoldingRange>,
    start_line: u32,
    end_line: u32,
    kind: FoldKind,
) {
    if end_line > start_line && seen.insert((start_line, end_line)) {
        ranges.push(FoldingRange {
            start_line,
            end_line,
            kind,
        });
    }
}

fn emit_body_span_fold(
    span: tcl_lexer::Span,
    source: &str,
    line_index: &LineIndex,
    seen: &mut FxHashSet<(u32, u32)>,
    ranges: &mut Vec<FoldingRange>,
) {
    if span.is_empty() {
        return;
    }
    let start_line = line_index.line_at(span.start());
    let end_offset = span.end().saturating_sub(1) as usize;
    let raw_end_line = line_index.line_at(span.end().saturating_sub(1));
    if start_line < raw_end_line {
        let end_line = adjust_body_end_line(source, end_offset, raw_end_line);
        push_unique(seen, ranges, start_line, end_line, FoldKind::Region);
    }
}

/// Walk lines and emit folds for runs of consecutive ``#`` comment
/// lines.  An internal block (one followed by a non-comment line)
/// needs at least three lines; a trailing block at end-of-file needs
/// at least two.
///
/// Shared with the BIG-IP folding path ([`crate::bigip::folding_ranges`]),
/// which reuses it verbatim so a comment block folds identically whether
/// it sits in Tcl source or in a `.conf`.
pub(crate) fn collect_comment_folds(
    source: &str,
    config: tcl_lexer::LexerConfig,
    seen: &mut FxHashSet<(u32, u32)>,
    ranges: &mut Vec<FoldingRange>,
) {
    let comment_lines = tcl_lexer::comment_line_starts(source, config)
        .into_iter()
        .collect();
    collect_comment_folds_from_facts(source, 0, &comment_lines, seen, ranges);
}

/// Collect comment folds from one script region. Nested regions are reached
/// only through registry-declared body arguments, so a braced data literal is
/// never mistaken for executable Tcl source.
pub(crate) fn collect_comment_folds_from_facts(
    source: &str,
    base_line: u32,
    comment_lines: &FxHashSet<u32>,
    seen: &mut FxHashSet<(u32, u32)>,
    ranges: &mut Vec<FoldingRange>,
) {
    let lines: Vec<&str> = source.split('\n').collect();
    let mut block_start: Option<usize> = None;
    for (i, _) in lines.iter().enumerate() {
        if comment_lines.contains(&u32::try_from(i).expect("line index fits u32")) {
            if block_start.is_none() {
                block_start = Some(i);
            }
        } else {
            if let Some(start) = block_start
                && i - start >= 2
            {
                let s =
                    base_line.saturating_add(u32::try_from(start).expect("line index fits u32"));
                let e =
                    base_line.saturating_add(u32::try_from(i - 1).expect("line index fits u32"));
                if seen.insert((s, e)) {
                    ranges.push(FoldingRange {
                        start_line: s,
                        end_line: e,
                        kind: FoldKind::Comment,
                    });
                }
            }
            block_start = None;
        }
    }
    // Trailing comment block at EOF.
    if let Some(start) = block_start {
        let end = lines.len().saturating_sub(1);
        if end > start {
            let s = base_line.saturating_add(u32::try_from(start).expect("line index fits u32"));
            let e = base_line.saturating_add(u32::try_from(end).expect("line index fits u32"));
            if seen.insert((s, e)) {
                ranges.push(FoldingRange {
                    start_line: s,
                    end_line: e,
                    kind: FoldKind::Comment,
                });
            }
        }
    }
}

/// Collect folds for commands spread across multiple physical lines
/// via `\<newline>` continuations.
///
/// Each backslash-newline at a word boundary lexes to a `Sep` token
/// that starts at the backslash (ordinary whitespace Seps start with a
/// space/tab), so the set of continued lines — the lines bearing a
/// trailing `\` — falls straight out of the token stream. A command
/// spanning lines `a..=a+k` has continuations on lines `a..=a+k-1`;
/// consecutive continued lines therefore fold into one region from the
/// first continued line through the line after the last continuation.
fn collect_continuation_folds(
    source: &str,
    config: LexerConfig,
    line_index: &LineIndex,
    seen: &mut FxHashSet<(u32, u32)>,
    ranges: &mut Vec<FoldingRange>,
) {
    let Ok(tokens) = Lexer::with_config(source, config).tokenise_all() else {
        return;
    };
    let bytes = source.as_bytes();
    let mut continued: BTreeSet<u32> = BTreeSet::new();
    for tok in &tokens {
        if tok.kind != TokenType::Sep {
            continue;
        }
        let start = tok.span.start();
        if bytes.get(start as usize) == Some(&b'\\') {
            continued.insert(line_index.line_at(start));
        }
    }

    // Emit one fold per maximal run of consecutive continued lines.
    let mut iter = continued.into_iter();
    let Some(mut run_start) = iter.next() else {
        return;
    };
    let mut prev = run_start;
    for line in iter {
        if line != prev + 1 {
            push_unique(seen, ranges, run_start, prev + 1, FoldKind::Region);
            run_start = line;
        }
        prev = line;
    }
    push_unique(seen, ranges, run_start, prev + 1, FoldKind::Region);
}

/// Trim partially overlapping sibling folds so the returned ranges
/// are pairwise disjoint or properly nested.
///
/// VS Code's folding tree-builder silently drops or misplaces ranges
/// that share a boundary line without one containing the other; the
/// individual collectors already try to avoid this via
/// [`adjust_body_end_line`], but a belt-and-suspenders post-pass
/// keeps the output well-formed even if a future collector forgets
/// the invariant.
///
/// `FoldingRange::end_line` is inclusive, so two ranges that share a
/// boundary line (e.g. `[0, 5]` and `[5, 10]`) both include the
/// shared line and are neither disjoint nor strictly nested. When
/// that pattern slips past the collectors:
///
/// * An already-emitted parent that overlaps the next range gets
///   trimmed back by one line, or dropped if trimming would leave
///   a degenerate fold.
/// * A range that extends past its (new) parent gets trimmed down
///   to the parent's end, or dropped if that would leave it
///   degenerate.
///
/// A final dedup pass drops any duplicate `(start, end, kind)`
/// triples produced by the trimming.
///
/// The pass is idempotent — running it on already-normalised input
/// returns the same set.
#[must_use]
pub fn normalise_overlaps(ranges: Vec<FoldingRange>) -> Vec<FoldingRange> {
    if ranges.is_empty() {
        return ranges;
    }

    // Sort by start ascending, end descending so parents come before
    // children and equal-start ranges with larger spans come first.
    let mut ordered = ranges;
    ordered.sort_by(|a, b| {
        a.start_line
            .cmp(&b.start_line)
            .then_with(|| b.end_line.cmp(&a.end_line))
    });

    // working[i] may be replaced in-place (to trim an already-emitted
    // parent) or set to None to drop it outright. stack holds indices
    // of currently-open ancestors; entries always reference a live
    // (non-None) working slot — we only set an entry to None
    // immediately before popping its index off the stack.
    let mut working: Vec<Option<FoldingRange>> = Vec::with_capacity(ordered.len());
    let mut stack: Vec<usize> = Vec::new();

    'next: for mut r in ordered {
        // Close or trim ancestors that conflict with r's start.
        while let Some(&top) = stack.last() {
            // Defensive: a stack entry should always reference a live
            // working slot (we only set a slot to None immediately
            // before popping). Bail out safely if the invariant ever
            // breaks instead of unwrapping into a panic.
            let Some(parent) = working[top] else {
                stack.pop();
                continue;
            };
            if parent.end_line < r.start_line {
                stack.pop();
                continue;
            }
            if parent.end_line == r.start_line {
                // Inclusive end_line: a shared boundary still
                // overlaps, so trim the parent back by one line if
                // that leaves a useful fold, otherwise drop it.
                if parent.end_line.saturating_sub(1) > parent.start_line {
                    working[top] = Some(FoldingRange {
                        start_line: parent.start_line,
                        end_line: parent.end_line - 1,
                        kind: parent.kind,
                    });
                } else {
                    working[top] = None;
                }
                stack.pop();
                continue;
            }
            break;
        }

        // Trim r down to fit inside its (new) parent, if any.
        let parent_end = stack
            .last()
            .and_then(|&top| working[top])
            .and_then(|p| (p.end_line < r.end_line).then_some((p.end_line, p.start_line)));
        if let Some((p_end, _p_start)) = parent_end {
            if p_end <= r.start_line {
                // Trim would leave r degenerate or inverted — drop it.
                continue 'next;
            }
            r = FoldingRange {
                start_line: r.start_line,
                end_line: p_end,
                kind: r.kind,
            };
        }

        working.push(Some(r));
        stack.push(working.len() - 1);
    }

    // De-duplicate: trimming may have collapsed distinct inputs onto
    // the same (start, end, kind) triple.
    let mut seen: FxHashSet<(u32, u32, FoldKind)> = FxHashSet::default();
    let mut result: Vec<FoldingRange> = Vec::with_capacity(working.len());
    for slot in working {
        let Some(r) = slot else { continue };
        if seen.insert((r.start_line, r.end_line, r.kind)) {
            result.push(r);
        }
    }
    result
}
