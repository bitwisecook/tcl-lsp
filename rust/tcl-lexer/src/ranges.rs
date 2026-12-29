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

use tcl_dialect::{ArrayIndexSyntax, BracedVarStyle, VarSyntax};

use crate::source_map::{SourceMap, token_text_in};
use crate::substitution::backslash_escape_end;
use crate::tokens::{ByteCol, SourcePosition, Token};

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

/// Result of [`scan_array_index_observed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrayIndexScan {
    /// Where the structural scan ended.
    pub end: ArrayIndexEnd,
    /// The first raw source byte rejected by the release grammar, if any.
    pub invalid: Option<usize>,
    /// Where a lenient tokeniser resumes: one past the `)` when closed;
    /// otherwise the end of the source, or under `JimTcl` one past the last
    /// `)` seen, which is `JimParseVar`'s own recovery.
    pub resume: usize,
    /// Offset of the outermost `[` still open where the input ran out.
    pub open_command: Option<usize>,
}

/// Scan the `$name(index)` whose `(` is at `open_parenthesis`, reporting each
/// complete command substitution written at index level to `observe`.
///
/// This is the single owner of where an array index ends, for the main lexer,
/// the expression lexer, the word decomposer both runtimes share, and the
/// analyser. Under C Tcl the index ends at the first token-level `)`: escapes,
/// complete `[…]` command substitutions, `${…}` references and nested
/// `$name(…)` references, the empty name's included, are stepped over as
/// units. The scan runs on the explicit stack [`command_substitution_end`]
/// uses, so no depth of nesting can exhaust the native one. Only raw bytes at
/// index level, outside every command substitution, are passed to
/// [`ArrayIndexSyntax::rejects_literal`]. Under `JimTcl`
/// ([`VarSyntax::index_parens_nest`]) parens nest and only a backslash hides a
/// byte.
///
/// `observe` receives half-open source byte offsets including both brackets.
/// Observations are provisional: callers must discard them if the final scan
/// reports an invalid source byte, or is unterminated and they need an index
/// that evaluates; [`ArrayIndexScan::open_command`] then names the
/// substitution still being written. Substitutions nested in
/// an observed command belong to that command's own script walk.
#[must_use]
pub fn scan_array_index_observed(
    source: &[u8],
    open_parenthesis: usize,
    syntax: ArrayIndexSyntax,
    braced_var: BracedVarStyle,
    var_syntax: VarSyntax,
    mut observe: impl FnMut(usize, usize),
) -> ArrayIndexScan {
    scan_array_index_substitutions(
        source,
        open_parenthesis,
        syntax,
        braced_var,
        var_syntax,
        |substitution| {
            if let ArrayIndexSubstitution::Command { start, end } = substitution {
                observe(start, end);
            }
        },
    )
}

/// A substitution evaluated while computing an array index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrayIndexSubstitution {
    /// A complete command substitution, with half-open byte offsets including both brackets.
    Command {
        /// Offset of the opening bracket.
        start: usize,
        /// Offset just after the closing bracket.
        end: usize,
    },
    /// A nested variable read, after any substitutions in its own index.
    VariableRead,
}

/// Scan an array index like [`scan_array_index_observed`], also reporting
/// nested variable reads. The outer array read follows every reported event.
#[must_use]
pub fn scan_array_index_substitutions(
    source: &[u8],
    open_parenthesis: usize,
    syntax: ArrayIndexSyntax,
    braced_var: BracedVarStyle,
    var_syntax: VarSyntax,
    mut observe: impl FnMut(ArrayIndexSubstitution),
) -> ArrayIndexScan {
    if source.get(open_parenthesis) != Some(&b'(') {
        return ArrayIndexScan {
            end: ArrayIndexEnd::Unterminated,
            invalid: None,
            open_command: None,
            resume: source.len(),
        };
    }
    if var_syntax.index_parens_nest() {
        return jim_paren_scan(source, open_parenthesis);
    }
    let grammar = VarGrammar {
        array_index: Some(syntax),
        braced_var,
        var_syntax,
    };
    let mut scan = NestedScan::new(
        source,
        open_parenthesis + 1,
        Nesting::Index,
        grammar,
        Continuation::Script,
    );
    let (end, resume) = match scan.run(&mut |_| false, &mut observe) {
        SubstitutionEnd::Closed(end) => (ArrayIndexEnd::Closed(end), end),
        SubstitutionEnd::Ghost(_) | SubstitutionEnd::Unterminated => {
            (ArrayIndexEnd::Unterminated, source.len())
        }
    };
    ArrayIndexScan {
        end,
        invalid: scan.invalid,
        open_command: scan.outer_script,
        resume,
    }
}

/// `JimParseVar`'s paren scan (`jim.c:1698-1727`), shared by `$name(index)`
/// and `$(expr)` sugar, from the `(` at `open_parenthesis`.
///
/// Parens nest and a backslash hides the next byte; `[…]`, `{…}` and quotes
/// are not recognised, so a `)` inside a nested command substitution still
/// closes the body. When the input runs out while nested, Jim takes the body
/// to end just past the last `)` seen, so `$a((b)` is the index `(b`.
pub(crate) fn jim_paren_scan(source: &[u8], open_parenthesis: usize) -> ArrayIndexScan {
    let mut depth: u32 = 0;
    let mut last_close = None;
    let mut pos = open_parenthesis;
    while let Some(&byte) = source.get(pos) {
        match byte {
            b'\\' if pos + 1 < source.len() => {
                pos += 2;
                continue;
            }
            b'(' => depth += 1,
            b')' => {
                last_close = Some(pos);
                depth -= 1;
                if depth == 0 {
                    return ArrayIndexScan {
                        end: ArrayIndexEnd::Closed(pos + 1),
                        invalid: None,
                        open_command: None,
                        resume: pos + 1,
                    };
                }
            }
            _ => {}
        }
        pos += 1;
    }
    ArrayIndexScan {
        end: ArrayIndexEnd::Unterminated,
        invalid: None,
        open_command: None,
        resume: last_close.map_or(source.len(), |close| close + 1),
    }
}

/// Where a `$` reference lies in its source, from [`var_ref_extent`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarRefExtent {
    /// The name's bytes: inside the braces of `${…}`, else the bare run.
    pub name: std::ops::Range<usize>,
    /// The raw text inside `(…)` of `$name(index)`.
    pub index: Option<std::ops::Range<usize>>,
    /// One past the reference, or where a lenient tokeniser resumes when it
    /// is incomplete.
    pub end: usize,
    /// Whether the name is written `${…}`.
    pub braced: bool,
    /// The parse error C raises for the reference, if any.
    pub fault: Option<VarRefFault>,
}

/// Why a `$` reference cannot be read, as C's `Tcl_ParseVarName` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarRefFault {
    /// `${` with no closing `}`: [`MISSING_CLOSE_BRACE_FOR_VAR`].
    UnclosedName,
    /// The index holds a raw byte the release rejects, at this offset:
    /// [`INVALID_CHARACTER_IN_ARRAY_INDEX`]. C reports it before a missing `)`.
    InvalidIndexByte(usize),
    /// The index never closes: `missing )`, or an error inside it.
    UnclosedIndex,
}

impl VarRefExtent {
    /// Whether the reference parses: it closes and holds no rejected byte.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.fault.is_none()
    }

    /// The name, sliced from the `source` the extent was scanned in.
    #[must_use]
    pub fn name_in<'s>(&self, source: &'s str) -> &'s str {
        &source[self.name.clone()]
    }

    /// The raw index, sliced from the `source` the extent was scanned in.
    #[must_use]
    pub fn index_in<'s>(&self, source: &'s str) -> Option<&'s str> {
        self.index.clone().map(|index| &source[index])
    }

    /// The variable as it is named: the name with its `(index)` for a bare
    /// element read (`a(b)` from `$a(b)`), the braced name as written
    /// (`a(b)` from `${a(b)}`).
    #[must_use]
    pub fn variable_in<'s>(&self, source: &'s str) -> &'s str {
        match &self.index {
            Some(_) if !self.braced => &source[self.name.start..self.end],
            _ => self.name_in(source),
        }
    }
}

/// The `$` reference whose `$` is at `dollar`, under `config`'s grammar, or
/// `None` when that `$` starts no reference and is literal text (`$ `, `$é`
/// from 8.5, and `JimTcl`'s `$(…)` expression sugar).
///
/// The name ends by [`bare_var_name_end`] or [`braced_var_name_end`], and the
/// index by [`scan_array_index_observed`]; an empty name before `(` is the
/// array with the empty name. This is the extent every surface that reads a
/// reference out of source text uses, so none of them re-derives an end.
#[must_use]
pub fn var_ref_extent(
    source: &[u8],
    dollar: usize,
    config: crate::LexerConfig,
) -> Option<VarRefExtent> {
    if source.get(dollar) != Some(&b'$') {
        return None;
    }
    let start = dollar + 1;
    if source.get(start) == Some(&b'{') {
        return Some(
            match braced_var_name_end(source, start + 1, config.braced_var) {
                BracedVarEnd::Closed(close) => VarRefExtent {
                    name: start + 1..close,
                    index: None,
                    end: close + 1,
                    braced: true,
                    fault: None,
                },
                BracedVarEnd::Unterminated => VarRefExtent {
                    name: start + 1..source.len(),
                    index: None,
                    end: source.len(),
                    braced: true,
                    fault: Some(VarRefFault::UnclosedName),
                },
            },
        );
    }
    let name_end = bare_var_name_end(source, start, config.var_syntax);
    if source.get(name_end) != Some(&b'(') {
        return (name_end > start).then_some(VarRefExtent {
            name: start..name_end,
            index: None,
            end: name_end,
            braced: false,
            fault: None,
        });
    }
    if name_end == start && config.var_syntax.has_expr_sugar() {
        return None;
    }
    let scan = scan_array_index_observed(
        source,
        name_end,
        config.array_index,
        config.braced_var,
        config.var_syntax,
        |_, _| {},
    );
    let (index_end, unclosed) = match scan.end {
        ArrayIndexEnd::Closed(end) => (end - 1, None),
        ArrayIndexEnd::Unterminated => (scan.resume, Some(VarRefFault::UnclosedIndex)),
    };
    Some(VarRefExtent {
        name: start..name_end,
        index: Some(name_end + 1..index_end.max(name_end + 1)),
        end: scan.resume,
        braced: false,
        fault: scan.invalid.map(VarRefFault::InvalidIndexByte).or(unclosed),
    })
}

/// The reference `word` is, when the whole word is exactly one complete `$`
/// reference: `$name`, `${name}` or `$name(index)`, and nothing after it.
#[must_use]
pub fn whole_var_ref(word: &str, config: crate::LexerConfig) -> Option<VarRefExtent> {
    var_ref_extent(word.as_bytes(), 0, config)
        .filter(|extent| extent.is_complete() && extent.end == word.len())
}

/// One past the bare variable name at `start` under `syntax`: the single owner
/// of where a `$name` ends.
///
/// A name is a run of name characters and namespace separators. The name
/// characters are ASCII alphanumerics and `_` (`TclIsBareword`); under `JimTcl`
/// also every byte >= 0x80 (`JimParseVar`, `jim.c:1691`), which consumes a
/// whole UTF-8 sequence without decoding it; under Tcl 8.4 any character
/// whose decoded low byte is one of them. Two or more colons are one
/// separator and the whole run is consumed (`$a:::b` names `a:::b`, `$a::`
/// names `a::`); a lone colon ends the name (`$host:$port`). Tcl 8.4.20
/// through 9.1.0 agree on the separator rule.
#[must_use]
pub fn bare_var_name_end(source: &[u8], start: usize, syntax: VarSyntax) -> usize {
    let mut pos = start;
    while let Some(&byte) = source.get(pos) {
        let width = name_char_width(&source[pos..], syntax);
        if width != 0 {
            pos += width;
        } else if byte == b':' && source.get(pos + 1) == Some(&b':') {
            pos += 2;
            while source.get(pos) == Some(&b':') {
                pos += 1;
            }
        } else {
            break;
        }
    }
    pos
}

/// The width of the name character starting `source`, or 0 when none does.
fn name_char_width(source: &[u8], syntax: VarSyntax) -> usize {
    if syntax.name_tests_low_byte() {
        return tcl84_name_char_width(source);
    }
    let byte = source[0];
    usize::from(
        byte.is_ascii_alphanumeric()
            || byte == b'_'
            || (syntax.name_allows_high_bytes() && byte >= 0x80),
    )
}

/// The width of one Tcl 8.4 name character under the C locale. Tcl decodes up
/// to three bytes and tests the low byte of the resulting code unit, so `Ł`
/// (U+0141) continues a name and `é` (U+00E9) does not.
fn tcl84_name_char_width(source: &[u8]) -> usize {
    let (low, width) = match (source[0], source.get(1), source.get(2)) {
        (lead @ 0xc0..=0xdf, Some(&second), _) if second & 0xc0 == 0x80 => {
            (((lead & 0x03) << 6) | (second & 0x3f), 2)
        }
        (0xe0..=0xef, Some(&second), Some(&third))
            if second & 0xc0 == 0x80 && third & 0xc0 == 0x80 =>
        {
            (((second & 0x03) << 6) | (third & 0x3f), 3)
        }
        (lead, _, _) => (lead, 1),
    };
    if low.is_ascii_alphanumeric() || low == b'_' {
        width
    } else {
        0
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
    closer_offset_from(sm.source(), tok, || sm.range_positions(tok.span).1.offset)
}

/// [`word_closer_offset`] for a token whose frame starts at `source`'s first
/// byte, read without a [`SourceMap`]. A map's line index costs a scan of the
/// whole source, so a caller resolving many words must not build one per word.
#[must_use]
pub fn word_closer_offset_in(source: &str, tok: Token) -> Option<u32> {
    closer_offset_from(source, tok, || {
        if tok.span.is_empty() {
            tok.span.start()
        } else {
            tok.span.end() - 1
        }
    })
}

/// `inclusive_end` is the token's inclusive end offset: the last inner byte
/// of a non-empty word, or the closer itself of an empty `{}` / `[]` / `""`.
fn closer_offset_from(
    source: &str,
    tok: Token,
    inclusive_end: impl FnOnce() -> u32,
) -> Option<u32> {
    let bytes = source.as_bytes();
    let opener = *bytes.get(tok.span.start() as usize)?;
    let closer = closer_for(opener)?;
    let end = inclusive_end();
    let closer_off = if token_text_in(source, tok).is_empty() {
        end
    } else {
        end + 1
    };
    (bytes.get(closer_off as usize) == Some(&closer)).then_some(closer_off)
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

/// [`word_span`] for a token whose frame starts at `source`'s first byte,
/// without the [`SourceMap`] line index that [`word_span`]'s map carries.
#[must_use]
pub fn word_span_in(source: &str, tok: Token) -> crate::Span {
    let end = word_closer_offset_in(source, tok).map_or(tok.span.end(), |c| c.saturating_add(1));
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
pub fn word_closer_offset_at(source: &str, span: crate::Span) -> Option<u32> {
    let bytes = source.as_bytes();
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
pub fn word_span_at(source: &str, span: crate::Span) -> crate::Span {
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
    let last_inner = sm.source().as_bytes().get(end.offset as usize).copied();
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
/// * a `\`-escape is skipped as one unit via [`backslash_escape_end`], so
///   `\"` is content and `\[` opens nothing.  The release-blind (Tcl 9.0) form
///   is deliberate: the escape grammar is release-variant in *width*, but every
///   form's payload is hex or octal digits, none of which is a delimiter, so no
///   release's widths move a closing `"` or `]`;
/// * a `[…]` command substitution is skipped whole — quotes inside it
///   belong to the substituted command, not to this word — with brackets
///   nesting and a `]` inside a braced or quoted word of the inner
///   command left inert;
/// * a `$` reference is skipped whole under `config`'s grammar, so a `"` in
///   `${a "b}` or `$a(x"y)` is part of the name (#3359);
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
/// use tcl_lexer::{LexerConfig, close_quote_offset};
/// let config = LexerConfig::default();
/// let src = r#"set x "a[foo "b"]c""#;
/// assert_eq!(close_quote_offset(src, 6, config), Some(src.len() - 1));
/// assert_eq!(close_quote_offset(r#""""#, 0, config), Some(1));
/// assert_eq!(close_quote_offset(r#""abc"#, 0, config), None);
/// ```
#[must_use]
pub fn close_quote_offset(
    source: &str,
    open_quote: usize,
    config: crate::LexerConfig,
) -> Option<usize> {
    let bytes = source.as_bytes();
    if bytes.get(open_quote) != Some(&b'"') {
        return None;
    }
    let mut pos = open_quote + 1;
    while pos < bytes.len() {
        match bytes[pos] {
            b'"' => return Some(pos),
            b'\\' => pos = backslash_escape_end(source, pos),
            b'[' => pos = command_substitution_end(source, pos)?,
            // A `"` in a name or an index is part of it. One that never ends
            // is still being typed, and the quote after it closes the word.
            b'$' => {
                pos = var_ref_extent(bytes, pos, config)
                    .filter(|reference| reference.fault.is_none())
                    .map_or(pos + 1, |reference| reference.end);
            }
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
    match scan_command_substitution(bytes, open_bracket, Continuation::Script, &mut |_| false) {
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
/// per offset the scan stops at.
///
/// The nesting lives on an explicit stack, so no depth of brackets can
/// exhaust the native one.
pub(crate) fn scan_command_substitution(
    bytes: &[u8],
    open_bracket: usize,
    continuation: Continuation,
    ghost: &mut dyn FnMut(usize) -> bool,
) -> SubstitutionEnd {
    if bytes.get(open_bracket) != Some(&b'[') {
        return SubstitutionEnd::Unterminated;
    }
    NestedScan::new(
        bytes,
        open_bracket + 1,
        Nesting::Script {
            command_start: true,
        },
        VarGrammar::SCRIPT,
        continuation,
    )
    .run(ghost, &mut |_| {})
}

/// What the scan of a command substitution is inside.
#[derive(Clone, Copy)]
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

/// The `$` grammar a nested scan reads references with.
#[derive(Clone, Copy)]
struct VarGrammar {
    /// The raw-byte mask of an array index, checked only when the scan's root
    /// is one.
    array_index: Option<ArrayIndexSyntax>,
    braced_var: BracedVarStyle,
    var_syntax: VarSyntax,
}

impl VarGrammar {
    /// [`command_substitution_end`] is release-blind: it reads `${…}` by the
    /// 9.x rule and bare names by the modern one.
    const SCRIPT: Self = Self {
        array_index: None,
        braced_var: BracedVarStyle::Tcl9Nesting,
        var_syntax: VarSyntax::Tcl,
    };
}

/// The stack machine behind [`command_substitution_end`] and
/// [`scan_array_index_observed`]: one walk over scripts, words and indices.
struct NestedScan<'a> {
    bytes: &'a [u8],
    pos: usize,
    stack: Vec<Nesting>,
    grammar: VarGrammar,
    continuation: Continuation,
    /// The `Script` frames on the stack. An index byte is checked against the
    /// release mask only when none is.
    scripts: usize,
    /// The `[` of the outermost open command substitution inside an index.
    outer_script: Option<usize>,
    /// The first index byte the release mask rejects.
    invalid: Option<usize>,
}

impl<'a> NestedScan<'a> {
    fn new(
        bytes: &'a [u8],
        pos: usize,
        root: Nesting,
        grammar: VarGrammar,
        continuation: Continuation,
    ) -> Self {
        Self {
            bytes,
            pos,
            stack: vec![root],
            grammar,
            continuation,
            scripts: usize::from(matches!(root, Nesting::Script { .. })),
            outer_script: None,
            invalid: None,
        }
    }

    /// Walk until the root frame closes, observing substitutions outside
    /// nested scripts.
    fn run(
        &mut self,
        ghost: &mut dyn FnMut(usize) -> bool,
        observe: &mut dyn FnMut(ArrayIndexSubstitution),
    ) -> SubstitutionEnd {
        let mut asked = None;
        while let Some(&top) = self.stack.last() {
            if asked != Some(self.pos) {
                asked = Some(self.pos);
                if ghost(self.pos) {
                    while let Some(frame) = self.pop() {
                        if matches!(frame, Nesting::Script { .. }) {
                            break;
                        }
                    }
                    if self.stack.is_empty() {
                        return SubstitutionEnd::Ghost(self.pos);
                    }
                    continue;
                }
            }
            let Some(&byte) = self.bytes.get(self.pos) else {
                return SubstitutionEnd::Unterminated;
            };
            let stepped = match top {
                Nesting::Script { command_start } => self.script_step(byte, command_start, observe),
                Nesting::Bare => self.bare_step(byte, observe),
                Nesting::Quoted => self.delimited_step(byte, b'"', observe),
                Nesting::Index => self.delimited_step(byte, b')', observe),
            };
            if stepped.is_none() {
                return SubstitutionEnd::Unterminated;
            }
        }
        SubstitutionEnd::Closed(self.pos)
    }

    fn pop(&mut self) -> Option<Nesting> {
        let frame = self.stack.pop()?;
        if matches!(frame, Nesting::Script { .. }) {
            self.scripts -= 1;
        }
        Some(frame)
    }

    fn set_command_start(&mut self, value: bool) {
        if let Some(Nesting::Script { command_start }) = self.stack.last_mut() {
            *command_start = value;
        }
    }

    fn script_step(
        &mut self,
        byte: u8,
        command_start: bool,
        observe: &mut dyn FnMut(ArrayIndexSubstitution),
    ) -> Option<()> {
        if is_word_space(byte) || (command_start && matches!(byte, b'\n' | b';')) {
            self.pos += 1;
            return Some(());
        }
        if let Some(width) = continuation_width(self.bytes, self.pos, self.continuation) {
            self.pos += width;
            return Some(());
        }
        match byte {
            b'#' if command_start => {
                self.pos = comment_end(self.bytes, self.pos, self.continuation);
            }
            b']' => {
                self.pop();
                self.pos += 1;
                if self.scripts == 0
                    && let Some(open) = self.outer_script.take()
                {
                    observe(ArrayIndexSubstitution::Command {
                        start: open,
                        end: self.pos,
                    });
                }
            }
            b'\n' | b';' => {
                self.set_command_start(true);
                self.pos += 1;
            }
            b'{' => {
                self.set_command_start(false);
                self.pos = braced_word_end(self.bytes, self.pos)?;
            }
            b'"' => {
                self.set_command_start(false);
                self.pos += 1;
                self.stack.push(Nesting::Quoted);
            }
            _ => {
                self.set_command_start(false);
                self.stack.push(Nesting::Bare);
            }
        }
        Some(())
    }

    fn bare_step(
        &mut self,
        byte: u8,
        observe: &mut dyn FnMut(ArrayIndexSubstitution),
    ) -> Option<()> {
        if is_word_space(byte)
            || matches!(byte, b'\n' | b';' | b']')
            || continuation_width(self.bytes, self.pos, self.continuation).is_some()
        {
            self.stack.pop();
            return Some(());
        }
        self.word_char(byte, observe)
    }

    fn delimited_step(
        &mut self,
        byte: u8,
        closer: u8,
        observe: &mut dyn FnMut(ArrayIndexSubstitution),
    ) -> Option<()> {
        if byte == closer {
            self.stack.pop();
            self.pos += 1;
            if closer == b')' && self.scripts == 0 && !self.stack.is_empty() {
                observe(ArrayIndexSubstitution::VariableRead);
            }
            return Some(());
        }
        self.word_char(byte, observe)
    }

    /// Step over the unit of a bare or quoted word, or of an array index,
    /// that starts at `self.pos`: an escape, a character, or a substitution,
    /// whose nesting it pushes.
    fn word_char(
        &mut self,
        byte: u8,
        observe: &mut dyn FnMut(ArrayIndexSubstitution),
    ) -> Option<()> {
        match byte {
            b'\\' => self.pos = (self.pos + 2).min(self.bytes.len()),
            b'[' => {
                if self.scripts == 0 {
                    self.outer_script = Some(self.pos);
                }
                self.scripts += 1;
                self.stack.push(Nesting::Script {
                    command_start: true,
                });
                self.pos += 1;
            }
            b'$' => self.variable(observe)?,
            _ => {
                if self.scripts == 0
                    && self.invalid.is_none()
                    && self
                        .grammar
                        .array_index
                        .is_some_and(|syntax| syntax.rejects_literal(byte))
                {
                    self.invalid = Some(self.pos);
                }
                self.pos += 1;
            }
        }
        Some(())
    }

    /// Step over the name of the variable whose `$` is at `self.pos`, as
    /// `Tcl_ParseVarName` reads it: a `${…}` name runs to its `}`
    /// ([`braced_var_name_end`]), and a name followed by `(` opens an index,
    /// the empty name included. A `$` that opens no name is itself text.
    fn variable(&mut self, observe: &mut dyn FnMut(ArrayIndexSubstitution)) -> Option<()> {
        let start = self.pos + 1;
        if self.bytes.get(start) == Some(&b'{') {
            let BracedVarEnd::Closed(close) =
                braced_var_name_end(self.bytes, start + 1, self.grammar.braced_var)
            else {
                return None;
            };
            self.pos = close + 1;
            if self.scripts == 0 {
                observe(ArrayIndexSubstitution::VariableRead);
            }
            return Some(());
        }
        self.pos = bare_var_name_end(self.bytes, start, self.grammar.var_syntax);
        if self.bytes.get(self.pos) == Some(&b'(') {
            self.stack.push(Nesting::Index);
            self.pos += 1;
        } else if self.scripts == 0 && self.pos > start {
            observe(ArrayIndexSubstitution::VariableRead);
        }
        Some(())
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Lexer, SourceMap, Span, TokenType};

    /// The bare-name rule per `VarSyntax`. Colon runs: tclsh 8.4.20 through
    /// 9.1.0 read `$a:::b` as `a:::b` and `$foo:::` through the run. High
    /// bytes: `JimParseVar` (`jim.c:1691`) continues a name on any byte from
    /// 0x80, 8.5.19 onwards on none, and 8.4.20 on a character whose low byte
    /// is a name byte (`Ł`, U+0141, but not `é`, U+00E9).
    #[test]
    fn variable_in_names_the_element() {
        let config = crate::LexerConfig::default();
        for (text, variable) in [
            ("$a(b)", "a(b)"),
            ("${a(b)}", "a(b)"),
            ("${a}(b)", "a"),
            ("$ns::a($k)", "ns::a($k)"),
            ("$a", "a"),
        ] {
            let extent = var_ref_extent(text.as_bytes(), 0, config).expect(text);
            assert_eq!(extent.variable_in(text), variable, "{text}");
        }
    }

    #[test]
    fn bare_var_name_end_by_syntax() {
        use VarSyntax::{Jim, Tcl, Tcl84};
        for syntax in [Tcl, Tcl84, Jim] {
            for (src, end) in [
                ("a:::b".as_bytes(), 5),
                (b"::a:::b", 7),
                (b"foo:::", 6),
                (b"a:::b(x)", 5),
                (b"a:b", 1),
                ("a::é".as_bytes(), if syntax == Jim { 5 } else { 3 }),
            ] {
                assert_eq!(bare_var_name_end(src, 0, syntax), end, "{syntax:?} {src:?}");
            }
        }
        for (src, tcl, tcl84, jim) in [("Łb", 0, 3, 3), ("éb", 0, 0, 3), ("aŁ", 1, 3, 3)] {
            let end = |syntax| bare_var_name_end(src.as_bytes(), 0, syntax);
            assert_eq!((end(Tcl), end(Tcl84), end(Jim)), (tcl, tcl84, jim), "{src}");
        }
    }

    /// `JimTcl` index parens nest, and out of input it ends the index just
    /// past the last `)` seen (`JimParseVar`, `jim.c:1698-1727`).
    #[test]
    fn jim_index_parens_nest() {
        let scan = |source: &str| {
            scan_array_index_observed(
                source.as_bytes(),
                2,
                ArrayIndexSyntax::Tcl8,
                BracedVarStyle::FirstClose,
                VarSyntax::Jim,
                |_, _| unreachable!("Jim does not substitute in the scan"),
            )
        };
        assert_eq!(scan("$d(a(b))").end, ArrayIndexEnd::Closed(8));
        let recovered = scan("$a((b)");
        assert_eq!(recovered.end, ArrayIndexEnd::Unterminated);
        assert_eq!(recovered.resume, 6);
        assert_eq!(scan("$a(b").resume, 4);
    }

    #[test]
    fn array_index_observes_complete_command_spans() {
        for (source, expected) in [
            ("$a([string le])", vec!["[string le]"]),
            ("$a($b([clock s]))", vec!["[clock s]"]),
            ("$a([list {]}]x[set k])", vec!["[list {]}]", "[set k]"]),
            (r"$a(\[clock s])", vec![]),
        ] {
            let mut spans = Vec::new();
            let result = scan_array_index_observed(
                source.as_bytes(),
                2,
                ArrayIndexSyntax::Tcl9,
                BracedVarStyle::Tcl9Nesting,
                VarSyntax::Tcl,
                |start, end| spans.push(&source[start..end]),
            );
            assert_eq!(result.end, ArrayIndexEnd::Closed(source.len()));
            assert_eq!(result.invalid, None);
            assert_eq!(spans, expected, "{source}");
        }
    }

    #[test]
    fn array_index_observations_require_successful_outer_scan() {
        for (source, expected) in [
            ("$a([set k]", vec![(3, 10)]),
            ("$a([set k]{)", vec![(3, 10)]),
            ("$a([set k", vec![]),
        ] {
            let mut spans = Vec::new();
            let result = scan_array_index_observed(
                source.as_bytes(),
                2,
                ArrayIndexSyntax::Tcl9,
                BracedVarStyle::Tcl9Nesting,
                VarSyntax::Tcl,
                |start, end| spans.push((start, end)),
            );
            assert!(
                result.invalid.is_some() || result.end == ArrayIndexEnd::Unterminated,
                "{source}"
            );
            // Even earlier complete observations are provisional on failure.
            assert_eq!(spans, expected, "{source}");
        }
    }

    #[test]
    fn an_open_array_index_reports_its_outermost_open_substitution() {
        for (source, expected) in [
            ("$a([set k", Some(3)),
            ("$a([set k]x[lindex [list 1", Some(11)),
            ("$a($b([set k", Some(6)),
            ("$a([set k]", None),
            ("$a([set k])", None),
            (r"$a(\[set k", None),
        ] {
            let scan = scan_array_index_observed(
                source.as_bytes(),
                2,
                ArrayIndexSyntax::Tcl9,
                BracedVarStyle::Tcl9Nesting,
                VarSyntax::Tcl,
                |_, _| {},
            );
            assert_eq!(scan.open_command, expected, "{source}");
        }
    }

    #[test]
    fn array_index_source_mask_follows_the_release() {
        let scan = |source: &str, syntax| {
            scan_array_index_observed(
                source.as_bytes(),
                2,
                syntax,
                BracedVarStyle::Tcl9Nesting,
                VarSyntax::Tcl,
                |_, _| {},
            )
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
    fn map_free_word_span_agrees_with_word_span_on_every_token() {
        for src in [
            "puts {} [] \"\" {a\\}} {$x eq {}} [x [y]] \"a\\\"b\" plain\n",
            "set ${x} ${a{b}} ${} $y(k) \"pre$z[q]post\" \\\n  {multi\nline}\n",
            "if {$x} {\n  set y [list a {b c} \"d\"]\n} else {}\n",
            "{*}$args {*}[cmd] {*}{a b}\n",
            "puts \"unterminated $v\n",
            "puts {abc",
            "puts [abc",
        ] {
            let sm = SourceMap::new(src);
            let tokens = Lexer::new(src).tokenise_all().unwrap_or_default();
            assert!(!tokens.is_empty(), "{src:?}");
            for tok in tokens {
                assert_eq!(
                    word_closer_offset_in(src, tok),
                    word_closer_offset(&sm, tok),
                    "closer offset of {tok:?} in {src:?}",
                );
                assert_eq!(
                    word_span_in(src, tok),
                    word_span(&sm, tok),
                    "word span of {tok:?} in {src:?}",
                );
            }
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
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(4)
        );
    }

    #[test]
    fn close_quote_empty_word() {
        // `""` — the closer is the very next byte.
        assert_eq!(
            close_quote_offset("\"\"", 0, crate::LexerConfig::default()),
            Some(1)
        );
    }

    #[test]
    fn close_quote_skips_escaped_quote() {
        // `"a\"b"` — the `\"` is content, not the closer.
        let src = "\"a\\\"b\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(5)
        );
        assert_eq!(src.as_bytes()[5], b'"');
    }

    #[test]
    fn close_quote_skips_multi_byte_escape() {
        // `\x41` is one escape unit; a naive "+2" would resume on `4`.
        let src = "\"\\x41\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(5)
        );
    }

    #[test]
    fn close_quote_skips_quote_inside_command_substitution() {
        // The `"b"` belongs to the substituted
        // command, so the word closes at the final `"`.
        let src = "\"a[foo \"b\"]c\"";
        let close = close_quote_offset(src, 0, crate::LexerConfig::default()).unwrap();
        assert_eq!(close, src.len() - 1);
        assert_eq!(&src[..=close], src);
    }

    #[test]
    fn close_quote_skips_nested_command_substitutions() {
        // `[a [b "c"] d]` — brackets nest and the inner quote is inert.
        let src = "\"x[a [b \"c\"] d]y\"";
        let close = close_quote_offset(src, 0, crate::LexerConfig::default()).unwrap();
        assert_eq!(close, src.len() - 1);
    }

    #[test]
    fn close_quote_ignores_escaped_open_bracket() {
        // `\[` is a literal `[`, so it opens no substitution and the
        // following `"` closes the word.
        let src = "\"a\\[b\" tail";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(5)
        );
    }

    #[test]
    fn close_quote_ignores_bracket_inside_braced_word_of_a_substitution() {
        // `[puts {]}]` — the `]` inside the braced word is inert, so the
        // substitution ends at the final `]`.
        let src = "\"a[puts {]}]b\"";
        let close = close_quote_offset(src, 0, crate::LexerConfig::default()).unwrap();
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
        let close = close_quote_offset(src, 0, crate::LexerConfig::default()).unwrap();
        assert_eq!(close, src.len() - 1);
        assert_eq!(&src[..=close], src);
    }

    #[test]
    fn close_quote_comment_bracket_does_not_close_the_substitution() {
        // Minimal form of the same bug: the only `]` before `format` is
        // commented out.
        let src = "\"a[\n# ]\nformat b]c\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(src.len() - 1)
        );
    }

    #[test]
    fn close_quote_comment_may_open_the_substitution() {
        // `[` puts the scanner at command position, so a `#` immediately
        // after it comments.
        let src = "\"a[# ]\nformat b]c\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(src.len() - 1)
        );
    }

    #[test]
    fn close_quote_hash_mid_command_is_not_a_comment() {
        // `#` away from command position is an ordinary word character, so
        // the `]` after it closes normally and the word ends at offset 13 —
        // not at the quote opening `"tail"`.
        let src = "\"a[foo #bar]c\" \"tail\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(13)
        );
        assert_eq!(&src[..=13], "\"a[foo #bar]c\"");
    }

    #[test]
    fn close_quote_comment_continues_over_a_backslash_newline() {
        // A comment line ending in `\` swallows the next line too, so the
        // `]` opening that continuation line stays inert.
        let src = "\"a[\n# one \\\n] still comment\nformat b]c\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(src.len() - 1)
        );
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
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(src.len() - 1)
        );
    }

    #[test]
    fn close_quote_backslash_crlf_keeps_command_position() {
        // The same rule for the CRLF spelling of the continuation, whose
        // trailing spaces and tabs belong to the escape too. The later
        // `"b"` is what makes the assertion bite: closing on the commented
        // `]` would report the quote opening it as this word's closer.
        let src = "\"a[\\\r\n  # ]\nset y \"b\"\n]c\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(src.len() - 1)
        );
    }

    #[test]
    fn close_quote_ordinary_escape_ends_command_position() {
        // Only a continuation is whitespace. `\q` is content, so the `#`
        // after it is an ordinary word character and the `]` beside it closes
        // the substitution as usual — the word must not run on to the quote
        // opening `"tail"`.
        let src = "\"a[\\q#bar]c\" \"tail\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(11)
        );
        assert_eq!(&src[..=11], "\"a[\\q#bar]c\"");
    }

    #[test]
    fn close_quote_hash_inside_a_braced_word_is_not_a_comment() {
        // `{x\n# y}` is a braced word: treating the `#` as a comment would
        // swallow the `}` that closes it, leaving the substitution
        // unterminated.
        let src = "\"a[string length {x\n# y}]c\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(src.len() - 1)
        );
    }

    #[test]
    fn close_quote_hash_inside_a_quoted_word_is_not_a_comment() {
        // A newline inside a `"…"` word of the substituted command is not a
        // command boundary, so the following `#` is literal text and the
        // `]` beside it is inert.
        let src = "\"a[string cat \"x\n#]\" ]c\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(src.len() - 1)
        );
    }

    #[test]
    fn close_quote_semicolon_opens_command_position() {
        // `;` ends a command just as a newline does, so `# ]` after it is a
        // comment; the word must reach the final `"`, not the one opening
        // the inner `"x"`.
        let src = "\"a[foo; # ]\nbar \"x\"]c\"";
        assert_eq!(
            close_quote_offset(src, 0, crate::LexerConfig::default()),
            Some(src.len() - 1)
        );
    }

    #[test]
    fn close_quote_substitution_commented_to_end_of_input_is_none() {
        // The only `]` is commented out and none follows: unterminated, so
        // no offset can be trusted.
        assert_eq!(
            close_quote_offset("\"a[\n# ]\nfoo", 0, crate::LexerConfig::default()),
            None
        );
    }

    #[test]
    fn close_quote_unterminated_word_is_none() {
        assert_eq!(
            close_quote_offset("\"abc", 0, crate::LexerConfig::default()),
            None
        );
    }

    #[test]
    fn close_quote_skips_a_reference_that_holds_a_quote() {
        let closes = |src: &str, profile: &str| {
            let config =
                crate::LexerConfig::for_profile(tcl_dialect::DialectProfile::find(profile));
            close_quote_offset(src, 0, config)
        };
        for profile in ["tcl8.4", "tcl8.6", "tcl9.0"] {
            assert_eq!(closes(r#""${o "p}z""#, profile), Some(9));
            assert_eq!(closes(r#""${o "#, profile), None);
            assert_eq!(closes(r#""${o" x"#, profile), Some(4));
        }
        assert_eq!(closes(r#""$a(x"y)z""#, "tcl8.6"), Some(9));
        assert_eq!(closes(r#""$a(x"y)z""#, "tcl9.0"), Some(5));
        assert_eq!(closes(r#""$a(x" y"#, "tcl8.6"), Some(5));
    }

    #[test]
    fn close_quote_unterminated_command_substitution_is_none() {
        // No trustworthy closer exists once the `[` never closes.
        assert_eq!(
            close_quote_offset("\"a[foo \"", 0, crate::LexerConfig::default()),
            None
        );
    }

    #[test]
    fn command_substitution_end_requires_a_complete_open_bracket() {
        let src = "[set x 1; # ] comment\nHTTP::host]";
        assert_eq!(command_substitution_end(src, 0), Some(src.len()));
        assert_eq!(command_substitution_end(src, 1), None);
        assert_eq!(command_substitution_end("[unterminated", 0), None);
    }

    #[test]
    fn close_quote_requires_an_opening_quote() {
        assert_eq!(
            close_quote_offset("plain", 0, crate::LexerConfig::default()),
            None
        );
        assert_eq!(
            close_quote_offset("\"abc\"", 99, crate::LexerConfig::default()),
            None
        );
    }

    #[test]
    fn close_quote_from_a_mid_source_offset() {
        // The optimiser/minifier call shape: an offset into a larger script.
        let src = "puts \"$a $b\" ; puts done";
        assert_eq!(
            close_quote_offset(src, 5, crate::LexerConfig::default()),
            Some(11)
        );
    }

    #[test]
    fn close_quote_agrees_with_the_token_accessor() {
        // Where a quoted word lexes as a single token, the token-bearing
        // sibling must land on the same byte — including the escaped-quote
        // shape that trips a naive "first `\"` wins" scan.
        for src in ["puts \"ab\"", "puts \"a\\\"b\"", "puts \"\""] {
            let sm = SourceMap::new(src);
            let tok = nth_word(src, 1);
            let by_offset = close_quote_offset(
                src,
                tok.span.start() as usize,
                crate::LexerConfig::default(),
            )
            .unwrap();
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
