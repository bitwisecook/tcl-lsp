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

//! Authoritative span/range accessors for delimited word tokens.
//!
//! The source-aware closer accessors `word_closer_offset` /
//! `word_end_position` derive a delimited
//! word's closing `}` / `]` / `"` from the lexer's content geometry —
//! **not** by re-deriving `tok.end.offset + 1`, which overshoots an
//! empty `{}` / `[]` / `""` (a trailing empty `{}` swallows
//! the enclosing body's `}`).
//!
//! These are the lossless, source-aware primitives the concrete syntax
//! tree and any caller that needs to *slice source* (a
//! refactor edit extracting a word's raw text) build on.  Command/word
//! *ranges* owned by the segmenter use the inner-end convention and
//! widen only when they need the closer — see
//! [`crate::SourceMap::range_positions`] and the segmenter's
//! `command_span`.
//!
//! The [`Token`] carries only a [`Span`], with text and positions
//! resolved on demand through a [`SourceMap`].  These accessors
//! therefore take `&SourceMap` to recover a word's source geometry.
//!
//! [`close_quote_offset`] and [`word_closer_offset_at`] /
//! [`word_span_at`] are the token-free members of the family.
//! [`close_quote_offset`] answers the same "where does this word close?"
//! question for a `"…"` word from a bare byte offset;
//! [`word_closer_offset_at`] answers it for **any** delimited word from
//! the word's own lexer [`Span`], for callers that kept a span but not
//! the [`Token`] it came from (an optimiser pass rewriting from a CFG
//! terminator's condition span, a rename edit built from an analysis
//! reference span, the explorer widening an IR range).
//!
//! [`Token`]: crate::Token
//! [`Span`]: crate::Span
//! [`SourceMap`]: crate::SourceMap

use tcl_dialect::{ArrayIndexSyntax, BracedVarStyle};

use crate::source_map::{SourceMap, token_bytes_in};
use crate::tokens::{ByteCol, SourcePosition, Token, TokenType};

/// The closing delimiter for an opening `"` / `{` / `[`, or `None`.
const fn closer_for(opener: u8) -> Option<u8> {
    match opener {
        b'"' => Some(b'"'),
        b'{' => Some(b'}'),
        b'[' => Some(b']'),
        _ => None,
    }
}

/// C's error when a `${…}` reference never closes — `Tcl_ParseVarName`'s
/// `missing close-brace for variable name`, raised identically by 8.6.16
/// (`tclParse.c:1410`) and 9.0.4 (`tclParse.c:1327`).
///
/// Both `subst` engines report the unterminated form with this exact text, so
/// the spelling has one owner rather than a copy per engine.
pub const MISSING_CLOSE_BRACE_FOR_VAR: &str = "missing close-brace for variable name";

/// C Tcl's parse error when a raw byte forbidden by the active array-index
/// grammar appears in a `$name(index)` read.
pub const INVALID_CHARACTER_IN_ARRAY_INDEX: &str = "invalid character in array index";

/// How a source-level `$name(index)` scan ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrayIndexEnd {
    /// A closing `)` was found; the offset is one byte past it.
    Closed(usize),
    /// No closing `)` was found.
    Unterminated,
}

/// Result of [`scan_array_index`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrayIndexScan {
    /// Where the structural scan ended.
    pub end: ArrayIndexEnd,
    /// The first raw source byte rejected by the release grammar, if any.
    pub invalid: Option<usize>,
}

/// Jim's parenthesis-body boundary, starting just after its opening `(`.
/// Escapes hide one byte and plain parentheses nest. The returned offset is
/// on the matched `)`, or at the recovered end when the body is unterminated.
/// This is shared by expression sugar and dictionary-index source readers.
pub(crate) fn jim_parenthesis_body_end(source: &[u8], start: usize) -> usize {
    let mut at = start;
    let mut depth = 1_u32;
    let mut last_close = None;
    while let Some(&byte) = source.get(at) {
        match byte {
            b'\\' if at + 1 < source.len() => {
                at += 2;
                continue;
            }
            b'(' => depth += 1,
            b')' => {
                last_close = Some(at);
                depth -= 1;
                if depth == 0 {
                    return at;
                }
            }
            _ => {}
        }
        at += 1;
    }
    last_close.map_or(at, |close| close + 1)
}

/// Scan the `$name(index)` beginning at `open_parenthesis`.
///
/// This is the single structural owner used by the main lexer, expression
/// lexer, and runtimes. The index ends at the first token-level `)`, not the
/// first byte with that value: escapes, complete `[…]` command substitutions,
/// `${…}` references, and nested `$name(…)` references are skipped as units.
/// Only raw bytes left at index token level are passed to
/// [`ArrayIndexSyntax::rejects_literal`].
///
/// The nested-variable scan is iterative. A depth counter records which `)`
/// closes a nested array reference, avoiding the native-stack recursion and
/// consumer-specific depth caps the previous three scanners carried.
#[must_use]
pub fn scan_array_index(
    source: &[u8],
    open_parenthesis: usize,
    syntax: ArrayIndexSyntax,
    braced_var: BracedVarStyle,
) -> ArrayIndexScan {
    scan_array_index_in(
        source,
        open_parenthesis,
        crate::LexerConfig {
            array_index: syntax,
            braced_var,
            ..crate::LexerConfig::default()
        },
    )
}

/// Scan one array index under the complete retained source configuration.
/// Nested command substitutions and braced variable references use that same
/// configuration. This provides source boundaries and lexical errors only.
#[must_use]
pub fn scan_array_index_in(
    source: &[u8],
    open_parenthesis: usize,
    config: crate::LexerConfig,
) -> ArrayIndexScan {
    let syntax = config.array_index;
    let braced_var = config.braced_var;
    if source.get(open_parenthesis) != Some(&b'(') {
        return ArrayIndexScan {
            end: ArrayIndexEnd::Unterminated,
            invalid: None,
        };
    }
    let mut position = open_parenthesis + 1;
    let mut nested_indices: u32 = 0;
    let mut first_invalid = None;
    while position < source.len() {
        match source[position] {
            b')' if nested_indices == 0 => {
                return ArrayIndexScan {
                    end: ArrayIndexEnd::Closed(position + 1),
                    invalid: first_invalid,
                };
            }
            b')' => {
                nested_indices -= 1;
                position += 1;
            }
            b'\\' => position = (position + 2).min(source.len()),
            b'[' => {
                let Some(end) = command_substitution_end_bytes_in(source, position, config) else {
                    return ArrayIndexScan {
                        end: ArrayIndexEnd::Unterminated,
                        invalid: first_invalid,
                    };
                };
                position = end;
            }
            b'$' => {
                let after_dollar = position + 1;
                if source.get(after_dollar) == Some(&b'{') {
                    match braced_var_name_end(source, after_dollar + 1, braced_var) {
                        BracedVarEnd::Closed(close) => position = close + 1,
                        BracedVarEnd::Unterminated => {
                            return ArrayIndexScan {
                                end: ArrayIndexEnd::Unterminated,
                                invalid: first_invalid,
                            };
                        }
                    }
                    continue;
                }
                position = tcl_core_types::naming::scan_var_name_end(source, after_dollar);
                if position > after_dollar && source.get(position) == Some(&b'(') {
                    nested_indices += 1;
                    position += 1;
                }
            }
            byte => {
                if first_invalid.is_none() && syntax.rejects_literal(byte) {
                    first_invalid = Some(position);
                }
                position += 1;
            }
        }
    }
    ArrayIndexScan {
        end: ArrayIndexEnd::Unterminated,
        invalid: first_invalid,
    }
}

/// Where a `${…}` variable name ends — the result of [`braced_var_name_end`].
///
/// Modelled as an explicit two-way outcome rather than an `Option<usize>`
/// because "no closer" is **not** a benign miss: C raises
/// [`MISSING_CLOSE_BRACE_FOR_VAR`] there. An `Option` invited each consumer to
/// invent its own recovery — the VM's `?` emitted the whole `${…}` literally
/// and the runtime's `.unwrap_or(len)` swallowed the rest of the template —
/// so two engines disagreed with C and with each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BracedVarEnd {
    /// The `}` closing the name sits at this byte offset.
    Closed(usize),
    /// No `}` closes the name. Evaluating engines must raise
    /// [`MISSING_CLOSE_BRACE_FOR_VAR`]; a lenient tokeniser may instead treat
    /// the name as running to end-of-input.
    Unterminated,
}

/// Where the `${…}` variable reference whose **name starts at `name_start`**
/// (the byte just past the `${`) ends.
///
/// This is the one release-aware `${…}` close rule. `Tcl_ParseVarName` changed
/// between the 8.x family and 9.x, and the difference is observable:
///
/// - [`BracedVarStyle::Tcl9Nesting`] (9.0.4 `tclParse.c:1315`) tracks nested
///   `{…}` pairs and consumes `\X` as an inert two-character unit, so
///   `${a{b}c}` names the variable `a{b}c` and `${a\}b}` names `a\}b`.
/// - [`BracedVarStyle::FirstClose`] (8.6.16 `tclParse.c:1398`) ends the name at
///   the **first** literal `}` with no nesting and no backslash processing, so
///   `${a{b}c}` names `a{b` and `c}` is ordinary word text.
///
/// The nesting rule also *widens* what counts as unterminated: `${a\}` closes
/// under 8.x (the name is `a\`) but is unterminated under 9.x, because the
/// `\}` is inert and no closer remains. Verified against both oracles.
///
/// The consumers on the **`subst`/tokeniser** surface all resolve the form
/// here rather than re-implementing a scan — the lexer's own `parse_var` and
/// array-index scans, and both `subst` engines — because an engine that
/// hard-codes one release's rule answers `subst {${a{b}c}}` wrongly on the
/// other.
///
/// Two surfaces are deliberately **not** covered here:
///
/// - the **compiled-word** path (`segmenter`/`values`/`helpers`), whose pair of
///   `${…}` decoders still disagree with each other;
/// - the runtime's **script-word** path,
///   `runtime/rust/src/parse.rs::build_word`, which reads `${…}` from a lexed
///   `TokenType::Var` rather than through this scan and so keeps the lenient
///   run-to-end-of-input behaviour on an unterminated form.
///
/// Both stay outside this consolidation; only the `subst`/tokeniser
/// surface is consolidated on this owner.
///
/// `src` need not be valid UTF-8. The scan steps a byte at a time, which is
/// safe because the only bytes it reacts to — `{`, `}`, `\` — are ASCII, and
/// no byte of a multi-byte UTF-8 sequence is below `0x80`: a lead byte is
/// `0xc2..=0xf4` and a continuation byte `0x80..=0xbf`. So a multi-byte
/// character can neither be mistaken for a delimiter nor be split in a way
/// that invents one, and this agrees byte for byte with the lexer's
/// `char`-based walk.
#[must_use]
pub fn braced_var_name_end(src: &[u8], name_start: usize, style: BracedVarStyle) -> BracedVarEnd {
    let n = src.len();
    let mut i = name_start;
    if !style.nests() {
        // 8.x: scan to the first literal `}`; `{` and `\` are name characters.
        while i < n && src[i] != b'}' {
            i += 1;
        }
        return if i < n {
            BracedVarEnd::Closed(i)
        } else {
            BracedVarEnd::Unterminated
        };
    }
    let mut depth: u32 = 0;
    while i < n {
        match src[i] {
            b'}' if depth == 0 => return BracedVarEnd::Closed(i),
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
            }
            b'\\' => {
                // The backslash and the byte after it are one inert unit, so an
                // escaped `}` does not close the reference. A trailing lone
                // backslash therefore runs the scan off the end — unterminated,
                // exactly as 9.x reports `${a\`.
                i += 2;
            }
            _ => i += 1,
        }
    }
    BracedVarEnd::Unterminated
}

/// Position of the closing delimiter one byte past *end*.
///
/// *`last_inner`* is the byte
/// at `end.offset` (the last byte inside the word).  When it is a
/// newline the closer sits at column 0 of the next line, so the
/// line/column advance accordingly — keeping them consistent with
/// `offset` for line/column-based consumers.
///
/// Only `\n` breaks a line, matching [`crate::LineIndex`]'s `\n`-only model.
/// A bare `\r` last-inner byte is *not* a line break,
/// so treating it as one would place the closer at a line/column
/// `position_at` never reports — an inconsistent, nonexistent position.
fn closer_position(end: SourcePosition, last_inner: Option<u8>) -> SourcePosition {
    if last_inner == Some(b'\n') {
        SourcePosition::new(end.line + 1, ByteCol::new(0), end.offset + 1)
    } else {
        SourcePosition::new(
            end.line,
            ByteCol::new(end.character.get() + 1),
            end.offset + 1,
        )
    }
}

/// Byte offset of *tok*'s closing `}` / `]` / `"` in the source, or `None`.
///
/// The authoritative way to locate a delimited word's closing delimiter
/// for a caller that needs to *slice source* (e.g. extracting the raw
/// argument text of a refactor edit).  It must be called rather than
/// re-deriving the position as `tok.span.end()`: the lexer follows the
/// inner-end convention (a braced/bracketed/quoted word's span ends one
/// byte *before* the closer) **except** for an empty `{}` / `[]` / `""`,
/// whose span already covers the closer.  [`SourceMap::token_text`] is
/// the discriminator — an empty word has none — so the closer is at the
/// inclusive end when the word is empty and one byte past it otherwise.
/// Deriving emptiness from the token text keeps this correct for quoted
/// words whose inner text contains backslash escapes (`"a\"b"`) and for
/// a non-empty word whose last inner byte is itself a closer (`{a\}}`).
///
/// Returns `None` when *tok* does not begin with an opening delimiter, or
/// when the word is unterminated (the computed position is not the
/// matching closer).  *tok* and *sm* must share a coordinate frame.
#[must_use]
pub fn word_closer_offset(sm: &SourceMap<'_>, tok: Token) -> Option<u32> {
    token_closer_offset(sm.source_bytes(), tok)
}

fn token_closer_offset(source: &[u8], tok: Token) -> Option<u32> {
    let bytes = source;
    let start = tok.span.start();
    let opener = *bytes.get(start as usize)?;
    let closer = if tok.kind == TokenType::ExprSugar {
        b')'
    } else {
        closer_for(opener)?
    };
    // `end.offset` is `tok.end.offset` (inclusive end): the
    // last inner byte for a non-empty word, or the closer itself for an
    // empty `{}` / `[]` / `""`.
    let end = tok.span.end().saturating_sub(1).max(start);
    let closer_off = if token_bytes_in(source, tok).is_empty() {
        end
    } else {
        end + 1
    };
    if bytes.get(closer_off as usize) == Some(&closer) {
        Some(closer_off)
    } else {
        None
    }
}

/// Byte offset immediately **after** *tok*'s last source byte — the point
/// at which a further word can be appended to the command *tok* belongs to.
///
/// This is the anchor a quick-fix uses when it splices an extra trailing
/// argument onto an invocation (`catch BODY` → `catch BODY result`).  It
/// must be derived from the word's own geometry rather than from the
/// command-head token: a body-bearing command's head span covers only the
/// word `catch`, so anchoring there writes the new word *before* the body
/// and silently re-assigns every argument position.
///
/// For a delimited word this is one byte past its closing `}` / `]` / `"`
/// (via [`word_closer_offset`], so an empty `{}` / `[]` / `""` is not
/// overshot).  For a bare word — and for an unterminated delimited word,
/// where no closer exists to step over — the token span's exclusive end is
/// already the append point.
#[must_use]
pub fn word_append_offset(sm: &SourceMap<'_>, tok: Token) -> u32 {
    match word_closer_offset(sm, tok) {
        Some(closer) => closer.saturating_add(1),
        None => tok.span.end(),
    }
}

/// The **whole written word** *tok* denotes, closing delimiter included.
///
/// # Why this exists — the inner-end trap, in plain English
///
/// A [`Token`]'s own `span` does *not* cover the word's closing delimiter.
/// The lexer records where the word's **content** ends, not where the word
/// ends, so for `[foo]`, `{foo}` and `"foo"` the `]` / `}` / `"` sits one
/// byte *past* `tok.span.end()`.  Slicing the source with the raw span
/// therefore yields a word with its tail lopped off, and any diagnostic
/// anchored on the raw span underlines one character short — or, when the
/// word is written across a line continuation, underlines a region that
/// stops mid-word on the wrong line.
///
/// Worked example — the source `[Dog new] bark`, with byte offsets:
///
/// ```text
///   offset:  0 1 2 3 4 5 6 7 8 9 …
///   byte:    [ D o g _ n e w ] _ b a r k
///                            ^
///                            the `]` lives at offset 8
///
///   tok.span            == 0..8    →  source[0..8] == "[Dog new"    <- wrong
///   word_span(sm, tok)  == 0..9    →  source[0..9] == "[Dog new]"   <- right
/// ```
///
/// The naive fix — "just add one" — is wrong twice over, which is exactly
/// why this helper exists instead of a `+ 1` at each call site:
///
/// * An **empty** group (`{}` / `[]` / `""`) is the exception: the lexer
///   already extends its span over the closer, so `+ 1` overshoots into
///   whatever follows.  A trailing empty `{}` would swallow the enclosing
///   body's own `}`.
/// * A word whose last *inner* byte happens to be a closer (`{a\}}`) fools
///   a naive "does the text already end with the closer?" check into
///   skipping the widening it really does need.
///
/// [`word_closer_offset`] settles both cases from the lexer's own content
/// geometry; this is the [`Span`]-returning wrapper over it.  For a bare
/// word, or a word left unterminated at end of input, the token span is
/// already the whole word and is returned unchanged.
///
/// # Known gap: `${name}`
///
/// [`word_closer_offset`] keys the closer off the word's **opening byte**,
/// and a braced *variable* word opens with `$`, not with a delimiter — so a
/// `${name}` word's closing `}` is not recovered here and its span comes
/// back one byte short.  The distinguishing fact is on the token
/// (`content_offset == 2` means `${` was stripped), so this is fixable, but
/// [`word_closer_offset`] is also the anchor several quick-fixes splice
/// against and widening it is a change in its own right — tracked
/// separately rather than smuggled in.  Callers that must handle `${name}`
/// today do it themselves (see `value_shapes`'s `orphaned_closer` step).
///
/// *tok* and *sm* must share a coordinate frame.
///
/// ```
/// use tcl_lexer::{Lexer, SourceMap, TokenType, word_span};
/// let src = "[Dog new] bark";
/// let sm = SourceMap::new(src);
/// let tok = Lexer::new(src)
///     .tokenise_all()
///     .unwrap()
///     .into_iter()
///     .find(|t| t.kind == TokenType::Cmd)
///     .unwrap();
/// assert_eq!(&src[tok.span.as_range()], "[Dog new");
/// assert_eq!(&src[word_span(&sm, tok).as_range()], "[Dog new]");
/// ```
///
/// [`Span`]: crate::Span
#[must_use]
pub fn word_span(sm: &SourceMap<'_>, tok: Token) -> crate::Span {
    crate::Span::new(tok.span.start(), word_append_offset(sm, tok))
}

/// Retain the selected token kind when widening an original component.
/// Token-free spans cannot distinguish Jim expression sugar from a literal
/// Tcl `$(` word.
pub(crate) fn token_word_span(source: impl AsRef<[u8]>, tok: Token) -> crate::Span {
    let end = token_closer_offset(source.as_ref(), tok).map_or(tok.span.end(), |at| at + 1);
    crate::Span::new(tok.span.start(), end)
}

/// Byte offset of the closing `}` / `]` / `"` of the word whose **lexer
/// span** is *span*, or `None`.
///
/// The token-free sibling of [`word_closer_offset`], for a caller that kept
/// a word's [`Span`](crate::Span) but not the [`Token`] it came from — an
/// optimiser pass holding a CFG terminator's condition span, a rename edit
/// built from an analysis reference span, the compiler explorer widening an
/// IR range.
/// Callers hand-rolling this arithmetic independently drift: a textual
/// `!text.ends_with('}')` guess makes a condition ending in a *nested*
/// empty pair — `while {$x eq {}}` — look already-widened, dropping the
/// outer `}` from the rewrite target.
///
/// *span* must be the lexer's own span for a whole delimited word: the
/// opening delimiter is its first byte and, by the inner-end convention,
/// the closer sits one byte past the span **except** for an empty
/// `{}` / `[]` / `""` / `${}`, whose span already covers it.  The empty
/// form is exactly a two-byte body after the opener, which is what
/// [`SourceMap::token_text`] reports as empty — so this agrees with
/// [`word_closer_offset`] byte for byte on every word token, without
/// needing the token.
///
/// Unlike [`word_closer_offset`] this also resolves the braced *variable*
/// form `${name}`: the span already encodes whichever
/// [`BracedVarStyle`](tcl_dialect::BracedVarStyle) the lexer applied, so
/// recovering the closer from it stays release-blind.
///
/// Returns `None` when the span is empty or out of bounds, when it does not
/// open with a delimiter, or when the word is unterminated (the computed
/// position is not the matching closer).
#[must_use]
pub fn word_closer_offset_at(source: impl AsRef<[u8]>, span: crate::Span) -> Option<u32> {
    let bytes = source.as_ref();
    let (start, end) = (span.start() as usize, span.end() as usize);
    if start >= end || end > bytes.len() {
        return None;
    }
    // A `${name}` word opens with `$`; every other delimited word opens
    // with the delimiter itself.
    let opener_len = usize::from(bytes[start] == b'$' && bytes.get(start + 1) == Some(&b'{'));
    let closer = closer_for(bytes[start + opener_len])?;
    let empty = end == start + opener_len + 2 && bytes[end - 1] == closer;
    let closer_off = if empty { end - 1 } else { end };
    if bytes.get(closer_off) == Some(&closer) {
        u32::try_from(closer_off).ok()
    } else {
        None
    }
}

/// The **whole written word** the lexer span *span* denotes, closing
/// delimiter included — the token-free sibling of [`word_span`].
///
/// Widens *span* through [`word_closer_offset_at`], so an empty
/// `{}` / `[]` / `""` / `${}` is never overshot and a word whose last inner
/// byte is itself a closer (`{a\}}`, `{$x eq {}}`) is never left short.  A
/// bare word, an unterminated word, and a span that is already the whole
/// word come back unchanged.
///
/// ```
/// use tcl_lexer::{Span, word_span_at};
/// // `{$x eq {}}` lexes with the span `{$x eq {}` — it already ends in a
/// // `}` (the inner empty pair's), yet still needs its own closer.
/// let src = "{$x eq {}}";
/// assert_eq!(&src[word_span_at(src, Span::new(0, 9)).as_range()], src);
/// // The empty pair's own span is already whole.
/// assert_eq!(word_span_at("{}", Span::new(0, 2)), Span::new(0, 2));
/// ```
#[must_use]
pub fn word_span_at(source: impl AsRef<[u8]>, span: crate::Span) -> crate::Span {
    match word_closer_offset_at(source, span) {
        Some(closer) => crate::Span::new(span.start(), closer.saturating_add(1)),
        None => span,
    }
}

/// Inclusive end [`SourcePosition`] covering *tok*'s closing delimiter.
///
/// The position-returning sibling of [`word_closer_offset`], for callers
/// that build a range/LSP position rather than slice by offset.  For a
/// delimited word it returns the position *of* the closing `}` / `]` /
/// `"` (with line/column advanced when the closer falls on the next
/// line); for an empty `{}` / `[]` / `""` the inclusive end already *is*
/// the closer, so the token's inclusive end is returned unchanged.  For
/// any non-delimited or unterminated token the inclusive end is returned
/// unchanged.  Unlike the segmenter's `command_span` widening this also
/// covers quoted `"..."` words.
#[must_use]
pub fn word_end_position(sm: &SourceMap<'_>, tok: Token) -> SourcePosition {
    let (_first, end) = sm.range_positions(tok.span);
    let Some(closer_off) = word_closer_offset(sm, tok) else {
        return end;
    };
    if closer_off == end.offset {
        // Empty `{}` / `[]` / `""`: the inclusive end already is the closer.
        return end;
    }
    let last_inner = sm.source_bytes().get(end.offset as usize).copied();
    closer_position(end, last_inner)
}

/// Byte offset of the `"` that closes the quoted word opening at
/// *`open_quote`*, or `None` when there is none.
///
/// The token-free sibling of [`word_closer_offset`], for a caller that
/// holds source text and a byte offset rather than a lexed [`Token`] — a
/// rewrite pass that has only an argv span, or a minifier folding a
/// `"…"` argument in place.  A caller hand-rolling the scan independently
/// risks skipping `\`-escapes but not command substitutions, so
/// `"a[foo "b"]c"` closes at the quote *opening* the inner `"b"` and any
/// edit made against that offset truncates the word mid-substitution.
///
/// The scan follows the same rules the lexer's own quoted-word and
/// command-substitution parsers use:
///
/// * a `\`-escape is skipped as one unit via [`crate::backslash_escape_end`], so
///   `\"` is content and `\[` opens nothing.  The release-blind (Tcl 9.0) form
///   is deliberate: the escape grammar is release-variant in *width*, but every
///   form's payload is hex or octal digits, none of which is a delimiter, so no
///   release's widths move a closing `"` or `]`;
/// * a `[…]` command substitution is skipped whole — quotes inside it
///   belong to the substituted command, not to this word — with brackets
///   nesting and a `]` inside a braced or quoted word of the inner
///   command left inert;
/// * a `#` at *command position* inside that substitution opens a Tcl
///   comment, so a `]` written in the comment is inert and does not end
///   the substitution early.
///
/// Returns `None` when *`open_quote`* does not point at a `"`, when the
/// word runs to end of input unterminated, or when an inner command
/// substitution is itself unterminated (no offset can then be trusted).
/// The offset is the closer itself, so an exclusive end is one past it.
///
/// ```
/// use tcl_lexer::close_quote_offset;
/// let src = r#"set x "a[foo "b"]c""#;
/// assert_eq!(close_quote_offset(src, 6), Some(src.len() - 1));
/// assert_eq!(close_quote_offset(r#""""#, 0), Some(1));
/// assert_eq!(close_quote_offset(r#""abc"#, 0), None);
/// ```
#[must_use]
pub fn close_quote_offset(source: impl AsRef<[u8]>, open_quote: usize) -> Option<usize> {
    close_quote_offset_in(source, open_quote, crate::LexerConfig::default())
}

/// Closing delimiter of an original quoted word under the selected nested grammar.
#[must_use]
pub fn close_quote_offset_in(
    source: impl AsRef<[u8]>,
    open_quote: usize,
    config: crate::LexerConfig,
) -> Option<usize> {
    let bytes = source.as_ref();
    if bytes.get(open_quote) != Some(&b'"') {
        return None;
    }
    let mut pos = open_quote + 1;
    while pos < bytes.len() {
        match bytes[pos] {
            b'"' => return Some(pos),
            b'\\' => {
                pos =
                    crate::substitution::backslash_escape_end_bytes_in(bytes, pos, config.escapes);
            }
            b'$' if bytes.get(pos + 1) == Some(&b'{') => {
                let BracedVarEnd::Closed(end) =
                    braced_var_name_end(bytes, pos + 2, config.braced_var)
                else {
                    return None;
                };
                pos = end + 1;
            }
            b'[' => pos = command_substitution_end_bytes_in(bytes, pos, config)?,
            _ => pos += 1,
        }
    }
    None
}

/// Byte offset one past the `]` closing the command substitution opening
/// at *`open_bracket`*, or `None` when it is unterminated.
///
/// The substituted script is read as `Tcl_ParseCommand` reads a nested
/// script: command by command, word by word. A word's first character
/// decides its kind, so a `{` or `"` opens a braced or quoted word only
/// there; inside a bare word both are ordinary text, and
/// `[string length a"]` ends at its `]`. A braced word nests its braces
/// and holds every `[`, `]` and `"` inert; a quoted word holds `]` and `{`
/// inert but opens a nested substitution at `[`. A `$` reads a variable
/// name as `Tcl_ParseVarName` does: a `${…}` name runs to the first `}`,
/// and an array index to its `)`, substitutions in it included. A
/// `\`-escape is inert everywhere, and a backslash-newline separates words
/// as a space does.
///
/// # Comments are part of the grammar here
///
/// At command position, leading whitespace skipped, an unescaped `#`
/// starts a comment that runs to the next unescaped newline, and every
/// `]`, `[`, `"` and `{` written in it is inert, so for
/// `"a[\n# ] comment\nset y "b"\n]c"` the substitution ends at the last
/// `]`. A backslash-newline counts as that leading whitespace, so a `#`
/// after one still opens a comment. A `#` inside a word is ordinary text.
#[must_use]
pub fn command_substitution_end(source: &str, open_bracket: usize) -> Option<usize> {
    command_substitution_end_bytes(source.as_bytes(), open_bracket)
}

/// [`command_substitution_end`] over raw bytes — the form
/// [`crate::word_parts`] scans with (a Tcl word is bytes to the runtimes).
pub(crate) fn command_substitution_end_bytes(bytes: &[u8], open_bracket: usize) -> Option<usize> {
    command_substitution_end_bytes_in(bytes, open_bracket, crate::LexerConfig::default())
}

/// One past the closing bracket in a script value, under its selected lexical configuration.
/// Returns `None` for an invalid opener or an unclosed substitution.
/// Braced variable names are inert name bytes, rather than script delimiters,
/// and end where the grammar's `${...}` close rule ends them.
#[must_use]
pub fn command_substitution_end_bytes_in(
    bytes: &[u8],
    open_bracket: usize,
    config: crate::LexerConfig,
) -> Option<usize> {
    match scan_command_substitution(
        bytes,
        open_bracket,
        Continuation::Script,
        config.braced_var,
        config.var_syntax,
        &mut |_| false,
    ) {
        SubstitutionEnd::Closed(end) => Some(end),
        SubstitutionEnd::Ghost(_) | SubstitutionEnd::Unterminated => None,
    }
}

/// Which backslash sequences continue a line.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Continuation {
    /// A script's bytes: a backslash-newline alone.
    Script,
    /// A document's source, which the channel reading it translates: a
    /// backslash before a CR or a CRLF as well.
    Document,
}

/// Where the scan of a command substitution ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubstitutionEnd {
    /// One past its closing `]`.
    Closed(usize),
    /// At the offset of the recovery ghost `]` that closed it.
    Ghost(usize),
    /// At the end of the source, unclosed.
    Unterminated,
}

/// Scan the command substitution opening at `open_bracket` word by word, as
/// [`command_substitution_end`] describes. `ghost` says whether a recovery
/// ghost `]` sits before the byte at an offset: a ghost closes the innermost
/// substitution open there, whatever word it is in, and is asked about once
/// per offset the scan stops at. `braced_var` is the release's `${...}` close
/// rule ([`braced_var_name_end`]), and `var_syntax` says which bytes continue
/// a `$name`.
///
/// The nesting lives on an explicit stack, so no depth of brackets can
/// exhaust the native one.
pub(crate) fn scan_command_substitution(
    bytes: &[u8],
    open_bracket: usize,
    continuation: Continuation,
    braced_var: BracedVarStyle,
    var_syntax: tcl_dialect::VarSyntax,
    ghost: &mut dyn FnMut(usize) -> bool,
) -> SubstitutionEnd {
    if bytes.get(open_bracket) != Some(&b'[') {
        return SubstitutionEnd::Unterminated;
    }
    let mut stack = vec![Nesting::Script {
        command_start: true,
    }];
    let mut pos = open_bracket + 1;
    let mut asked = None;
    while let Some(top) = stack.last_mut() {
        if asked != Some(pos) {
            asked = Some(pos);
            if ghost(pos) {
                while let Some(frame) = stack.pop() {
                    if matches!(frame, Nesting::Script { .. }) {
                        break;
                    }
                }
                if stack.is_empty() {
                    return SubstitutionEnd::Ghost(pos);
                }
                continue;
            }
        }
        let Some(&byte) = bytes.get(pos) else {
            return SubstitutionEnd::Unterminated;
        };
        match top {
            Nesting::Script { command_start } => {
                if is_word_space(byte) || (*command_start && matches!(byte, b'\n' | b';')) {
                    pos += 1;
                    continue;
                }
                if let Some(width) = continuation_width(bytes, pos, continuation) {
                    pos += width;
                    continue;
                }
                match byte {
                    b'#' if *command_start => pos = comment_end(bytes, pos, continuation),
                    b']' => {
                        stack.pop();
                        pos += 1;
                    }
                    b'\n' | b';' => {
                        *command_start = true;
                        pos += 1;
                    }
                    b'{' => {
                        *command_start = false;
                        match braced_word_end(bytes, pos) {
                            Some(end) => pos = end,
                            None => return SubstitutionEnd::Unterminated,
                        }
                    }
                    b'"' => {
                        *command_start = false;
                        pos += 1;
                        stack.push(Nesting::Quoted);
                    }
                    _ => {
                        *command_start = false;
                        stack.push(Nesting::Bare);
                    }
                }
            }
            Nesting::Bare => {
                if is_word_space(byte)
                    || matches!(byte, b'\n' | b';' | b']')
                    || continuation_width(bytes, pos, continuation).is_some()
                {
                    stack.pop();
                } else {
                    match word_char_end(bytes, pos, braced_var, var_syntax, &mut stack) {
                        Some(end) => pos = end,
                        None => return SubstitutionEnd::Unterminated,
                    }
                }
            }
            Nesting::Quoted | Nesting::Index => {
                let closer = if matches!(top, Nesting::Quoted) {
                    b'"'
                } else {
                    b')'
                };
                if byte == closer {
                    stack.pop();
                    pos += 1;
                } else {
                    match word_char_end(bytes, pos, braced_var, var_syntax, &mut stack) {
                        Some(end) => pos = end,
                        None => return SubstitutionEnd::Unterminated,
                    }
                }
            }
        }
    }
    SubstitutionEnd::Closed(pos)
}

/// What the scan of a command substitution is inside.
enum Nesting {
    /// A script, at the start of a command or between the words of one.
    Script { command_start: bool },
    /// A bare word, which whitespace, a command terminator or `]` ends.
    Bare,
    /// A quoted word, which the closing `"` ends.
    Quoted,
    /// An array variable's index, which `)` ends.
    Index,
}

/// Whether `byte` separates the words of a command (`TYPE_SPACE`).
const fn is_word_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\x0b' | b'\x0c')
}

/// The width of the line continuation, which separates words, starting at
/// `pos`, if one does.
fn continuation_width(bytes: &[u8], pos: usize, continuation: Continuation) -> Option<usize> {
    if bytes.get(pos) != Some(&b'\\') {
        return None;
    }
    match bytes.get(pos + 1) {
        Some(b'\n') => Some(2),
        Some(b'\r') if continuation == Continuation::Document => {
            Some(if bytes.get(pos + 2) == Some(&b'\n') {
                3
            } else {
                2
            })
        }
        _ => None,
    }
}

/// The offset of the newline ending the comment opening at `pos`, or the
/// end of the source; a backslash-escaped newline continues the comment.
fn comment_end(bytes: &[u8], mut pos: usize, continuation: Continuation) -> usize {
    while pos < bytes.len() {
        match bytes[pos] {
            b'\\' => pos += continuation_width(bytes, pos, continuation).unwrap_or(2),
            b'\n' => return pos,
            _ => pos += 1,
        }
    }
    bytes.len()
}

/// One past the `}` closing the braced word that opens at `pos`.
fn braced_word_end(bytes: &[u8], mut pos: usize) -> Option<usize> {
    let mut depth = 0u32;
    while pos < bytes.len() {
        match bytes[pos] {
            b'\\' => pos += 1,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(pos + 1);
                }
            }
            _ => {}
        }
        pos += 1;
    }
    None
}

/// One past the unit of a bare or quoted word, or of an array index, that
/// starts at `pos`: an escape, a character, or a substitution, whose
/// nesting it pushes on `stack`.
fn word_char_end(
    bytes: &[u8],
    pos: usize,
    braced_var: BracedVarStyle,
    var_syntax: tcl_dialect::VarSyntax,
    stack: &mut Vec<Nesting>,
) -> Option<usize> {
    match bytes[pos] {
        b'\\' => Some((pos + 2).min(bytes.len())),
        b'[' => {
            stack.push(Nesting::Script {
                command_start: true,
            });
            Some(pos + 1)
        }
        b'$' => variable_name_end(bytes, pos, braced_var, var_syntax, stack),
        _ => Some(pos + 1),
    }
}

/// One past the name of the variable whose `$` is at `dollar`, as
/// `Tcl_ParseVarName` reads it: a `${…}` name runs to its `}` under the
/// release's `braced_var` rule ([`braced_var_name_end`]), a bare name's
/// bytes are the dialect's `var_syntax` class, and a name followed by `(`
/// opens an index, pushed on `stack`. A `$` that opens no name is itself text.
fn variable_name_end(
    bytes: &[u8],
    dollar: usize,
    braced_var: BracedVarStyle,
    var_syntax: tcl_dialect::VarSyntax,
    stack: &mut Vec<Nesting>,
) -> Option<usize> {
    let pos = dollar + 1;
    if bytes.get(pos) == Some(&b'{') {
        return match braced_var_name_end(bytes, pos + 1, braced_var) {
            BracedVarEnd::Closed(close) => Some(close + 1),
            BracedVarEnd::Unterminated => None,
        };
    }
    let mut pos = tcl_core_types::naming::scan_var_name_end_with(
        bytes,
        pos,
        var_syntax.name_allows_high_bytes(),
    );
    // An empty name before `(` is the array with the empty name.
    if bytes.get(pos) == Some(&b'(') {
        stack.push(Nesting::Index);
        pos += 1;
    }
    Some(pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Lexer, SourceMap, Span, TokenType};

    #[test]
    fn jim_expression_component_extent_retains_its_actual_closer() {
        use tcl_dialect::model::{Family, Release, grammar};
        let config = crate::LexerConfig::from_grammar(grammar(Family::Jim, Release::JIM_0_84));
        for (source, content) in [
            ("$(k)", "k"),
            ("$()", ""),
            ("$(($a+1)*2)", "($a+1)*2"),
            (r"$(a\)b)", r"a\)b"),
            ("prefix$(k)", "k"),
        ] {
            let map = SourceMap::new(source);
            let token = Lexer::with_config(source, config)
                .tokenise_all()
                .unwrap()
                .into_iter()
                .find(|token| token.kind == TokenType::ExprSugar)
                .unwrap();
            assert_eq!(map.token_text(token), content, "{source}");
            assert_eq!(word_span(&map, token).end() as usize, source.len());
            assert_eq!(token_word_span(source, token), word_span(&map, token));
        }
        let source = "$(k";
        let map = SourceMap::new(source);
        let token = Lexer::with_config(source, config)
            .tokenise_all()
            .unwrap()
            .into_iter()
            .find(|token| token.kind == TokenType::ExprSugar)
            .unwrap();
        assert_eq!(word_closer_offset(&map, token), None);
        assert_eq!(word_span(&map, token), token.span);
    }

    #[test]
    fn array_index_source_mask_follows_the_release() {
        let scan = |source: &str, syntax| {
            scan_array_index(source.as_bytes(), 2, syntax, BracedVarStyle::Tcl9Nesting)
        };

        // Tcl 9's `TYPE_BAD_ARRAY_INDEX` rejects all of these literal bytes,
        // while Tcl 8's `Tcl_ParseVarName` passed only `TYPE_CLOSE_PAREN`.
        for source in ["$a({k})", "$a(\"k\")", "$a((k)", "$a(}k)"] {
            let modern = scan(source, ArrayIndexSyntax::Tcl9);
            assert!(modern.invalid.is_some(), "Tcl 9 must reject {source}");
            assert_eq!(modern.end, ArrayIndexEnd::Closed(source.len()));
            assert_eq!(scan(source, ArrayIndexSyntax::Tcl8).invalid, None);
        }

        // The source mask applies only before substitution. An escaped byte or
        // the value produced by a variable/command substitution is legal.
        for source in ["$a(\\{k\\})", "$a(${key})", "$a([format \\{])"] {
            assert_eq!(
                scan(source, ArrayIndexSyntax::Tcl9).invalid,
                None,
                "{source}"
            );
        }
    }

    /// The `${…}` close rule. `Tcl_ParseVarName` delimits the
    /// brace form differently in the 8.x family (`tclParse.c(8.6.16):1398` —
    /// first literal `}`) and in 9.x (`tclParse.c(9.0.4):1315` — brace depth
    /// plus inert `\X` pairs). Both `subst` engines and the lexer's own
    /// `parse_var` resolve the form here.
    #[test]
    fn braced_var_name_end_follows_the_release_rule() {
        use BracedVarEnd::{Closed, Unterminated};
        use BracedVarStyle::{FirstClose, Tcl9Nesting};
        let end = |src: &str, style| braced_var_name_end(src.as_bytes(), 2, style);

        // A plain name closes at the same place under both rules.
        assert_eq!(end("${abc}", Tcl9Nesting), Closed(5));
        assert_eq!(end("${abc}", FirstClose), Closed(5));
        // `${}` — the variable literally named "" — closes immediately.
        assert_eq!(end("${}", Tcl9Nesting), Closed(2));
        assert_eq!(end("${}", FirstClose), Closed(2));

        // Nested braces: 9.x balances them, 8.x stops at the first `}`.
        assert_eq!(end("${a{b}c}", Tcl9Nesting), Closed(7)); // name `a{b}c`
        assert_eq!(end("${a{b}c}", FirstClose), Closed(5)); // name `a{b`
        // Two levels deep.
        assert_eq!(end("${a{b{c}d}e}", Tcl9Nesting), Closed(11));
        assert_eq!(end("${a{b{c}d}e}", FirstClose), Closed(7));

        // An escaped `}` is inert in 9.x only.
        assert_eq!(end(r"${a\}b}", Tcl9Nesting), Closed(6)); // name `a\}b`
        assert_eq!(end(r"${a\}b}", FirstClose), Closed(4)); // name `a\`

        // Unterminated under both rules.
        assert_eq!(end("${abc", Tcl9Nesting), Unterminated);
        assert_eq!(end("${abc", FirstClose), Unterminated);
        assert_eq!(end("${a{b", Tcl9Nesting), Unterminated);
        assert_eq!(end("${a{b", FirstClose), Unterminated);

        // The nesting rule *widens* "unterminated": each of these closes under
        // 8.x but runs off the end under 9.x. Both halves match real tclsh —
        // 8.6.16 reports `can't read "a\"` / `can't read "a{b"` where 9.0.4
        // reports `missing close-brace for variable name`.
        assert_eq!(end("${a{b}", Tcl9Nesting), Unterminated);
        assert_eq!(end("${a{b}", FirstClose), Closed(5));
        assert_eq!(end(r"${a\}", Tcl9Nesting), Unterminated);
        assert_eq!(end(r"${a\}", FirstClose), Closed(4)); // name `a\`
        // A trailing lone backslash swallows the (absent) next byte in 9.x.
        assert_eq!(end(r"${a\", Tcl9Nesting), Unterminated);
        assert_eq!(end(r"${a\", FirstClose), Unterminated);

        // Multi-byte text is walked a whole character at a time, so a
        // continuation byte can never be mistaken for a delimiter.
        assert_eq!(end("${aéb}", Tcl9Nesting), Closed(6));
        assert_eq!(end("${aéb}", FirstClose), Closed(6));
        // A backslash before a multi-byte character consumes the whole
        // character, matching the lexer's `char`-based walk.
        assert_eq!(end("${a\\é}", Tcl9Nesting), Closed(6));
    }

    /// Lex `src` and return the first non-trivia token (the word under test).
    fn first_word(src: &str) -> Token {
        let toks = Lexer::new(src).tokenise_all().unwrap();
        *toks
            .iter()
            .find(|t| {
                !matches!(
                    t.kind,
                    TokenType::Sep | TokenType::Eol | TokenType::Eof | TokenType::Comment
                )
            })
            .expect("a word token")
    }

    /// Lex `src` and return the `nth` (0-based) non-trivia token.
    fn nth_word(src: &str, n: usize) -> Token {
        let toks = Lexer::new(src).tokenise_all().unwrap();
        *toks
            .iter()
            .filter(|t| {
                !matches!(
                    t.kind,
                    TokenType::Sep | TokenType::Eol | TokenType::Eof | TokenType::Comment
                )
            })
            .nth(n)
            .expect("an nth word token")
    }

    #[test]
    fn closer_offset_non_empty_braced_word() {
        // `{abc}` — span covers `{abc`, the closer `}` sits at span.end().
        let src = "{abc}";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        assert_eq!(tok.kind, TokenType::Str);
        let off = word_closer_offset(&sm, tok).unwrap();
        assert_eq!(off, 4);
        assert_eq!(src.as_bytes()[off as usize], b'}');
    }

    #[test]
    fn closer_offset_non_empty_command_sub() {
        // `[x]` — CMD token, span covers `[x`, closer `]` at span.end().
        let src = "[x]";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        assert_eq!(tok.kind, TokenType::Cmd);
        let off = word_closer_offset(&sm, tok).unwrap();
        assert_eq!(off, 2);
        assert_eq!(src.as_bytes()[off as usize], b']');
    }

    #[test]
    fn closer_offset_non_empty_quoted_word() {
        // `"ab"` lexes as ESC; the closer is the closing `"`. Unlike the
        // segmenter's Str/Cmd-only widening, this accessor covers quoted
        // words too.
        let src = "\"ab\"";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        assert_eq!(tok.kind, TokenType::Esc);
        let off = word_closer_offset(&sm, tok).unwrap();
        assert_eq!(off, 3);
        assert_eq!(src.as_bytes()[off as usize], b'"');
    }

    #[test]
    fn closer_offset_backslash_bearing_quoted_word() {
        // `"a\"b"` — the inner `\"` is an escaped quote, NOT the closer.
        // Emptiness keys on the token text (non-empty here), so the
        // accessor lands on the final `"`, not the escaped one.
        let src = "\"a\\\"b\"";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        let off = word_closer_offset(&sm, tok).unwrap();
        assert_eq!(off, 5);
        assert_eq!(src.as_bytes()[off as usize], b'"');
    }

    #[test]
    fn closer_offset_escaped_brace_in_braced_word() {
        // `{a\}}` — the `\}` is an escaped brace; the real closer is the
        // final `}` at span.end(). A byte-only "last inner byte is `}`?"
        // heuristic would wrongly treat this as an empty form.
        let src = "{a\\}}";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        let off = word_closer_offset(&sm, tok).unwrap();
        assert_eq!(off, 4);
        assert_eq!(src.as_bytes()[off as usize], b'}');
    }

    #[test]
    fn closer_offset_empty_braced_word_lands_on_own_closer() {
        // `{}` — span already covers both braces; the closer is the
        // inclusive end, NOT one byte past it.
        let src = "{}";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        let off = word_closer_offset(&sm, tok).unwrap();
        assert_eq!(off, 1);
        assert_eq!(src.as_bytes()[off as usize], b'}');
    }

    #[test]
    fn closer_offset_empty_command_sub() {
        let src = "[]";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        let off = word_closer_offset(&sm, tok).unwrap();
        assert_eq!(off, 1);
        assert_eq!(src.as_bytes()[off as usize], b']');
    }

    #[test]
    fn closer_offset_empty_quoted_word() {
        let src = "\"\"";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        let off = word_closer_offset(&sm, tok).unwrap();
        assert_eq!(off, 1);
        assert_eq!(src.as_bytes()[off as usize], b'"');
    }

    #[test]
    fn closer_offset_empty_brace_does_not_grab_enclosing_closer() {
        // An empty `{}` immediately followed by an
        // enclosing `}`. The empty brace's own closer is at offset 3;
        // the naive `span.end()` (offset 4) would point at the
        // *enclosing* `}` — an overshoot. This pins the faithful answer.
        let src = "a {}}";
        let sm = SourceMap::new(src);
        let empty_brace = nth_word(src, 1);
        assert_eq!(empty_brace.kind, TokenType::Str);
        assert_eq!(empty_brace.span.start(), 2);
        assert_eq!(empty_brace.span.end(), 4); // naive closer guess
        let off = word_closer_offset(&sm, empty_brace).unwrap();
        assert_eq!(off, 3, "must land on the empty brace's own closer");
        assert_ne!(off, 4, "must not overshoot into the enclosing `}}`");
    }

    #[test]
    fn closer_offset_none_for_bare_word() {
        let src = "foo bar";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        assert_eq!(tok.kind, TokenType::Esc);
        assert!(word_closer_offset(&sm, tok).is_none());
    }

    #[test]
    fn closer_offset_none_for_unterminated_braced_word() {
        // `{abc` runs to EOF with no closer — the computed position is
        // past the buffer, so the accessor reports `None`.
        let src = "{abc";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        assert!(word_closer_offset(&sm, tok).is_none());
    }

    #[test]
    fn end_position_non_empty_braced_word_advances_one() {
        // `{abc}` — inclusive end is the `c` (offset 3); the closer `}`
        // is one column further on the same line.
        let src = "{abc}";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        let pos = word_end_position(&sm, tok);
        assert_eq!(pos, SourcePosition::new(0, ByteCol::new(4), 4));
    }

    #[test]
    fn end_position_empty_brace_unchanged() {
        // `{}` — the inclusive end already is the closer, returned as-is.
        let src = "{}";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        let pos = word_end_position(&sm, tok);
        // Inclusive end of the span: offset 1, on the `}`.
        assert_eq!(pos, sm.range_positions(tok.span).1);
        assert_eq!(pos.offset, 1);
    }

    #[test]
    fn end_position_multiline_closer_advances_line() {
        // A braced body whose last inner byte is a newline: the closing
        // `}` sits at column 0 of the next line.
        let src = "{a\n}";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        assert_eq!(tok.kind, TokenType::Str);
        let pos = word_end_position(&sm, tok);
        assert_eq!(pos, SourcePosition::new(1, ByteCol::new(0), 3));
        assert_eq!(src.as_bytes()[pos.offset as usize], b'}');
    }

    #[test]
    fn end_position_bare_cr_is_not_a_line_break() {
        // `{a\r}` — the last inner byte is a bare `\r`. LineIndex counts only
        // `\n`, so the closer must stay on line 0; treating `\r`
        // as a break would report a position `position_at` never emits.
        let src = "{a\r}";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        assert_eq!(tok.kind, TokenType::Str);
        let pos = word_end_position(&sm, tok);
        // The closer `}` is at offset 3, same line, column 3.
        assert_eq!(pos, SourcePosition::new(0, ByteCol::new(3), 3));
        assert_eq!(src.as_bytes()[pos.offset as usize], b'}');
        // Consistent with the line model: position_at agrees.
        assert_eq!(pos, sm.position_at(3));
    }

    #[test]
    fn end_position_crlf_closer_advances_line() {
        // `{a\r\n}` — the last inner byte is `\n` (a real break), so the
        // closer moves to column 0 of the next line, as with a bare `\n`.
        let src = "{a\r\n}";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        assert_eq!(tok.kind, TokenType::Str);
        let pos = word_end_position(&sm, tok);
        assert_eq!(pos, SourcePosition::new(1, ByteCol::new(0), 4));
        assert_eq!(src.as_bytes()[pos.offset as usize], b'}');
    }

    #[test]
    fn end_position_bare_word_unchanged() {
        let src = "foo bar";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        let pos = word_end_position(&sm, tok);
        assert_eq!(pos, sm.range_positions(tok.span).1);
    }

    #[test]
    fn end_position_unterminated_unchanged() {
        let src = "{abc";
        let sm = SourceMap::new(src);
        let tok = first_word(src);
        let pos = word_end_position(&sm, tok);
        assert_eq!(pos, sm.range_positions(tok.span).1);
    }

    #[test]
    fn append_offset_lands_past_a_braced_body() {
        // `catch {error oops}` — a new trailing word
        // belongs immediately after the body's `}`, at offset 18.
        let src = "catch {error oops}";
        let sm = SourceMap::new(src);
        let body = nth_word(src, 1);
        assert_eq!(body.kind, TokenType::Str);
        let off = word_append_offset(&sm, body);
        assert_eq!(off, u32::try_from(src.len()).unwrap());
        assert_eq!(&src[..off as usize], "catch {error oops}");
    }

    #[test]
    fn append_offset_lands_past_a_multiline_braced_body() {
        let src = "catch {\n    error oops\n}";
        let sm = SourceMap::new(src);
        let body = nth_word(src, 1);
        let off = word_append_offset(&sm, body);
        assert_eq!(off, u32::try_from(src.len()).unwrap());
    }

    #[test]
    fn append_offset_does_not_overshoot_an_empty_body() {
        // `catch {}` — the empty brace's span already covers its closer, so
        // a naive `span.end() + 1` would land one byte past the buffer.
        let src = "catch {}";
        let sm = SourceMap::new(src);
        let body = nth_word(src, 1);
        let off = word_append_offset(&sm, body);
        assert_eq!(off, 8);
        assert_eq!(off, u32::try_from(src.len()).unwrap());
    }

    #[test]
    fn append_offset_after_a_bare_word() {
        let src = "catch $body";
        let sm = SourceMap::new(src);
        let body = nth_word(src, 1);
        let off = word_append_offset(&sm, body);
        assert_eq!(off, u32::try_from(src.len()).unwrap());
    }

    #[test]
    fn append_offset_after_a_quoted_word() {
        let src = "catch \"error oops\"";
        let sm = SourceMap::new(src);
        let body = nth_word(src, 1);
        let off = word_append_offset(&sm, body);
        assert_eq!(off, u32::try_from(src.len()).unwrap());
    }

    #[test]
    fn append_offset_after_a_command_substitution() {
        let src = "catch [get body]";
        let sm = SourceMap::new(src);
        let body = nth_word(src, 1);
        assert_eq!(body.kind, TokenType::Cmd);
        let off = word_append_offset(&sm, body);
        assert_eq!(off, u32::try_from(src.len()).unwrap());
    }

    #[test]
    fn span_closer_agrees_with_the_token_accessor() {
        // The token-free sibling must land on the same byte as
        // `word_closer_offset` for every word shape the family covers —
        // empty pairs, escaped closers, quoted words with escapes, and a
        // word whose last inner byte is a nested pair's closer.
        for src in [
            "puts {abc}",
            "puts {}",
            "puts {a\\}}",
            "puts {$x eq {}}",
            "puts [x]",
            "puts []",
            "puts \"ab\"",
            "puts \"\"",
            "puts \"a\\\"b\"",
            "puts plain",
            "puts {abc",
        ] {
            let sm = SourceMap::new(src);
            let tok = nth_word(src, 1);
            assert_eq!(
                word_closer_offset_at(src, tok.span),
                word_closer_offset(&sm, tok),
                "closer offset for {src:?}",
            );
            assert_eq!(
                word_span_at(src, tok.span),
                word_span(&sm, tok),
                "word span for {src:?}",
            );
        }
    }

    #[test]
    fn span_word_covers_a_nested_empty_pair() {
        // The span `{$x eq {}` already *ends* in a `}` — the
        // inner empty pair's closer — so a textual "does it end with `}`?"
        // test skips the widening the outer word really needs and the
        // rewrite target loses the outer brace.
        let src = "while {$x eq {}} {}";
        let sm = SourceMap::new(src);
        let cond = nth_word(src, 1);
        assert_eq!(&src[cond.span.as_range()], "{$x eq {}");
        let widened = word_span_at(src, cond.span);
        assert_eq!(&src[widened.as_range()], "{$x eq {}}");
        assert_eq!(widened, word_span(&sm, cond));
    }

    #[test]
    fn span_word_does_not_overshoot_a_nested_empty_pair() {
        // The `{}` argument's own span is already whole: widening it would
        // swallow the enclosing body's `}`.
        let src = "a {}}";
        assert_eq!(word_span_at(src, Span::new(2, 4)), Span::new(2, 4));
        assert_eq!(word_closer_offset_at(src, Span::new(2, 4)), Some(3));
    }

    #[test]
    fn span_word_does_not_overshoot_an_empty_command_substitution() {
        // `[x []]` — the inner empty `[]`'s span already covers its own
        // `]`, so widening it swallows the enclosing substitution's closer.
        // The optimiser's own deleted `full_word_span` byte-counter widened
        // here on the bare "next byte is the expected closer" rule.
        let src = "[x []]";
        assert_eq!(&src[Span::new(3, 5).as_range()], "[]");
        assert_eq!(word_span_at(src, Span::new(3, 5)), Span::new(3, 5));
    }

    #[test]
    fn span_word_covers_a_braced_variable() {
        // The `${name}` shape `word_closer_offset` cannot key off the
        // opening byte for: the span already encodes the lexer's
        // dialect-resolved name, so the closer is recoverable from it.
        assert_eq!(word_span_at("${x}", Span::new(0, 3)), Span::new(0, 4));
        // `${a{b}}` under Tcl 9 brace-nesting names `a{b}` — the span stops
        // before the *outer* `}`, exactly as the ordinary form does.
        assert_eq!(word_span_at("${a{b}}", Span::new(0, 6)), Span::new(0, 7));
    }

    #[test]
    fn span_word_leaves_the_degenerate_empty_variable_alone() {
        // `${}` immediately followed by an unrelated literal `}`: the
        // lexer already extended the span over the empty name's own
        // closer, so widening again would swallow the literal.
        assert_eq!(word_span_at("${}}", Span::new(0, 3)), Span::new(0, 3));
        assert_eq!(word_closer_offset_at("${}}", Span::new(0, 3)), Some(2));
    }

    #[test]
    fn span_word_leaves_undelimited_and_unterminated_words_alone() {
        assert_eq!(word_span_at("$x", Span::new(0, 2)), Span::new(0, 2));
        assert_eq!(word_span_at("plain", Span::new(0, 5)), Span::new(0, 5));
        assert_eq!(word_span_at("[x", Span::new(0, 2)), Span::new(0, 2));
        assert_eq!(word_span_at("${x", Span::new(0, 3)), Span::new(0, 3));
        assert_eq!(word_closer_offset_at("abc", Span::new(0, 0)), None);
        assert_eq!(word_closer_offset_at("abc", Span::new(0, 9)), None);
    }

    #[test]
    fn close_quote_plain_word() {
        let src = "\"abc\"";
        assert_eq!(close_quote_offset(src, 0), Some(4));
    }

    #[test]
    fn close_quote_empty_word() {
        // `""` — the closer is the very next byte.
        assert_eq!(close_quote_offset("\"\"", 0), Some(1));
    }

    #[test]
    fn close_quote_skips_escaped_quote() {
        // `"a\"b"` — the `\"` is content, not the closer.
        let src = "\"a\\\"b\"";
        assert_eq!(close_quote_offset(src, 0), Some(5));
        assert_eq!(src.as_bytes()[5], b'"');
    }

    #[test]
    fn close_quote_skips_multi_byte_escape() {
        // `\x41` is one escape unit; a naive "+2" would resume on `4`.
        let src = "\"\\x41\"";
        assert_eq!(close_quote_offset(src, 0), Some(5));
    }

    #[test]
    fn close_quote_skips_quote_inside_command_substitution() {
        // The `"b"` belongs to the substituted
        // command, so the word closes at the final `"`.
        let src = "\"a[foo \"b\"]c\"";
        let close = close_quote_offset(src, 0).unwrap();
        assert_eq!(close, src.len() - 1);
        assert_eq!(&src[..=close], src);
    }

    #[test]
    fn close_quote_skips_nested_command_substitutions() {
        // `[a [b "c"] d]` — brackets nest and the inner quote is inert.
        let src = "\"x[a [b \"c\"] d]y\"";
        let close = close_quote_offset(src, 0).unwrap();
        assert_eq!(close, src.len() - 1);
    }

    #[test]
    fn close_quote_ignores_escaped_open_bracket() {
        // `\[` is a literal `[`, so it opens no substitution and the
        // following `"` closes the word.
        let src = "\"a\\[b\" tail";
        assert_eq!(close_quote_offset(src, 0), Some(5));
    }

    #[test]
    fn close_quote_ignores_bracket_inside_braced_word_of_a_substitution() {
        // `[puts {]}]` — the `]` inside the braced word is inert, so the
        // substitution ends at the final `]`.
        let src = "\"a[puts {]}]b\"";
        let close = close_quote_offset(src, 0).unwrap();
        assert_eq!(close, src.len() - 1);
    }

    #[test]
    fn close_quote_spans_a_comment_hiding_the_substitution_closer() {
        // The reported shape.  C Tcl (verified against tclsh 8.6 and 9.0)
        // yields `abc` here, so the `]` inside `# ] comment` is inert and
        // the word runs to the final `"`.  Closing at the quote that opens
        // the inner `"b"` would make O129 and the minifier rewrite over the
        // middle of valid source.
        let src = "\"a[\n# ] comment\nset y \"b\"\n]c\"";
        let close = close_quote_offset(src, 0).unwrap();
        assert_eq!(close, src.len() - 1);
        assert_eq!(&src[..=close], src);
    }

    #[test]
    fn close_quote_comment_bracket_does_not_close_the_substitution() {
        // Minimal form of the same bug: the only `]` before `format` is
        // commented out.
        let src = "\"a[\n# ]\nformat b]c\"";
        assert_eq!(close_quote_offset(src, 0), Some(src.len() - 1));
    }

    #[test]
    fn close_quote_comment_may_open_the_substitution() {
        // `[` puts the scanner at command position, so a `#` immediately
        // after it comments.
        let src = "\"a[# ]\nformat b]c\"";
        assert_eq!(close_quote_offset(src, 0), Some(src.len() - 1));
    }

    #[test]
    fn close_quote_hash_mid_command_is_not_a_comment() {
        // `#` away from command position is an ordinary word character, so
        // the `]` after it closes normally and the word ends at offset 13 —
        // not at the quote opening `"tail"`.
        let src = "\"a[foo #bar]c\" \"tail\"";
        assert_eq!(close_quote_offset(src, 0), Some(13));
        assert_eq!(&src[..=13], "\"a[foo #bar]c\"");
    }

    #[test]
    fn close_quote_comment_continues_over_a_backslash_newline() {
        // A comment line ending in `\` swallows the next line too, so the
        // `]` opening that continuation line stays inert.
        let src = "\"a[\n# one \\\n] still comment\nformat b]c\"";
        assert_eq!(close_quote_offset(src, 0), Some(src.len() - 1));
    }

    #[test]
    fn close_quote_backslash_newline_keeps_command_position() {
        // The line between the `[` and
        // the `#` is a lone backslash. The continuation substitutes to a
        // space, so the `#` is still at command position and the `]` it
        // comments out is inert. Clearing command position there would close
        // the substitution on that `]`, so O129 would anchor on the `"`
        // opening the inner `"b"` and rewrite over valid source.
        let src = "\"x[string length abc]a[\n\\\n# ] comment\nset y \"b\"\n]c\"";
        assert_eq!(close_quote_offset(src, 0), Some(src.len() - 1));
    }

    #[test]
    fn close_quote_backslash_crlf_keeps_command_position() {
        // The same rule for the CRLF spelling of the continuation, whose
        // trailing spaces and tabs belong to the escape too. The later
        // `"b"` is what makes the assertion bite: closing on the commented
        // `]` would report the quote opening it as this word's closer.
        let src = "\"a[\\\r\n  # ]\nset y \"b\"\n]c\"";
        assert_eq!(close_quote_offset(src, 0), Some(src.len() - 1));
    }

    #[test]
    fn close_quote_ordinary_escape_ends_command_position() {
        // Only a continuation is whitespace. `\q` is content, so the `#`
        // after it is an ordinary word character and the `]` beside it closes
        // the substitution as usual — the word must not run on to the quote
        // opening `"tail"`.
        let src = "\"a[\\q#bar]c\" \"tail\"";
        assert_eq!(close_quote_offset(src, 0), Some(11));
        assert_eq!(&src[..=11], "\"a[\\q#bar]c\"");
    }

    #[test]
    fn close_quote_hash_inside_a_braced_word_is_not_a_comment() {
        // `{x\n# y}` is a braced word: treating the `#` as a comment would
        // swallow the `}` that closes it, leaving the substitution
        // unterminated.
        let src = "\"a[string length {x\n# y}]c\"";
        assert_eq!(close_quote_offset(src, 0), Some(src.len() - 1));
    }

    #[test]
    fn close_quote_hash_inside_a_quoted_word_is_not_a_comment() {
        // A newline inside a `"…"` word of the substituted command is not a
        // command boundary, so the following `#` is literal text and the
        // `]` beside it is inert.
        let src = "\"a[string cat \"x\n#]\" ]c\"";
        assert_eq!(close_quote_offset(src, 0), Some(src.len() - 1));
    }

    #[test]
    fn close_quote_semicolon_opens_command_position() {
        // `;` ends a command just as a newline does, so `# ]` after it is a
        // comment; the word must reach the final `"`, not the one opening
        // the inner `"x"`.
        let src = "\"a[foo; # ]\nbar \"x\"]c\"";
        assert_eq!(close_quote_offset(src, 0), Some(src.len() - 1));
    }

    #[test]
    fn close_quote_substitution_commented_to_end_of_input_is_none() {
        // The only `]` is commented out and none follows: unterminated, so
        // no offset can be trusted.
        assert_eq!(close_quote_offset("\"a[\n# ]\nfoo", 0), None);
    }

    #[test]
    fn close_quote_unterminated_word_is_none() {
        assert_eq!(close_quote_offset("\"abc", 0), None);
    }

    #[test]
    fn close_quote_unterminated_command_substitution_is_none() {
        // No trustworthy closer exists once the `[` never closes.
        assert_eq!(close_quote_offset("\"a[foo \"", 0), None);
    }

    #[test]
    fn command_substitution_end_requires_a_complete_open_bracket() {
        let src = "[set x 1; # ] comment\nHTTP::host]";
        assert_eq!(command_substitution_end(src, 0), Some(src.len()));
        assert_eq!(command_substitution_end(src, 1), None);
        assert_eq!(command_substitution_end("[unterminated", 0), None);
    }

    #[test]
    fn selected_command_substitution_boundary_keeps_literal_closers_and_name_grammar() {
        let tcl8 = crate::LexerConfig {
            braced_var: BracedVarStyle::FirstClose,
            ..crate::LexerConfig::default()
        };
        let tcl9 = crate::LexerConfig {
            braced_var: BracedVarStyle::Tcl9Nesting,
            ..tcl8
        };
        let literal = br#"[list {]} \] "]" [list inner]]"#;
        for config in [tcl8, tcl9] {
            assert_eq!(
                command_substitution_end_bytes_in(literal, 0, config),
                Some(literal.len())
            );
        }
        let name = b"[puts ${x{]}]";
        assert_eq!(
            command_substitution_end_bytes_in(name, 0, tcl8),
            Some(name.len())
        );
        assert_eq!(command_substitution_end_bytes_in(name, 0, tcl9), None);
    }

    #[test]
    fn close_quote_requires_an_opening_quote() {
        assert_eq!(close_quote_offset("plain", 0), None);
        assert_eq!(close_quote_offset("\"abc\"", 99), None);
    }

    #[test]
    fn close_quote_from_a_mid_source_offset() {
        // The optimiser/minifier call shape: an offset into a larger script.
        let src = "puts \"$a $b\" ; puts done";
        assert_eq!(close_quote_offset(src, 5), Some(11));
    }

    #[test]
    fn close_quote_agrees_with_the_token_accessor() {
        // Where a quoted word lexes as a single token, the token-bearing
        // sibling must land on the same byte — including the escaped-quote
        // shape that trips a naive "first `\"` wins" scan.
        for src in ["puts \"ab\"", "puts \"a\\\"b\"", "puts \"\""] {
            let sm = SourceMap::new(src);
            let tok = nth_word(src, 1);
            let by_offset = close_quote_offset(src, tok.span.start() as usize).unwrap();
            assert_eq!(
                word_closer_offset(&sm, tok),
                Some(u32::try_from(by_offset).unwrap()),
                "for {src:?}",
            );
        }
    }

    #[test]
    fn append_offset_of_an_unterminated_word_stays_in_bounds() {
        let src = "catch {abc";
        let sm = SourceMap::new(src);
        let body = nth_word(src, 1);
        let off = word_append_offset(&sm, body);
        assert!(
            off as usize <= src.len(),
            "append point must stay in bounds"
        );
    }
}

#[cfg(test)]
mod shared_boundary_tests {
    use super::*;

    #[test]
    fn array_index_nested_variables_use_the_shared_ascii_name_scanner() {
        // Implementation contract: naming.grammar.shared-written-name-boundaries
        // docs/design/analysis/name-resolution-proofs/shared-written-name-boundaries.md
        // Actual array-index scan; ASCII nested bare variables keep the old door.
        for (source, end) in [
            ("$a($n:::v(k))", 13),
            ("$a($foo:::(k))", 14),
            ("$a($:(k))", 8),
            ("$a($é(k))", 9),
        ] {
            let bytes = source.as_bytes();
            let scan =
                scan_array_index(bytes, 2, ArrayIndexSyntax::Tcl8, BracedVarStyle::FirstClose);
            assert_eq!(scan.end, ArrayIndexEnd::Closed(end));
            assert_eq!(scan.invalid, None);
        }
    }
}

#[cfg(test)]
mod retained_array_nested_configuration_tests {
    use super::*;

    #[test]
    fn nested_command_in_array_retains_actual_braced_variable_axis() {
        let source = b"$a([puts ${x{]}])";
        let tcl8 = crate::LexerConfig {
            braced_var: BracedVarStyle::FirstClose,
            array_index: ArrayIndexSyntax::Tcl8,
            ..crate::LexerConfig::default()
        };
        assert_eq!(
            scan_array_index_in(source, 2, tcl8).end,
            ArrayIndexEnd::Closed(source.len())
        );
        let tcl9 = crate::LexerConfig {
            braced_var: BracedVarStyle::Tcl9Nesting,
            ..tcl8
        };
        assert_eq!(
            scan_array_index_in(source, 2, tcl9).end,
            ArrayIndexEnd::Unterminated
        );
        let text = std::str::from_utf8(source).unwrap();
        let reference = crate::word_parts::scan_var_ref(source, 0, tcl8)
            .unwrap()
            .unwrap();
        assert_eq!(reference.next, source.len());
        let tokens = crate::Lexer::with_config(text, tcl8)
            .tokenise_all()
            .unwrap();
        assert_eq!(
            tokens.iter().map(|token| token.kind).collect::<Vec<_>>(),
            [crate::TokenType::Var, crate::TokenType::Eol]
        );
    }
}
