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

//! **The** owner of "split a Tcl word into its substitution components".
//!
//! One decomposer for the `TCL_TOKEN_TEXT` / `TCL_TOKEN_BS` /
//! `TCL_TOKEN_VARIABLE` / `TCL_TOKEN_COMMAND` breakdown C Tcl's `ParseTokens`
//! (`tclParse.c`) produces for a bare or `"quoted"` word, for a `subst`
//! template, and for an array index. Before this module the same walk existed
//! four times — `runtime/rust/src/parse.rs`'s `scan_parts`, that crate's
//! `subst.rs` mirror, `tcl-vm`'s `subst.rs`, and the compiler's
//! `segmenter.rs`/`ir.rs` `WordExpr` builder — and drifted: only one of them
//! raised C's `missing close-bracket`, only one respected brace nesting when
//! finding a `]`, and only one decoded the backslashes of a literal run.
//!
//! ## Why it lives in `tcl-lexer`
//!
//! Its neighbours are already here: [`crate::braced_var_name_end`] (the
//! release-variant `${…}` close rule), [`crate::scan_array_index_observed`] (the
//! release-variant `$name(index)` scan), [`crate::command_substitution_end`]
//! (the brace/quote/comment-aware `]` search) and
//! [`crate::close_quote_offset`]. This crate sits below `tcl-syntax`, both
//! runtimes and the compiler in the dependency DAG, so a leaf module here is
//! reachable from every consumer without inverting an edge.
//!
//! ## The model
//!
//! A borrow-based enum tree, not C's `numComponents` index arithmetic:
//!
//! - [`WordBody::Literal`] — nothing to substitute; **the bytes are the
//!   value**, borrowed from the source. C's `TCL_TOKEN_SIMPLE_WORD` fast path.
//! - [`WordBody::Parts`] — [`WordPart::Text`] (a literal run with its
//!   backslash escapes already folded in — there is no separate `BS` part, so
//!   one decoder produces `subst`'s answer, not two), [`WordPart::Variable`],
//!   [`WordPart::Command`], [`WordPart::ParseError`].
//!
//! Everything borrows `&'s [u8]` from the caller's source; only a `Text` run
//! that actually had an escape to decode owns its bytes. That keeps the
//! literal fast path zero-copy, which is what lets the runtime's `parse_cache`
//! hold parsed commands against a stable script slab without the stale-slab
//! hazard of memory-management.md MM-B.6 — the borrow makes reuse-after-free a
//! compile error rather than a runtime one.
//!
//! ## Errors are parts, not a `Result`
//!
//! The scan is infallible: a malformed construct becomes a
//! [`WordPart::ParseError`] carrying C's exact message, and the parts before
//! it are still returned. That is not leniency, it is C's *order*. Verified
//! against `tclsh9.0` (9.0.4) and `tclsh8.6` (8.6.16):
//!
//! ```text
//! % proc side {} { puts ran; return S }
//! % subst {[side][b}
//! ran
//! missing close-bracket
//! ```
//!
//! `subst` substitutes incrementally, so the earlier `[side]` runs and keeps
//! its side effects before the bad bracket is reported. A consumer that wants
//! C's *script*-parsing order instead (`Tcl_ParseCommand` parses every word of
//! a command before evaluating any of them, so nothing runs) scans all its
//! words first and raises the first [`WordPart::ParseError`] it finds before
//! resolving anything.
//!
//! ## Adoption by `tcl-compiler::segmenter`
//!
//! Not done here, deliberately — the owner row is *word substitution
//! components* in `docs/design/contracts/shared-utility-contracts-rust.md`.
//! The API is shaped so it can be: [`decompose`] takes the word's *content*
//! span plus a
//! [`LexerConfig`] and returns parts whose byte extents are recoverable from
//! the borrows, which is what `WordExpr`/`WordPart` need to keep their public
//! shape (`CommandTokens::from_segmented` maps part-for-part). The segmenter
//! keeps owning *command* and *word* boundaries; only the within-word
//! breakdown moves here.

use std::borrow::Cow;

use tcl_dialect::{EscapeSyntax, TclVersion};

use crate::lexer::{LexerConfig, is_separator_byte};
use crate::parse_cut::EXTRA_AFTER_CLOSE_QUOTE;
use crate::ranges::{
    INVALID_CHARACTER_IN_ARRAY_INDEX, MISSING_CLOSE_BRACE_FOR_VAR, VarRefFault, close_quote_offset,
    command_substitution_end_bytes,
};
use crate::substitution::{backslash_subst_in, decode_escape_bytes};

/// C Tcl's error for a `"`-delimited word that never finds its closing quote
/// (`Tcl_ParseQuotedString` → `TCL_PARSE_MISSING_QUOTE`, `tclParse.c`).
/// Byte-exact on 8.6.16 and 9.0.4: `eval {list a "b}` reports `missing "`.
pub const MISSING_QUOTE: &str = "missing \"";

/// C Tcl's error for a `[` command substitution that never finds its closing
/// bracket (`ParseTokens` → `TCL_PARSE_MISSING_BRACKET`, `tclParse.c`).
/// `eval {list a [b}` and `subst {[b}` both report `missing close-bracket` on
/// 8.6.16 and 9.0.4.
pub const MISSING_CLOSE_BRACKET: &str = "missing close-bracket";

/// C Tcl's error for a `{`-delimited word that never finds its closing brace
/// (`Tcl_ParseBraces` → `TCL_PARSE_MISSING_BRACE`, `tclParse.c`).
pub const MISSING_CLOSE_BRACE: &str = "missing close-brace";

/// C Tcl's error for text welded straight onto a `{…}` word's close-brace
/// (`Tcl_ParseCommand` → `TCL_PARSE_BRACE_EXTRA`, `tclParse.c`: after
/// `Tcl_ParseBraces` returns, the next byte must be a separator or a command
/// terminator).
///
/// Measured on 8.6.16 and 9.0.4: `{a}b`, `{a}$b`, `{a}[b]`, `{}x`, `{a}{b}`
/// and `{a}{*}$b` all report `extra characters after close-brace`, and the
/// error is raised while the *command* is parsed — no word of that command is
/// substituted (`list [side] {a}b` never runs `side`) — though earlier
/// commands of the same script have already run, since `Tcl_EvalEx` parses one
/// command at a time.
///
/// The lexer reports the same text as a recoverable warning
/// (`Lexer::tokenise_all_with_warnings`) because the LSP must keep tokenising
/// broken source; `tcl_lexer::script::WordSpan::welded_after_close` is the
/// boundary owner's spelling of the same fact, and `runtime/rust` turns it
/// into this error.
pub const EXTRA_AFTER_CLOSE_BRACE: &str = "extra characters after close-brace";

/// C Tcl's error for a `$name(` array reference whose index never closes
/// (`Tcl_ParseVarName` → `TCL_PARSE_MISSING_PAREN`, `tclParse.c`).
/// `subst {$x(}` reports `missing )` on 8.6.16 and 9.0.4.
pub const MISSING_PAREN: &str = "missing )";

/// A parse failure: C's message and its `parsePtr->term`.
///
/// The term is the construct that failed, wherever it is nested: the `"`,
/// `{` or `[` that never closed, the `{` of an unterminated `${`, the `(` of
/// an index that never closed. 8.6 and later quote a failing command through
/// it (`Tcl_LogCommandInfo(…, term + 1 - commandStart)`), so it is the
/// innermost cause's position, not the outer construct's (#2172).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseFault {
    /// C's exact message.
    pub message: &'static str,
    /// Byte offset of the failed construct in the scanned source.
    pub term: usize,
}

impl ParseFault {
    const fn at(message: &'static str, term: usize) -> Self {
        Self { message, term }
    }

    /// The same fault in a source `by` bytes longer at its start.
    #[must_use]
    pub const fn shifted(self, by: usize) -> Self {
        Self::at(self.message, self.term + by)
    }

    /// The exclusive end of the command text quoted for this fault.
    #[must_use]
    pub const fn frame_end(self, release: TclVersion, script_len: usize) -> usize {
        release.parse_error_frame_end(self.term, script_len)
    }
}

/// Which substitution kinds the scan performs — C's `TCL_SUBST_*` bits, and
/// `subst`'s `-nobackslashes` / `-nocommands` / `-novariables`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Four independent switches, which is what C's `TCL_SUBST_*` bit set and
// `subst`'s three `-no*` options are; a state machine would be a fiction over
// them.
#[allow(clippy::struct_excessive_bools)]
pub struct SubstFlags {
    /// `$var` / `${var}` / `$arr(i)` (off under `-novariables`).
    pub vars: bool,
    /// `[cmd]` (off under `-nocommands`).
    pub cmds: bool,
    /// `\x` escapes (off under `-nobackslashes`).
    pub backslashes: bool,
    /// Whether a **bare** `$name` (no braces) is a variable reference.
    ///
    /// True everywhere C Tcl parses source. It is false for exactly one
    /// consumer: `tcl-vm`'s compiled-word `PUSH` operands, where the compiler
    /// has already inlined every bare `$name` it resolved and normalised the
    /// rest to `${name}`, so a surviving bare `$` is literal data. Modelling
    /// that as a flag on the shared scan keeps the VM on this owner instead of
    /// justifying a private copy.
    pub bare_var_refs: bool,
    /// Whether an unterminated `[` is literal data rather than C's
    /// `missing close-bracket`.
    ///
    /// False everywhere C Tcl parses source: there an unclosed bracket is a
    /// parse error. True for the same one consumer as
    /// [`Self::bare_var_refs`] — `tcl-vm`'s compiled-word `PUSH` operands —
    /// because the codegen has already decoded that word's source escapes,
    /// so the `\[` a source word wrote to *prevent* substitution arrives
    /// here as a bare `[` with no closer. C never reaches this state: it
    /// parsed and balanced the source long before, so a surviving unclosed
    /// `[` in a compiled word is always data (`expr {$ch eq "\["}`), never
    /// a parse error to re-raise.
    pub unclosed_bracket_is_data: bool,
    /// Whether the text is a runtime's Tcl value, whose escapes may name a
    /// lone surrogate, rather than source read as Rust text, where that is
    /// U+FFFD.
    pub tcl_values: bool,
}

impl Default for SubstFlags {
    /// Everything on — a bare/quoted source word, and plain `subst`.
    fn default() -> Self {
        Self {
            vars: true,
            cmds: true,
            backslashes: true,
            bare_var_refs: true,
            unclosed_bracket_is_data: false,
            tcl_values: false,
        }
    }
}

impl SubstFlags {
    /// The compiled-word flavour: `${…}` and `[…]` substitute, a bare `$` is
    /// literal. See [`SubstFlags::bare_var_refs`].
    #[must_use]
    pub const fn compiled_word() -> Self {
        Self {
            vars: true,
            cmds: true,
            backslashes: true,
            bare_var_refs: false,
            unclosed_bracket_is_data: true,
            tcl_values: false,
        }
    }
}

/// One substitution component of a non-literal word (or `subst` input).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordPart<'s> {
    /// A literal run with its backslash escapes already decoded under the
    /// release's grammar when backslash substitution is active. Borrows the
    /// source when there was nothing to decode (the fast path).
    Text(Cow<'s, [u8]>),
    /// `$name` / `${name}` / `$arr(index)`.
    Variable(VarRef<'s>),
    /// `[...]` command substitution — the inner script, brackets stripped.
    Command(&'s [u8]),
    /// A construct C's parser rejects, carrying its exact message. See the
    /// module docs for why this is a part and not a `Result`.
    ParseError(&'static str),
}

/// A variable reference whose array index (if any) is itself decomposed —
/// the index is substituted at evaluation time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarRef<'s> {
    /// The bare / `${…}` name, always literal.
    pub name: &'s [u8],
    /// `Some` for `$arr(index)`: the index's own components.
    pub index: Option<Vec<WordPart<'s>>>,
}

/// A variable reference with its array index left as a **raw source span** —
/// what a consumer that substitutes the index itself needs (`tcl-vm`'s
/// `subst`, whose index substitution has its own control-flow rules).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawVarRef<'s> {
    /// The bare / `${…}` name.
    pub name: &'s [u8],
    /// `Some` for `$arr(index)`: the unsubstituted index text.
    pub index: Option<&'s [u8]>,
    /// Byte offset just past the whole reference.
    pub next: usize,
}

/// A word's content: a literal (nothing to substitute) or a component list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordBody<'s> {
    /// The bytes are the value — C's `TCL_TOKEN_SIMPLE_WORD`.
    Literal(&'s [u8]),
    /// Components to substitute and concatenate.
    Parts(Vec<WordPart<'s>>),
}

/// A top-level component of [`decompose_spanned`] with its byte extent in the
/// scanned source.
///
/// The extent is what a consumer that keeps *positions* needs — the compiler's
/// `WordExpr` carries a source span per part — and it is not recoverable from
/// the part alone: a [`WordPart::Text`] whose escapes were decoded owns its
/// bytes, and a [`WordPart::ParseError`] borrows nothing. A `Text` extent is
/// the raw, undecoded run; a `Variable` extent covers `$` through the end of
/// the reference (the closing `}` or `)` included); a `Command` extent covers
/// both brackets; a `ParseError` extent runs from the construct C rejected to
/// the end of the source, which is where C stopped parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpannedPart<'s> {
    /// The component.
    pub part: WordPart<'s>,
    /// Byte offset of the component's first source byte.
    pub start: usize,
    /// Byte offset one past the component's last source byte.
    pub end: usize,
}

/// Cap on `$name(index)` nesting depth [`decompose`] recurses into while
/// parsing an index's own components.
///
/// The index parse is self-recursive with no natural bound — `$a($b($c(…)))`
/// costs one native frame group per `(` — and is reachable from ordinary
/// `subst` / word substitution with no special syntax, so unbounded input
/// aborts the process with an uncatchable stack overflow.
/// Empirically that class of recursion overflowed a 256 KiB stack between
/// depth 100-150 and a 1 MiB stack by depth 2000; `crate::lexer`'s
/// `MAX_ARRAY_INDEX_DEPTH` measured the same construct at the token layer.
/// 64 is far past any real nesting and comfortably under every measured crash
/// threshold, with room for a smaller WASM host stack. Past the cap the index
/// is kept as one literal text run instead of recursing — graceful
/// degradation, matching `scan_array_index_body`'s.
const MAX_INDEX_DEPTH: u32 = 64;

/// Decompose `src` into its substitution components under `flags`.
///
/// `src` is a word's **content** (delimiters already stripped) or a `subst`
/// template. Returns [`WordBody::Literal`] — a borrow of `src`, with no
/// allocation at all — when no enabled substitution actually occurs. That
/// check (`triggers`) is hoisted here, ahead of `scan_parts`'s walk, so
/// this fast path never builds the one-element `Vec` [`decompose_spanned`]'s
/// contract requires; see the module docs' "zero-copy" claim.
#[must_use]
pub fn decompose(src: &[u8], flags: SubstFlags, config: LexerConfig) -> WordBody<'_> {
    if !triggers(src, flags) {
        return WordBody::Literal(src);
    }
    body_of(scan_parts(src, flags, config, 0))
}

/// [`decompose`] with each top-level component's byte extent in `src`.
///
/// A word with nothing to substitute comes back as exactly one borrowed
/// [`WordPart::Text`] spanning all of `src` — the same span [`decompose`]
/// collapses to [`WordBody::Literal`]. Index components of a `$arr(index)`
/// reference are nested inside the [`WordPart::Variable`] without extents.
#[must_use]
pub fn decompose_spanned(
    src: &[u8],
    flags: SubstFlags,
    config: LexerConfig,
) -> Vec<SpannedPart<'_>> {
    decompose_at_depth(src, flags, config, 0)
}

/// [`decompose_spanned`] with the index of each `$arr(index)` left as one text
/// run of its source, for a caller that decomposes the index itself.
#[must_use]
pub fn decompose_spanned_raw_indices(
    src: &[u8],
    flags: SubstFlags,
    config: LexerConfig,
) -> Vec<SpannedPart<'_>> {
    decompose_at_depth(src, flags, config, MAX_INDEX_DEPTH)
}

/// C's `TCL_TOKEN_SIMPLE_WORD` collapse. A span whose only component is one
/// *borrowed* text run had nothing to substitute after all — a `$` with no
/// name behind it, a `[` that the flags left inert — so it goes back as a
/// zero-copy `Literal`. An *owned* run (escapes were decoded) cannot: it no
/// longer borrows the source.
fn body_of(parts: Vec<SpannedPart<'_>>) -> WordBody<'_> {
    if let [
        SpannedPart {
            part: WordPart::Text(Cow::Borrowed(b)),
            ..
        },
    ] = parts.as_slice()
    {
        return WordBody::Literal(b);
    }
    WordBody::Parts(parts.into_iter().map(|spanned| spanned.part).collect())
}

/// Where the `"`-delimited word opening at `open_quote` closes, or
/// [`MISSING_QUOTE`].
///
/// The one place the `missing "` spelling is decided. Delegates the search to
/// [`close_quote_offset`], which steps over `\X` pairs, variable references and
/// complete `[…]` substitutions so a `"` inside any does not close the word.
pub fn quoted_word_close(
    source: &str,
    open_quote: usize,
    config: LexerConfig,
) -> Result<usize, &'static str> {
    close_quote_offset(source, open_quote, config).ok_or(MISSING_QUOTE)
}

/// Scan the `$`-reference at `src[at]`, leaving any array index as raw source.
///
/// `Ok(None)` means the `$` is **not** a reference and is literal text — C's
/// rule when the next byte is neither `{` nor a name byte. An unterminated
/// `${…}` / `$name(` is different: those are C's errors, returned as `Err`.
///
/// The variable and index grammar is resolved through the shared lexical owners:
/// [`braced_var_name_end`] for the `${…}` close rule (8.x stops at the first
/// literal `}`; 9.x counts nesting and skips `\X`) and [`crate::scan_array_index_observed`]
/// for which raw bytes an index accepts.
pub fn scan_var_ref(
    src: &[u8],
    at: usize,
    config: LexerConfig,
) -> Result<Option<RawVarRef<'_>>, &'static str> {
    scan_var_ref_at(src, at, config).map_err(|fault| fault.message)
}

/// The fault [`decompose_spanned`] reports as the [`WordPart::ParseError`]
/// starting at `src[at]`, with its term, or `None` when no `$` or `[`
/// construct fails there.
///
/// The part's extent starts at the construct C rejected, which for a nested
/// failure is the outer one: `[list "a` fails at its `[`, while C's term is the
/// `"`. This re-scans that one construct for the innermost cause; it is meant
/// for the error path, after the decomposition has already found the failure.
#[must_use]
pub fn parse_fault_at(
    src: &[u8],
    at: usize,
    flags: SubstFlags,
    config: LexerConfig,
) -> Option<ParseFault> {
    match src.get(at) {
        Some(b'$') => scan_var_ref_at(src, at, config).err(),
        Some(b'[') => command_subst_close_at(src, at, flags, config).err(),
        _ => None,
    }
}

/// The fault of the unterminated expression operand starting at `src[at]`: a
/// variable, a command substitution, or a quoted or braced word.
#[must_use]
pub fn operand_fault_at(src: &[u8], at: usize, config: LexerConfig) -> Option<ParseFault> {
    let flags = SubstFlags::default();
    match src.get(at)? {
        b'"' => error_inside_unterminated(&src[at + 1..], flags, config)
            .map(|inner| inner.shifted(at + 1))
            .or(Some(ParseFault::at(MISSING_QUOTE, at))),
        b'{' => Some(ParseFault::at(MISSING_CLOSE_BRACE, at)),
        _ => parse_fault_at(src, at, flags, config),
    }
}

fn scan_var_ref_at(
    src: &[u8],
    at: usize,
    config: LexerConfig,
) -> Result<Option<RawVarRef<'_>>, ParseFault> {
    debug_assert_eq!(src.get(at), Some(&b'$'), "caller must point at a `$`");
    // This decomposer models C Tcl's `Tcl_ParseVarName`; Jim's extensions
    // are not part of it.
    let config = LexerConfig {
        var_syntax: config.var_syntax.tcl_core(),
        ..config
    };
    let Some(extent) = crate::ranges::var_ref_extent(src, at, config) else {
        return Ok(None);
    };
    let open = extent.name.end;
    match extent.fault {
        None => {
            return Ok(Some(RawVarRef {
                name: &src[extent.name],
                index: extent.index.map(|index| &src[index]),
                next: extent.end,
            }));
        }
        Some(VarRefFault::UnclosedName) => {
            return Err(ParseFault::at(MISSING_CLOSE_BRACE_FOR_VAR, at + 1));
        }
        Some(VarRefFault::InvalidIndexByte(_)) => {
            return Err(ParseFault::at(INVALID_CHARACTER_IN_ARRAY_INDEX, open));
        }
        Some(VarRefFault::UnclosedIndex) => {}
    }
    // An index can be unterminated because a construct *inside* it is: C
    // reports that inner error, not the missing `)`. `subst {$a([foo)}` is
    // `missing close-bracket` on 8.6.16/9.0.4. Tcl_ParseVarName enables every
    // substitution in an index.
    Err(
        error_inside_unterminated(&src[open + 1..], SubstFlags::default(), config)
            .map_or(ParseFault::at(MISSING_PAREN, open), |inner| {
                inner.shifted(open + 1)
            }),
    )
}

/// Where the `[` command substitution at `at` closes — one byte **past** the
/// `]` — or the error C reports for it.
///
/// The search is [`command_substitution_end`](crate::command_substitution_end),
/// which is brace-, quote- and comment-aware: a `]` written inside `{…}`, a
/// `"…"` word, or a `#` comment of the substituted script does not close it.
/// Every private copy this module replaced got at least one of those wrong.
///
/// When nothing closes it, the error is **not** automatically
/// [`MISSING_CLOSE_BRACKET`]. A substituted `[…]` is a *script*: C recurses
/// into `Tcl_ParseCommand` at the bracket rather than hunting for the matching
/// `]` first, so an error it meets inside the bracket surfaces instead. With
/// `t` = `[set y ${a{b]`, `subst $t` reports `missing close-brace for variable
/// name` on both oracles, not `missing close-bracket`.
pub fn command_subst_close(
    src: &[u8],
    at: usize,
    flags: SubstFlags,
    config: LexerConfig,
) -> Result<usize, &'static str> {
    command_subst_close_at(src, at, flags, config).map_err(|fault| fault.message)
}

fn command_subst_close_at(
    src: &[u8],
    at: usize,
    flags: SubstFlags,
    config: LexerConfig,
) -> Result<usize, ParseFault> {
    match command_substitution_end_bytes(src, at) {
        Some(end) => Ok(end),
        None => Err(error_inside_unterminated_bracket(src, at, flags, config)),
    }
}

/// Whether any byte of `src` could start a substitution `flags` has enabled —
/// the "nothing to do" test shared by [`decompose`]'s fast path and
/// [`decompose_at_depth`]'s.
fn triggers(src: &[u8], flags: SubstFlags) -> bool {
    src.iter().any(|&c| {
        (flags.vars && c == b'$') || (flags.cmds && c == b'[') || (flags.backslashes && c == b'\\')
    })
}

fn decompose_at_depth(
    src: &[u8],
    flags: SubstFlags,
    config: LexerConfig,
    depth: u32,
) -> Vec<SpannedPart<'_>> {
    if !triggers(src, flags) {
        return vec![SpannedPart {
            part: WordPart::Text(Cow::Borrowed(src)),
            start: 0,
            end: src.len(),
        }];
    }
    scan_parts(src, flags, config, depth)
}

/// The substitution walk itself, once [`triggers`] has confirmed there is
/// something to scan for. Shared by [`decompose`] (triggered case) and
/// [`decompose_at_depth`] (always, including the recursive `$name(index)`
/// call) so the walk exists exactly once.
fn scan_parts(
    src: &[u8],
    flags: SubstFlags,
    config: LexerConfig,
    depth: u32,
) -> Vec<SpannedPart<'_>> {
    let len = src.len();
    // Computed once per call, not per byte: whether this call already sits at
    // the index-nesting cap, so any `$name(index)` here keeps its index as
    // literal text rather than recursing further.
    let past_cap = depth >= MAX_INDEX_DEPTH;

    let mut parts: Vec<SpannedPart> = Vec::new();
    let mut lit_start = 0usize;
    let mut i = 0usize;

    while i < len {
        let c = src[i];
        if flags.vars && c == b'$' && starts_var_ref(src, i, flags, config.var_syntax) {
            flush_text(&mut parts, src, lit_start, i, flags, config.escapes);
            match scan_var_ref(src, i, config) {
                Ok(Some(raw)) => {
                    let index = raw.index.map(|idx| {
                        if past_cap {
                            vec![WordPart::Text(Cow::Borrowed(idx))]
                        } else {
                            // Tcl_ParseVarName parses the index with TCL_SUBST_ALL.
                            match body_of(decompose_at_depth(
                                idx,
                                SubstFlags::default(),
                                config,
                                depth + 1,
                            )) {
                                WordBody::Literal(b) => vec![WordPart::Text(Cow::Borrowed(b))],
                                WordBody::Parts(p) => p,
                            }
                        }
                    });
                    parts.push(SpannedPart {
                        part: WordPart::Variable(VarRef {
                            name: raw.name,
                            index,
                        }),
                        start: i,
                        end: raw.next,
                    });
                    i = raw.next;
                }
                // `Ok(None)` cannot happen: `starts_var_ref` already tested
                // the same condition `scan_var_ref` returns `None` for. Kept
                // total anyway — a literal `$` is the answer either way.
                Ok(None) => {
                    i += 1;
                    continue;
                }
                // C stops parsing here. So do we: the components already
                // scanned are kept (they run first — see the module docs) and
                // the error terminates the walk.
                Err(msg) => {
                    parts.push(SpannedPart {
                        part: WordPart::ParseError(msg),
                        start: i,
                        end: len,
                    });
                    return parts;
                }
            }
            lit_start = i;
        } else if flags.cmds && c == b'[' {
            match command_subst_close(src, i, flags, config) {
                Ok(end) => {
                    flush_text(&mut parts, src, lit_start, i, flags, config.escapes);
                    parts.push(SpannedPart {
                        part: WordPart::Command(&src[i + 1..end - 1]),
                        start: i,
                        end,
                    });
                    i = end;
                    lit_start = i;
                }
                // A compiled word's unclosed `[` is data the codegen already
                // decoded, not a parse error. Nothing is flushed: the bracket
                // stays inside the literal run it sits in, so a word with
                // nothing else to substitute still collapses to one `Literal`.
                Err(_) if flags.unclosed_bracket_is_data => i += 1,
                Err(msg) => {
                    flush_text(&mut parts, src, lit_start, i, flags, config.escapes);
                    parts.push(SpannedPart {
                        part: WordPart::ParseError(msg),
                        start: i,
                        end: len,
                    });
                    return parts;
                }
            }
        } else if flags.backslashes && c == b'\\' && i + 1 < len {
            // Step over the escaped byte so an escaped `$` / `[` is not a
            // substitution boundary. Only the byte immediately after the
            // backslash matters here — a longer escape's trailing digits are
            // ordinary run text — because the whole run is decoded once, at
            // `flush_text`.
            i += 2;
        } else {
            i += 1;
        }
    }
    flush_text(&mut parts, src, lit_start, len, flags, config.escapes);
    parts
}

/// [`command_subst_close`]'s error choice for an unterminated `[`.
///
/// The walk is iterative on purpose: recursing back into [`decompose`] would
/// cost one native frame per unterminated bracket, and `[[[[[…` is ordinary
/// `subst` input.
fn error_inside_unterminated_bracket(
    src: &[u8],
    at: usize,
    flags: SubstFlags,
    config: LexerConfig,
) -> ParseFault {
    error_inside_unterminated(&src[at + 1..], flags, config)
        .map_or(ParseFault::at(MISSING_CLOSE_BRACKET, at), |inner| {
            inner.shifted(at + 1)
        })
}

/// The error C reports for the first unterminated construct in `src`, or
/// `None` when every construct inside it closes.
///
/// The substituted text of an unterminated `[…]` — and of an unterminated
/// `$a(…)` — is a script C parses before it can complain about the missing
/// closer, so an unterminated construct *inside* is the error it reports:
/// `subst {[list "abc}` is `missing "`, not `missing close-bracket`.
///
/// The walk is **iterative**: an unclosed `[` does not recurse, it records
/// itself as the fallback and keeps scanning the same buffer, since everything
/// after it is inside it. Recursing here would cost one native stack frame
/// per unmatched bracket, so a template of many `[` bytes would abort the
/// process instead of returning a catchable error.
///
/// It is also deliberately shallow — one word level, no command splitting —
/// because full script segmentation belongs to the boundary owner. It
/// covers the constructs whose closers are unambiguous from here and leaves
/// the outer error for everything else.
fn error_inside_unterminated(
    src: &[u8],
    flags: SubstFlags,
    config: LexerConfig,
) -> Option<ParseFault> {
    // The innermost unclosed `[` seen so far: the answer if nothing deeper
    // turns out to be unterminated. Each one met is inside the last, so the
    // latest is C's term.
    let mut pending: Option<ParseFault> = None;
    let mut i = 0usize;
    let mut command_position = true;
    let mut closable = true;
    // Whether the scan is inside a word. A `"` or `{` only opens one at a word
    // boundary, and a `#` only opens a comment at the start of a *word* that
    // is also at command position — an escaped byte is word content, so
    // `[\;# {` is a word `\;#` then a `{` word (C: `missing close-brace`),
    // not a comment.
    let mut in_word = false;
    while i < src.len() {
        let c = src[i];
        match c {
            // An escape is word content: it starts a word if one was not
            // open, and it is never a separator.
            b'\\' => {
                in_word = true;
                command_position = false;
                i += 2;
            }
            // A comment runs to the end of the line, and a `"` or `{` inside
            // it opens nothing.
            b'#' if command_position && !in_word => {
                while i < src.len() && src[i] != b'\n' {
                    i += 1;
                }
            }
            b'$' if flags.vars && starts_var_ref(src, i, flags, config.var_syntax) => {
                match scan_var_ref_at(src, i, config) {
                    Ok(Some(raw)) => i = raw.next,
                    Ok(None) => i += 1,
                    Err(fault) => return Some(fault),
                }
                command_position = false;
                in_word = true;
            }
            // `closable` collapses the pathological all-`[` template to a
            // linear walk: with no `]` left in the buffer no bracket from here
            // can close, so there is nothing to search for.
            b'[' if flags.cmds && closable => {
                if let Some(end) = command_substitution_end_bytes(src, i) {
                    i = end;
                    command_position = false;
                    in_word = true;
                } else {
                    pending = Some(ParseFault::at(MISSING_CLOSE_BRACKET, i));
                    closable = src[i..].contains(&b']');
                    i += 1;
                    // The unclosed bracket opens a nested script.
                    command_position = true;
                    in_word = false;
                }
            }
            b'[' => {
                pending = Some(ParseFault::at(MISSING_CLOSE_BRACKET, i));
                i += 1;
                command_position = true;
                in_word = false;
            }
            b'"' if !in_word => match close_quote_offset_bytes(src, i, config) {
                Ok(end) => {
                    i = end + 1;
                    if config.quote_termination.is_strict() && !word_may_end(src, i, config) {
                        return Some(ParseFault::at(EXTRA_AFTER_CLOSE_QUOTE, i));
                    }
                    command_position = false;
                    in_word = true;
                }
                Err(fault) => return Some(fault),
            },
            b'{' if !in_word && expands(&src[i..], config) => i += 3,
            b'{' if !in_word => match brace_word_close(src, i) {
                Some(end) => {
                    i = end + 1;
                    if !word_may_end(src, i, config) {
                        return Some(ParseFault::at(EXTRA_AFTER_CLOSE_BRACE, i));
                    }
                    command_position = false;
                    in_word = true;
                }
                None => return Some(ParseFault::at(MISSING_CLOSE_BRACE, i)),
            },
            b'\n' | b';' => {
                command_position = true;
                in_word = false;
                i += 1;
            }
            _ => {
                if c.is_ascii_whitespace() {
                    in_word = false;
                } else {
                    command_position = false;
                    in_word = true;
                }
                i += 1;
            }
        }
    }
    pending
}

/// Whether a word of a substituted script may end before `at`: a separator, a
/// command's end or the closing bracket follows it, or the dialect starts a
/// word there.
fn word_may_end(src: &[u8], at: usize, config: LexerConfig) -> bool {
    config.irules_brace_separator
        || src.get(at).is_none_or(|&byte| match byte {
            b']' => true,
            b'\\' => src.get(at + 1) == Some(&b'\n'),
            _ => is_separator_byte(byte, config.word_separators),
        })
}

/// Whether `word` starts with a `{*}` that expands the word after it.
fn expands(word: &[u8], config: LexerConfig) -> bool {
    config.expand_syntax && word.starts_with(b"{*}") && !word_may_end(word, 3, config)
}

/// Whether the `$` at `at` opens a variable reference under `flags`.
fn starts_var_ref(
    src: &[u8],
    at: usize,
    flags: SubstFlags,
    syntax: tcl_dialect::VarSyntax,
) -> bool {
    match src.get(at + 1) {
        Some(b'{') => true,
        Some(b'(') => flags.bare_var_refs,
        Some(_) => {
            flags.bare_var_refs
                && crate::ranges::bare_var_name_end(src, at + 1, syntax.tcl_core()) > at + 1
        }
        None => false,
    }
}

/// The index of the `"` closing the quoted word opening at `at`.
///
/// Steps over `\X` pairs, variable references and complete `[…]`
/// substitutions, as C parses the word's tokens left to right: an
/// **incomplete** nested substitution is the bracket's error, not the
/// quote's (`subst {[list "[foo}` is `missing close-bracket`), and an
/// unterminated `${` is the variable name's.
fn close_quote_offset_bytes(
    src: &[u8],
    at: usize,
    config: LexerConfig,
) -> Result<usize, ParseFault> {
    let mut i = at + 1;
    while i < src.len() {
        match src[i] {
            b'\\' => i += 2,
            b'$' => match scan_var_ref_at(src, i, config)? {
                Some(raw) => i = raw.next,
                None => i += 1,
            },
            b'[' => match command_substitution_end_bytes(src, i) {
                Some(end) => i = end,
                None => return Err(ParseFault::at(MISSING_CLOSE_BRACKET, i)),
            },
            b'"' => return Ok(i),
            _ => i += 1,
        }
    }
    Err(ParseFault::at(MISSING_QUOTE, at))
}

/// The index of the `}` closing the braced word opening at `at`, counting
/// nesting and stepping over `\X` pairs.
fn brace_word_close(src: &[u8], at: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut i = at + 1;
    while i < src.len() {
        match src[i] {
            b'\\' => i += 2,
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    None
}

/// Push `src[start..end]` as a [`WordPart::Text`], decoding its escapes under
/// the release's grammar when backslash substitution is on (borrowing else).
fn flush_text<'s>(
    parts: &mut Vec<SpannedPart<'s>>,
    src: &'s [u8],
    start: usize,
    end: usize,
    flags: SubstFlags,
    escapes: EscapeSyntax,
) {
    if end > start {
        let run = &src[start..end];
        let text = if flags.backslashes && flags.tcl_values && run.contains(&b'\\') {
            Cow::Owned(decode_value_bytes(run, escapes))
        } else if flags.backslashes {
            decode_bytes_in(run, escapes)
        } else {
            Cow::Borrowed(run)
        };
        parts.push(SpannedPart {
            part: WordPart::Text(text),
            start,
            end,
        });
    }
}

/// Byte adapter over the one escape decoder ([`backslash_subst_in`]).
///
/// `tcl_syntax::backslash::decode_bytes_in` is the identical adapter one
/// altitude up; both are `&str` round-trips over this crate's decoder, which
/// stays the single owner of the escape grammar. Non-UTF-8 input cannot occur
/// for a well-formed Tcl string rep and borrows through unchanged.
fn decode_bytes_in(raw: &[u8], escapes: EscapeSyntax) -> Cow<'_, [u8]> {
    let Ok(s) = core::str::from_utf8(raw) else {
        return Cow::Borrowed(raw);
    };
    match backslash_subst_in(s, escapes) {
        Cow::Borrowed(b) => Cow::Borrowed(b.as_bytes()),
        Cow::Owned(o) => Cow::Owned(o.into_bytes()),
    }
}

/// Decode the escapes of a Tcl value, keeping a surrogate in its three bytes.
fn decode_value_bytes(raw: &[u8], escapes: EscapeSyntax) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(raw.len());
    let mut pos = 0;
    while let Some(offset) = raw[pos..].iter().position(|&byte| byte == b'\\') {
        let start = pos + offset;
        out.extend_from_slice(&raw[pos..start]);
        let (end, point) = decode_escape_bytes(raw, start, escapes, value_codepoint);
        push_value_codepoint(&mut out, point);
        pos = end;
    }
    out.extend_from_slice(&raw[pos..]);
    out
}

/// The code point `bytes` starts with, a surrogate included, and its width.
fn value_codepoint(bytes: &[u8]) -> (u32, usize) {
    let width = match bytes.first() {
        Some(0xc0..=0xdf) => 2,
        Some(0xe0..=0xef) => 3,
        Some(0xf0..=0xf7) => 4,
        _ => 1,
    };
    let Some((&lead, rest)) = bytes.get(..width).and_then(<[u8]>::split_first) else {
        return (u32::from(char::REPLACEMENT_CHARACTER), 1);
    };
    let lead = u32::from(lead) & if width == 1 { 0xff } else { 0x7f >> width };
    let point = rest
        .iter()
        .fold(lead, |point, byte| (point << 6) | u32::from(byte & 0x3f));
    (point, width)
}

fn push_value_codepoint(out: &mut Vec<u8>, point: u32) {
    if (0xd800..=0xdfff).contains(&point) {
        let [low, mid, ..] = point.to_le_bytes();
        out.extend([
            0xed,
            0x80 | ((mid & 0x0f) << 2) | (low >> 6),
            0x80 | (low & 0x3f),
        ]);
    } else {
        let ch = char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER);
        out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
    }
}

#[cfg(test)]
mod tests {

    /// An unterminated construct reports the *innermost* cause, as C does:
    /// `subst {[list "abc}` is `missing "` and `subst {$a([foo)}` is
    /// `missing close-bracket` on tclsh 8.6.16 and 9.0.4 — not the outer
    /// `missing close-bracket` / `missing )`.
    #[test]
    fn an_unterminated_construct_reports_its_innermost_cause() {
        let config = LexerConfig::default();
        let flags = SubstFlags::default();
        let err = |src: &[u8]| match decompose(src, flags, config) {
            WordBody::Parts(parts) => parts.iter().find_map(|p| match p {
                WordPart::ParseError(m) => Some(*m),
                _ => None,
            }),
            WordBody::Literal(_) => None,
        };
        assert_eq!(err(br#"[list "abc"#), Some(MISSING_QUOTE));
        assert_eq!(err(b"[list {abc"), Some(MISSING_CLOSE_BRACE));
        assert_eq!(err(b"[list {a}{b"), Some(EXTRA_AFTER_CLOSE_BRACE));
        assert_eq!(err(br#"[list "a"b"#), Some(EXTRA_AFTER_CLOSE_QUOTE));
        assert_eq!(err(b"[list {*}{a} {b}"), Some(MISSING_CLOSE_BRACKET));
        assert_eq!(err(b"$a([foo)"), Some(MISSING_CLOSE_BRACKET));
        // A bracket whose words all close still reports the missing bracket,
        // and a closed one is no error at all.
        assert_eq!(err(br#"[list "abc" def"#), Some(MISSING_CLOSE_BRACKET));
        assert_eq!(err(br#"[list "abc"]"#), None);
        assert_eq!(err(b"$a(plain"), Some(MISSING_PAREN));
        // An incomplete substitution *inside* a quoted word is the bracket's
        // error, not the quote's, and a `"` inside a comment opens nothing.
        // tclsh 9.0.4 answers `missing close-bracket` for both.
        assert_eq!(err(br#"[list "[foo"#), Some(MISSING_CLOSE_BRACKET));
        assert_eq!(
            err(br#"[list
# a " comment
"#),
            Some(MISSING_CLOSE_BRACKET)
        );
        // An escaped byte is word content, so the `#` after `\;` is data (the
        // `{` then opens a word) and the `"` after the escaped blank is inside
        // the `foo` word, not a word opener. tclsh 9.0.4 answers
        // `missing close-brace` and `missing close-bracket`.
        assert_eq!(err(br"[\;# {"), Some(MISSING_CLOSE_BRACE));
        assert_eq!(err(br#"[foo\ "abc"#), Some(MISSING_CLOSE_BRACKET));
    }

    /// The walk over an unterminated bracket is iterative: a template of many
    /// unmatched `[` must return C's catchable error, not exhaust the native
    /// stack. Recursing per bracket aborted the process instead.
    #[test]
    fn many_unmatched_brackets_do_not_exhaust_the_stack() {
        let src = vec![b'['; 100_000];
        assert_eq!(
            decompose(&src, SubstFlags::default(), LexerConfig::default()),
            WordBody::Parts(vec![WordPart::ParseError(MISSING_CLOSE_BRACKET)])
        );
    }

    /// A compiled word's unclosed `[` is data, not `missing close-bracket`:
    /// the codegen decoded the source's `\[` to a bare `[` before the VM saw
    /// it, so re-raising C's parse error breaks `expr {$ch eq "\["}`
    /// (tclsh 8.6.16 / 9.0.4 both answer with the comparison, not an error).
    /// A source word keeps the error.
    #[test]
    fn an_unclosed_bracket_is_data_only_for_a_compiled_word() {
        let config = LexerConfig::default();
        let compiled = SubstFlags::compiled_word();
        // Nothing substituted after all, so both collapse to a borrowed
        // `Literal` by the `TCL_TOKEN_SIMPLE_WORD` rule.
        assert_eq!(decompose(b"[", compiled, config), WordBody::Literal(b"["));
        assert_eq!(
            decompose(b"a[b", compiled, config),
            WordBody::Literal(b"a[b")
        );
        // A closed bracket still substitutes, and text after an unclosed one
        // is not emitted twice.
        assert_eq!(
            decompose(b"x[y]z[w", compiled, config),
            WordBody::Parts(vec![
                WordPart::Text(Cow::Borrowed(b"x")),
                WordPart::Command(b"y"),
                WordPart::Text(Cow::Borrowed(b"z[w")),
            ])
        );
        // A source word keeps C's parse error.
        assert_eq!(
            decompose(b"a[b", SubstFlags::default(), config),
            WordBody::Parts(vec![
                WordPart::Text(Cow::Borrowed(b"a")),
                WordPart::ParseError(MISSING_CLOSE_BRACKET),
            ])
        );
    }
    use std::fmt::Write as _;

    use super::*;
    use tcl_dialect::{ArrayIndexSyntax, BracedVarStyle};

    /// The oracle sheet behind the expectations in this module. Every message
    /// and every release-split reading below was taken from running these
    /// lines under `tclsh9.0` (9.0.4) and `tclsh8.6` (8.6.16); paste the sheet
    /// into either interpreter to re-derive them without this harness.
    ///
    /// ```text
    /// % set a hi ; set arr(k) v
    /// % subst {${a{b}c}}      9.0: can't read "a{b}c"   8.6: can't read "a{b"
    /// % subst {${a\}b}}       9.0: can't read "a\}b"    8.6: can't read "a\"
    /// % subst {${a}           both: missing close-brace for variable name
    /// % subst {$arr({k})}     9.0: invalid character in array index
    /// %                       8.6: can't read "arr({k})": no such element…
    /// % subst {x[b}           both: missing close-bracket
    /// % subst {$arr(}         both: missing )
    /// % eval {list a "b}      both: missing "
    /// % subst {[list {a]b}]}  both: a\]b          (the `]` in braces is inert)
    /// % subst {[list "a]b"]}  both: a\]b          (…and in a quoted word)
    /// % subst "\[list a\n# ]\nb]"
    /// %                       both: invalid command name "b"
    /// %                                           (…and in a comment)
    /// % subst {price$ x}      both: price$ x      (a `$` with no name is data)
    /// % subst {\$a}           both: $a
    /// ```
    const ORACLE_SHEET: () = ();

    fn config(braced_var: BracedVarStyle, array_index: ArrayIndexSyntax) -> LexerConfig {
        LexerConfig {
            braced_var,
            array_index,
            ..LexerConfig::default()
        }
    }

    fn nine() -> LexerConfig {
        config(BracedVarStyle::Tcl9Nesting, ArrayIndexSyntax::Tcl9)
    }

    fn eight() -> LexerConfig {
        config(BracedVarStyle::FirstClose, ArrayIndexSyntax::Tcl8)
    }

    fn parts(src: &[u8], cfg: LexerConfig) -> Vec<WordPart<'_>> {
        match decompose(src, SubstFlags::default(), cfg) {
            WordBody::Parts(p) => p,
            WordBody::Literal(b) => panic!("expected parts, got literal {b:?}"),
        }
    }

    fn text(bytes: &[u8]) -> WordPart<'_> {
        WordPart::Text(Cow::Borrowed(bytes))
    }

    fn scalar(name: &[u8]) -> WordPart<'_> {
        WordPart::Variable(VarRef { name, index: None })
    }

    #[test]
    fn a_word_with_no_trigger_is_a_borrowed_literal() {
        let src = b"plainword";
        let WordBody::Literal(got) = decompose(src, SubstFlags::default(), nine()) else {
            panic!("expected the literal fast path");
        };
        // Zero-copy: the same allocation, not a copy of it. This is the
        // property `parse_cache` (memory-management.md MM-B.6) rests on.
        assert!(std::ptr::eq(got.as_ptr(), src.as_ptr()));
    }

    #[test]
    fn text_variable_and_command_split_out() {
        assert_eq!(
            parts(b"x${name}y", nine()),
            vec![text(b"x"), scalar(b"name"), text(b"y")]
        );
        assert_eq!(
            parts(b"a[clock seconds]b", nine()),
            vec![text(b"a"), WordPart::Command(b"clock seconds"), text(b"b")]
        );
        assert_eq!(
            parts(b"$arr($i)", nine()),
            vec![WordPart::Variable(VarRef {
                name: b"arr",
                index: Some(vec![scalar(b"i")]),
            })]
        );
    }

    /// A `$` that is not followed by `{` or a name byte is literal text
    /// (`Tcl_ParseVarName`): `subst {price$ x}` is `price$ x` on both oracles.
    #[test]
    fn a_dollar_with_no_name_is_data() {
        assert_eq!(
            decompose(b"price$ x", SubstFlags::default(), nine()),
            WordBody::Literal(b"price$ x")
        );
        // …and an escaped `$` is data too — the escape is folded into the run,
        // not left as a separate part (`subst {\$a}` is `$a`).
        assert_eq!(parts(b"\\$a", nine()), vec![text(b"$a")]);
        assert_eq!(parts(b"\\[a]", nine()), vec![text(b"[a]")]);
    }

    /// `Tcl_ParseVarName`'s `${…}` close rule differs
    /// between the 8.x family (first literal `}`) and 9.x (brace nesting, with
    /// `\X` inert), and the difference is user-visible in the *name* read.
    #[test]
    fn braced_var_close_rule_follows_the_release() {
        assert_eq!(parts(b"${a{b}c}", nine()), vec![scalar(b"a{b}c")]);
        assert_eq!(
            parts(b"${a{b}c}", eight()),
            vec![scalar(b"a{b"), text(b"c}")]
        );
        assert_eq!(parts(b"${a\\}b}", nine()), vec![scalar(b"a\\}b")]);
        // 8.x closes at the first `}`; the rest of the template is text, and
        // its escapes decode with it (`\}` → `}`).
        assert_eq!(
            parts(b"${a\\}b}", eight()),
            vec![scalar(b"a\\"), text(b"b}")]
        );
    }

    /// An unterminated `${…}` is C's error, not a name that runs to end of
    /// input. The 9.x nesting rule also *widens* what counts as unterminated.
    #[test]
    fn unterminated_braced_var_is_a_parse_error() {
        let err = WordPart::ParseError(MISSING_CLOSE_BRACE_FOR_VAR);
        for cfg in [nine(), eight()] {
            assert_eq!(parts(b"${abc", cfg), vec![err.clone()]);
        }
        assert_eq!(parts(b"${a{b}", nine()), vec![err.clone()]);
        assert_eq!(parts(b"${a{b}", eight()), vec![scalar(b"a{b")]);
    }

    /// Tcl 9 rejects raw `{`, `"`, `(`, `}` written in an
    /// array index; Tcl 8 passes them through. The mask applies to *source*
    /// bytes only — an escape or a substitution result is legal on both.
    #[test]
    fn array_index_source_mask_follows_the_release() {
        assert_eq!(
            parts(b"$arr({k})", nine()),
            vec![WordPart::ParseError(INVALID_CHARACTER_IN_ARRAY_INDEX)]
        );
        assert_eq!(
            parts(b"$arr({k})", eight()),
            vec![WordPart::Variable(VarRef {
                name: b"arr",
                index: Some(vec![text(b"{k}")]),
            })]
        );
        for src in [&b"$a(\\{k\\})"[..], b"$a(${k})", b"$a([format \\{])"] {
            assert!(
                !parts(src, nine())
                    .iter()
                    .any(|p| matches!(p, WordPart::ParseError(_))),
                "Tcl 9 accepts escaped/substituted index source: {src:?}"
            );
        }
    }

    /// The three unterminated forms C names, with its exact messages. The
    /// parts scanned *before* the failure are kept: `subst {[side][b}` runs
    /// `side` and then reports `missing close-bracket` on both oracles.
    #[test]
    fn unterminated_constructs_carry_c_tcls_exact_message() {
        assert_eq!(
            parts(b"x[b", nine()),
            vec![text(b"x"), WordPart::ParseError(MISSING_CLOSE_BRACKET)]
        );
        assert_eq!(
            parts(b"[side][b", nine()),
            vec![
                WordPart::Command(b"side"),
                WordPart::ParseError(MISSING_CLOSE_BRACKET)
            ]
        );
        assert_eq!(
            parts(b"$arr(", nine()),
            vec![WordPart::ParseError(MISSING_PAREN)]
        );
        // A substituted `[…]` is a script, so C recurses into it rather than
        // hunting for the `]`: an error inside an unterminated bracket is what
        // surfaces. `subst [format {[set y $%sa%sb]} "{" "{"]` reports
        // `missing close-brace for variable name` on both oracles.
        assert_eq!(
            parts(b"[set y ${a{b]", nine()),
            vec![WordPart::ParseError(MISSING_CLOSE_BRACE_FOR_VAR)]
        );
        assert_eq!(MISSING_QUOTE, "missing \"");
        assert_eq!(MISSING_CLOSE_BRACE, "missing close-brace");
    }

    /// The `]` search is brace-, quote- and comment-aware, because the
    /// substituted text is a *script*. Each of the three private copies this
    /// module replaced got at least one of these wrong.
    #[test]
    fn the_bracket_search_respects_braces_quotes_and_comments() {
        assert_eq!(
            parts(b"[list {a]b}]", nine()),
            vec![WordPart::Command(b"list {a]b}")]
        );
        assert_eq!(
            parts(b"[list \"a]b\"]", nine()),
            vec![WordPart::Command(b"list \"a]b\"")]
        );
        assert_eq!(
            parts(b"[list a\n# ]\nb]", nine()),
            vec![WordPart::Command(b"list a\n# ]\nb")]
        );
        // Nesting and `\]` still work.
        assert_eq!(
            parts(b"[a [b] c]", nine()),
            vec![WordPart::Command(b"a [b] c")]
        );
        assert_eq!(parts(b"[a\\]b]", nine()), vec![WordPart::Command(b"a\\]b")]);
    }

    /// A literal run decodes under the emulated release's escape grammar:
    /// TIP 388 capped `\x` at two hex digits from 8.6 and added
    /// `\U`, so `\x4142` is `B` under 8.5 and `A42` from 8.6.
    #[test]
    fn literal_runs_decode_under_the_releases_escape_grammar() {
        let with = |escapes| LexerConfig { escapes, ..nine() };
        for (escapes, hex, wide) in [
            (EscapeSyntax::Tcl84, &b"B"[..], &b"U0001F600"[..]),
            (EscapeSyntax::Tcl86, b"A42", "\u{FFFD}".as_bytes()),
            (EscapeSyntax::Tcl90, b"A42", "\u{1F600}".as_bytes()),
        ] {
            assert_eq!(parts(b"\\x4142", with(escapes)), vec![text(hex)]);
            assert_eq!(parts(b"\\U0001F600", with(escapes)), vec![text(wide)]);
        }
    }

    /// Each substitution kind switches independently — `subst`'s `-no*`
    /// options. With backslashes off a run borrows through undecoded.
    #[test]
    fn each_substitution_kind_switches_independently() {
        let no_vars = SubstFlags {
            vars: false,
            ..SubstFlags::default()
        };
        assert_eq!(
            decompose(b"$x\\t", no_vars, nine()),
            WordBody::Parts(vec![text(b"$x\t")])
        );
        let no_bs = SubstFlags {
            backslashes: false,
            ..SubstFlags::default()
        };
        assert_eq!(
            decompose(b"a\\tb$x", no_bs, nine()),
            WordBody::Parts(vec![text(b"a\\tb"), scalar(b"x")])
        );
    }

    #[test]
    fn subst_flags_apply_to_the_template_outside_array_indices() {
        let flags = SubstFlags {
            cmds: false,
            backslashes: false,
            ..SubstFlags::default()
        };
        let source = br"[b] \n $a([b])$a(\x6b)$a($i)";
        assert_eq!(
            decompose(source, flags, nine()),
            WordBody::Parts(vec![
                text(br"[b] \n "),
                WordPart::Variable(VarRef {
                    name: b"a",
                    index: Some(vec![WordPart::Command(b"b")]),
                }),
                WordPart::Variable(VarRef {
                    name: b"a",
                    index: Some(vec![text(b"k")]),
                }),
                WordPart::Variable(VarRef {
                    name: b"a",
                    index: Some(vec![scalar(b"i")]),
                }),
            ])
        );

        let no_vars = SubstFlags {
            vars: false,
            ..SubstFlags::default()
        };
        assert_eq!(
            decompose(b"$a($i)", no_vars, nine()),
            WordBody::Literal(b"$a($i)")
        );
        assert_eq!(
            decompose(b"$a([b])", no_vars, nine()),
            WordBody::Parts(vec![text(b"$a("), WordPart::Command(b"b"), text(b")")])
        );
    }

    #[test]
    fn restricted_subst_flags_preserve_escaped_index_markers_and_errors() {
        let flags = SubstFlags {
            cmds: false,
            backslashes: false,
            ..SubstFlags::default()
        };
        for config in [eight(), nine()] {
            assert_eq!(
                decompose(br"$a(\[b\])$a(\$b)$a(k\))", flags, config),
                WordBody::Parts(vec![
                    WordPart::Variable(VarRef {
                        name: b"a",
                        index: Some(vec![text(b"[b]")]),
                    }),
                    WordPart::Variable(VarRef {
                        name: b"a",
                        index: Some(vec![text(b"$b")]),
                    }),
                    WordPart::Variable(VarRef {
                        name: b"a",
                        index: Some(vec![text(b"k)")]),
                    }),
                ])
            );
            assert_eq!(
                decompose(b"$a([b)", flags, config),
                WordBody::Parts(vec![WordPart::ParseError(MISSING_CLOSE_BRACKET)])
            );
            assert_eq!(
                decompose(br"$a(k\)", flags, config),
                WordBody::Parts(vec![WordPart::ParseError(MISSING_PAREN)])
            );
        }
    }

    /// The compiled-word flavour (`tcl-vm`'s `PUSH` operands): the compiler
    /// has already inlined or normalised every real variable reference, so a
    /// surviving bare `$` is data while `${…}` and `[…]` still substitute.
    #[test]
    fn compiled_word_flags_keep_a_bare_dollar_literal() {
        assert_eq!(
            decompose(b"x$y", SubstFlags::compiled_word(), nine()),
            WordBody::Literal(b"x$y")
        );
        assert_eq!(
            decompose(b"x${y}", SubstFlags::compiled_word(), nine()),
            WordBody::Parts(vec![text(b"x"), scalar(b"y")])
        );
        // …and the escapes of that literal run are still decoded:
        // `string length "x\$y"` is 3, not 4.
        assert_eq!(
            decompose(b"x\\$y", SubstFlags::compiled_word(), nine()),
            WordBody::Parts(vec![text(b"x$y")])
        );
    }

    /// The extents [`decompose_spanned`] reports are the raw source runs:
    /// a decoded text run keeps its undecoded width, a reference covers its
    /// closer, and a parse error runs to the end of the source (where C
    /// stopped). Nested index components carry no extents of their own.
    #[test]
    fn spanned_parts_carry_their_raw_extents() {
        let src = b"a\\tb${x}[c]$arr($i)\\$z";
        let spanned = decompose_spanned(src, SubstFlags::default(), nine());
        let extents: Vec<(usize, usize)> = spanned.iter().map(|p| (p.start, p.end)).collect();
        assert_eq!(extents, vec![(0, 4), (4, 8), (8, 11), (11, 19), (19, 22)]);
        assert_eq!(&src[4..8], b"${x}");
        assert_eq!(&src[8..11], b"[c]");
        assert_eq!(&src[11..19], b"$arr($i)");
        assert_eq!(spanned[0].part, text(b"a\tb"));
        assert_eq!(spanned[4].part, text(b"$z"));
        // Every extent tiles the source without gaps.
        assert!(spanned.windows(2).all(|w| w[0].end == w[1].start));

        let stopped = decompose_spanned(b"x[side][b", SubstFlags::default(), nine());
        assert_eq!(
            stopped.last().map(|p| (p.part.clone(), p.start, p.end)),
            Some((WordPart::ParseError(MISSING_CLOSE_BRACKET), 7, 9))
        );
        // The literal fast path is one borrowed run over the whole source.
        assert_eq!(
            decompose_spanned(b"plain", SubstFlags::default(), nine()),
            vec![SpannedPart {
                part: text(b"plain"),
                start: 0,
                end: 5,
            }]
        );
    }

    #[test]
    fn quoted_word_close_reports_missing_quote() {
        assert_eq!(
            quoted_word_close("\"abc\" rest", 0, LexerConfig::default()),
            Ok(4)
        );
        assert_eq!(
            quoted_word_close("\"abc", 0, LexerConfig::default()),
            Err(MISSING_QUOTE)
        );
        // A `"` inside a complete `[…]` of the word does not close it.
        assert_eq!(
            quoted_word_close("\"a[foo \"b\"]c\"", 0, LexerConfig::default()),
            Ok(12)
        );
    }

    /// A fault's term is the innermost construct that failed, which tclsh
    /// 8.6.18, 9.0.5 and 9.1.0 quote a failing command through: `set y ${abc`
    /// as `set y ${`, `set y [a [b] [c` as `set y [a [b] [`.
    #[test]
    fn a_fault_carries_the_innermost_construct_as_its_term() {
        let config = LexerConfig::default();
        let flags = SubstFlags::default();
        for (src, at, message, term) in [
            (&b"${abc"[..], 0, MISSING_CLOSE_BRACE_FOR_VAR, 1),
            (b"$a(b", 0, MISSING_PAREN, 2),
            (b"$a([foo)", 0, MISSING_CLOSE_BRACKET, 3),
            (b"[list \"abc", 0, MISSING_QUOTE, 6),
            (b"[list {abc", 0, MISSING_CLOSE_BRACE, 6),
            (b"[a [b] [c", 0, MISSING_CLOSE_BRACKET, 7),
            (b"[a [b [c", 0, MISSING_CLOSE_BRACKET, 6),
            (b"x[list \"a[b\"]", 1, MISSING_QUOTE, 7),
            (b"x[list ${ab]", 1, MISSING_CLOSE_BRACE_FOR_VAR, 8),
        ] {
            assert_eq!(
                parse_fault_at(src, at, flags, config),
                Some(ParseFault { message, term }),
                "{:?}",
                String::from_utf8_lossy(src)
            );
        }
        assert_eq!(parse_fault_at(b"[list a]", 0, flags, config), None);
        assert_eq!(parse_fault_at(b"plain", 0, flags, config), None);
    }

    #[test]
    fn tcl84_bare_variable_names_use_the_decoded_low_byte() {
        let legacy = LexerConfig::for_dialect("tcl8.4");
        let modern = LexerConfig::for_dialect("tcl8.5");
        for (source, old, new) in [
            ("$متغير", Some("م"), None),
            ("$Ł!", Some("Ł"), None),
            ("$a‰!", Some("a‰"), Some("a")),
            ("$a𐁁", Some("a"), Some("a")),
            ("$aĺ::b", Some("a"), Some("a")),
            ("$::م:::x", Some("::م:::x"), Some("::")),
        ] {
            let name = |config| {
                scan_var_ref(source.as_bytes(), 0, config)
                    .unwrap()
                    .map(|word| std::str::from_utf8(word.name).unwrap())
            };
            assert_eq!(name(legacy), old, "{source}");
            assert_eq!(name(modern), new, "{source}");
        }
    }

    #[test]
    fn raw_indices_keep_the_source_of_each_index() {
        let config = LexerConfig::default();
        let parts =
            decompose_spanned_raw_indices(b"x$a($b([c])\\n)y", SubstFlags::default(), config);
        assert_eq!(parts.len(), 3);
        assert_eq!(
            parts[1],
            SpannedPart {
                part: WordPart::Variable(VarRef {
                    name: b"a",
                    index: Some(vec![text(b"$b([c])\\n")]),
                }),
                start: 1,
                end: 14,
            }
        );
    }

    #[test]
    fn scan_var_ref_leaves_the_index_raw() {
        let cfg = nine();
        let got = scan_var_ref(b"$arr($i)x", 0, cfg).unwrap().unwrap();
        assert_eq!(got.name, b"arr");
        assert_eq!(got.index, Some(&b"$i"[..]));
        assert_eq!(got.next, 8);
        // Colon runs belong to the name (`namespace` separators).
        let got = scan_var_ref(b"$a:::b rest", 0, cfg).unwrap().unwrap();
        assert_eq!(got.name, b"a:::b");
        assert_eq!(got.next, 6);
        // Not a reference at all.
        assert_eq!(scan_var_ref(b"$ x", 0, cfg), Ok(None));
        // A trailing `$` has no name behind it, so it is data, not an error.
        assert_eq!(scan_var_ref(b"a$", 1, cfg), Ok(None));
    }

    /// The index parse recurses once per
    /// `$name(index)` level, reachable from ordinary `subst` with no special
    /// syntax. The same construct overflowed a 256 KiB native stack between
    /// depth 100-150. Past `MAX_INDEX_DEPTH` the index is kept as literal
    /// text; the assertion is that the scan returns at all.
    #[test]
    fn deeply_nested_array_index_survives() {
        const DEPTH: usize = 5000;
        let mut src = String::from("$a0");
        for i in 0..DEPTH {
            src.push('(');
            write!(src, "$a{}", i + 1).expect("writing to a String cannot fail");
        }
        src.push('1');
        for _ in 0..DEPTH {
            src.push(')');
        }
        let _ = decompose(src.as_bytes(), SubstFlags::default(), nine());
    }

    /// …while realistic nesting is still scanned in full: the `)` search steps
    /// over a nested `$name(…)`'s own parens, so each level closes on its own
    /// (`set c(1) inner; set b(inner) mid; set a(mid) outer; set x $a($b($c(1)))`
    /// yields `outer` under `tclsh9.0`).
    #[test]
    fn moderate_nesting_is_scanned_in_full() {
        assert_eq!(
            parts(b"$a($b($c(1)))", nine()),
            vec![WordPart::Variable(VarRef {
                name: b"a",
                index: Some(vec![WordPart::Variable(VarRef {
                    name: b"b",
                    index: Some(vec![WordPart::Variable(VarRef {
                        name: b"c",
                        index: Some(vec![text(b"1")]),
                    })]),
                })]),
            })]
        );
    }

    #[test]
    fn oracle_sheet_is_recorded() {
        let () = ORACLE_SHEET;
    }
}
