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

//! Position-aware lexer for Tcl, iRules, and related dialects.
//!
//! Currently exported:
//!
//! - [`backslash_subst`] — Tcl backslash escape processing.
//! - [`Token`], [`TokenType`], [`SourcePosition`] — token data types.
//!   `Token` carries only a [`Span`]; text and positions are resolved
//!   through a [`SourceMap`].
//! - [`Span`], [`LineIndex`], [`SourceMap`] — the span-threaded
//!   source-mapping layer. Every positional entity holds a bare
//!   [`Span`] and asks a [`SourceMap`] for text or positions on
//!   demand.
//! - [`word_closer_offset`], [`word_end_position`],
//!   [`word_append_offset`], [`word_span`] — source-aware
//!   authoritative closer accessors for delimited word tokens, derived
//!   from the lexer's content geometry (correct for empty `{}` / `[]` /
//!   `""` and backslash-bearing quoted words).  [`word_span`] is the one
//!   a caller anchoring a diagnostic or slicing a word's raw text wants:
//!   it returns the whole written word, closing delimiter included, where
//!   [`Token::span`] alone stops at the end of the word's *content*.
//! - [`close_quote_offset`] — the same closer question for a `"…"` word
//!   answered from a bare byte offset, for callers holding source and an
//!   offset rather than a token (it skips `\`-escapes and whole `[…]`
//!   command substitutions).
//! - [`command_substitution_end`] — byte offset just past a complete `[…]`
//!   command substitution, including Tcl's nested-script/comment rules.
//! - [`word_closer_offset_at`], [`word_span_at`] — the same closer
//!   question for **any** delimited word (`${name}` included) answered
//!   from the word's own [`Span`], for callers that kept a span but not
//!   the [`Token`] it came from.
//! - [`group_commands`], [`CommandSpan`], [`WordSpan`], [`WordKind`] —
//!   the one owner of command and word boundaries: a token-stream grouper
//!   both `tcl-compiler` and `runtime/rust` fold onto, reporting spans and
//!   token indices only.  See [`script`].
//! - [`Lexer`], [`LexerConfig`], [`LexError`] — the lexer itself.
//!   Handles EOF, SEP, EOL, COMMENT, and plain ESC tokens; every other
//!   construct is surfaced as a `SyntaxError` (in strict-quoting mode)
//!   or a warning.

#![deny(missing_docs)]

mod completeness;
mod expr_lexer;
#[cfg(feature = "html")]
mod highlight;
mod lexer;
mod line_index;
pub mod parse_cut;
mod ranges;
pub mod script;
mod source_map;
mod span;
mod structural_index;
mod substitution;
mod tokens;
pub mod word_parts;

pub use completeness::{script_is_complete, script_is_complete_in, stdin_chunk_ends};
pub use expr_lexer::{
    ExprLexError, ExprToken, ExprTokenType, math_functions as expr_math_functions, tokenise_expr,
    tokenise_expr_checked, tokenise_expr_checked_for_profile, tokenise_expr_checked_with_grammar,
    tokenise_expr_diagnosed_for_profile, tokenise_expr_for_profile,
};
#[cfg(feature = "html")]
pub use highlight::{
    HlRange, highlight_ranges, highlight_ranges_with_config, highlight_tcl,
    highlight_tcl_with_config,
};
pub use lexer::{LeadingBom, LexError, LexWarning, Lexer, LexerConfig, UTF8_BOM};
pub use line_index::{LineIndex, normalise_lone_cr};
pub use parse_cut::{
    EXTRA_AFTER_CLOSE_QUOTE, FaultySplit, ParseCut, first_parse_cut, first_parse_cut_in,
    parse_cuts_in, split_at_fault,
};
pub use ranges::{
    ArrayIndexEnd, ArrayIndexScan, ArrayIndexSubstitution, BracedVarEnd,
    INVALID_CHARACTER_IN_ARRAY_INDEX, MISSING_CLOSE_BRACE_FOR_VAR, VarRefExtent, VarRefFault,
    bare_var_name_end, braced_var_name_end, close_quote_offset, command_substitution_end,
    scan_array_index_observed, scan_array_index_substitutions, var_ref_extent, whole_var_ref,
    word_append_offset, word_closer_offset, word_closer_offset_at, word_closer_offset_in,
    word_end_position, word_span, word_span_at, word_span_in,
};
pub use script::{CommandSpan, WordKind, WordSpan, group_commands};
pub use source_map::SourceMap;
pub use span::Span;
pub use structural_index::{
    BraceIndex, BracketIndex, ExprParenIndex, ParenBalance, command_boundaries, reparse_window,
};
pub use substitution::decode_escape_bytes;
pub use substitution::{
    EscapeSegment, backslash_continuation_end, backslash_escape_end, backslash_escape_end_in,
    backslash_subst, backslash_subst_in, split_backslash_escapes, split_backslash_escapes_in,
};
// Re-exported from the foundational dialect crate so existing
// `tcl_lexer::BracedVarStyle` imports keep working — the enum moved down to
// `tcl-dialect` (dialect-profile-model.md §3) where the `DialectProfile`
// grammar axis shares it.
pub use tcl_dialect::{ArrayIndexSyntax, BraceLineContinuation, BracedVarStyle, EscapeSyntax};
pub use tokens::{ByteCol, SourcePosition, Token, TokenType, Utf16Col, Utf16Position};
// The word-component decomposer's model, re-exported flat so a consumer that
// already imports `tcl_lexer::{braced_var_name_end, scan_array_index_observed}` gets its
// neighbour the same way.  The module itself stays public for the constants
// and the doc entry point.
pub use word_parts::{
    EXTRA_AFTER_CLOSE_BRACE, MISSING_CLOSE_BRACE, MISSING_CLOSE_BRACKET, MISSING_PAREN,
    MISSING_QUOTE, ParseFault, RawVarRef, SpannedPart, SubstFlags, VarRef, WordBody, WordPart,
    command_subst_close, decompose, decompose_spanned, parse_fault_at, quoted_word_close,
    scan_var_ref,
};

/// Return the physical line numbers whose first non-horizontal-whitespace
/// character is a Tcl comment token.
///
/// The lexer is the authority for whether `#` starts a comment: it is only a
/// comment at command position, and never while a braced, quoted, or bracketed
/// word is open. Inline command-position comments after a semicolon are not
/// returned because they do not occupy a comment line by themselves.
#[must_use]
pub fn comment_line_starts(source: &str, config: LexerConfig) -> Vec<u32> {
    let line_index = LineIndex::new(source);
    let Ok(tokens) = Lexer::with_config(source, config).tokenise_all() else {
        return Vec::new();
    };
    tokens
        .into_iter()
        .filter(|token| token.kind == TokenType::Comment)
        .filter_map(|token| {
            let start = usize::try_from(token.span.start()).ok()?;
            let line_start = source[..start].rfind('\n').map_or(0, |offset| offset + 1);
            source[line_start..start]
                .bytes()
                .all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | 0x0b | 0x0c))
                .then(|| line_index.line_at(token.span.start()))
        })
        .collect()
}

/// Crate version string.
///
/// ```
/// assert!(!tcl_lexer::VERSION.is_empty());
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
