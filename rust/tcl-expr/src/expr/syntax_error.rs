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

//! Why an `expr` body does not parse, in C Tcl's own words.
//!
//! [`parse_expr`](super::parser::parse_expr) deliberately collapses every
//! failure into [`ExprNode::Raw`](super::ast::ExprNode::Raw) so the analysis and
//! LSP pipelines never crash on malformed input. That resilience costs the
//! *reason*, which a runtime evaluator needs: C Tcl's `Tcl_ExprObj` raises a
//! syntax error naming the failure mode, quoting the expression around the
//! offending position, and setting a `TCL PARSE EXPR …` error code.
//!
//! This module recovers the reason with a second, diagnosis-only pass over the
//! same token stream — `parse_expr`'s contract is untouched. The pass mirrors
//! `ParseExpr` in `tclCompExpr.c` (Tcl 9.0.4): C classifies each lexeme, then
//! checks it against the operator/operand alternation it is in, and the first
//! check that trips names the error. [`ExprSyntaxError::message`] reproduces
//! `ParseExpr`'s `error:` label (`tclCompExpr.c:1397-1471`) byte for byte,
//! including the 25-byte elision window and the `_@_` insert mark.
//!
//! The expected strings are pinned by C's own suite: `tests/parseExpr.test`
//! cases `parseExpr-21.1` … `parseExpr-21.31`.

use tcl_dialect::{DialectProfile, TclVersion};
use tcl_lexer::{ExprLexicalFailureKind, ExprToken, ExprTokenType};

/// C's `limit` (`tclCompExpr.c:615`): the longest substring of the expression
/// any part of the message quotes before eliding with `...`.
const LIMIT: usize = 25;

/// C's `mark` (`tclCompExpr.c:607`): dropped into the quoted expression to
/// pinpoint a position that has no offending text of its own.
const MARK: &str = "_@_";

/// C's radix hint for a bareword that looks like a botched numeric literal
/// (`tclCompExpr.c:779-809`): the message stays `invalid bareword`, but the
/// postscript gains a parenthesised guess and the error code becomes
/// `BADNUMBER` with a radix subcode.
///
/// C has arms for `b` and `o` and a `default` that fires only when the second
/// character is a digit (legacy leading-zero octal). There is deliberately **no
/// `x` arm**, so a bad hex numeral such as `0xg` keeps the plain `BAREWORD`
/// code and gets no hint. C's `switch` is over bytes, so the arms are the
/// lowercase letters alone: `0O8` and `0B2` are numerals the *lexer* accepts
/// but the hint does not recognise, and they keep `BAREWORD` too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumberHint {
    /// `0b…` with a non-binary digit.
    Binary,
    /// `0o…` with a non-octal digit, or a leading-zero numeral with one.
    Octal,
}

impl NumberHint {
    /// C's parenthesised postscript suffix, leading space included.
    fn postscript_suffix(self) -> &'static str {
        match self {
            Self::Binary => " (invalid binary number?)",
            Self::Octal => " (invalid octal number?)",
        }
    }

    /// The `subErrCode` word C pairs with `BADNUMBER`.
    fn sub_code(self) -> &'static str {
        match self {
            Self::Binary => "BINARY",
            Self::Octal => "OCTAL",
        }
    }

    /// C's test at `tclCompExpr.c:779-787`: only for a word starting `0`, and
    /// only when `TclParseNumber` stopped *at a digit* or after consuming just
    /// the leading `0` — i.e. the digits, not the prefix letter, are what went
    /// wrong. `syntax` decides where the parse stops, so the hint follows the
    /// release (`0o8` earns one from 8.5, where `0o` exists at all).
    fn for_word(word: &str, syntax: tcl_numeric::number::NumberSyntax) -> Option<Self> {
        let b = word.as_bytes();
        if b.first() != Some(&b'0') || b.len() < 2 {
            return None;
        }
        let stop =
            tcl_numeric::number::parse(word, tcl_numeric::number::ParseFlags::for_syntax(syntax))
                .map_or(0, |p| p.end);
        let stopped_at_digit = b.get(stop).is_some_and(u8::is_ascii_digit);
        if !stopped_at_digit && stop != 1 {
            return None;
        }
        match b[1] {
            b'b' => Some(Self::Binary),
            b'o' => Some(Self::Octal),
            c if c.is_ascii_digit() => Some(Self::Octal),
            _ => None,
        }
    }
}

/// A `ParseExpr` failure mode, with the message and `-errorcode` detail word C
/// pairs with it.
///
/// Only the modes this crate's lexer and token stream can actually reach are
/// modelled; the number-specific `BADNUMBER` / `NOMEM` codes and the
/// `Tcl_ParseCommand`-owned quoting failures (`missing "`, `missing
/// close-brace`) are raised before or below this layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExprSyntaxErrorKind {
    /// `tclCompExpr.c:1135` — nothing but whitespace.
    EmptyExpression,
    /// `tclCompExpr.c:707` — a byte that begins no lexeme.
    InvalidCharacter,
    /// `tclCompExpr.c:766` — a word that is neither operator, boolean, nor
    /// function call. Carries a postscript listing the spellings C suggests.
    InvalidBareword,
    /// `tclCompExpr.c:854`/`1054` — two operands, or an operand then a unary
    /// operator, with no operator between them.
    MissingOperator,
    /// `tclCompExpr.c:1151` — an operator with nothing to its right.
    MissingOperand,
    /// `tclCompExpr.c:1237` — a `?` whose right operand is not a `:` arm.
    MissingTernaryColon,
    /// `tclCompExpr.c:1250` — a `:` with no `?` before it.
    UnexpectedColon,
    /// `tclCompExpr.c:1229` — a `(` that is never closed.
    UnbalancedOpenParen,
    /// `tclCompExpr.c:1316` — a `)` that closes nothing.
    UnbalancedCloseParen,
    /// `tclCompExpr.c:1116` — `()` outside a function's argument list.
    EmptySubexpression,
    /// `tclCompExpr.c:1130`/`1144` — a hole in a function's argument list.
    MissingFunctionArgument,
    /// `tclCompExpr.c:1327` — a `,` outside a function's argument list.
    UnexpectedComma,
}

impl ExprSyntaxErrorKind {
    /// The `-errorcode` detail word C pairs with this mode — the fourth element
    /// of `TCL PARSE EXPR <detail>`.
    const fn detail(self) -> &'static str {
        match self {
            Self::EmptyExpression | Self::EmptySubexpression => "EMPTY",
            Self::InvalidCharacter => "BADCHAR",
            Self::InvalidBareword => "BAREWORD",
            Self::MissingOperator
            | Self::MissingOperand
            | Self::MissingTernaryColon
            | Self::MissingFunctionArgument => "MISSING",
            Self::UnbalancedOpenParen | Self::UnbalancedCloseParen => "UNBALANCED",
            Self::UnexpectedColon | Self::UnexpectedComma => "SURPRISE",
        }
    }

    /// Whether C inserts [`MARK`] at the failure position for this mode.
    const fn marks_position(self) -> bool {
        matches!(
            self,
            Self::MissingOperator
                | Self::MissingOperand
                | Self::MissingTernaryColon
                | Self::EmptySubexpression
                | Self::MissingFunctionArgument
        )
    }
}

/// A diagnosed `expr` syntax error, positioned as C positions it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprSyntaxError {
    kind: ExprSyntaxErrorKind,
    /// C's `start` at the `error:` label: the byte offset the failure is
    /// reported at.
    at: usize,
    /// The source position the editor should highlight.
    highlight: usize,
    /// C's `scanned`: how many bytes of the offending lexeme the message quotes
    /// before the mark. Zero for every marked mode, as C sets it.
    scanned: usize,
    /// The offending text, for the two modes whose message names it.
    word: Vec<u8>,
    /// A botched-numeral hint, when the bareword looks like one — see
    /// [`NumberHint`].
    number_hint: Option<NumberHint>,
}

impl ExprSyntaxError {
    /// Diagnose from a compatibility dialect-name boundary.
    ///
    /// Always returns an error: call it only for a source
    /// [`parse_expr`](super::parser::parse_expr) rejected, and pass the same
    /// dialect it was given so the two agree on which words are operators.
    /// Typed callers use [`Self::diagnose_for_profile`].
    #[must_use]
    pub fn diagnose(source: &str, dialect: Option<&str>) -> Self {
        Self::diagnose_for_profile(
            source,
            dialect
                .map(|name| DialectProfile::find(name).unwrap_or_else(DialectProfile::plain_tcl)),
        )
    }

    /// Diagnose under an already-resolved dialect profile.
    #[must_use]
    pub fn diagnose_for_profile(source: &str, profile: Option<&DialectProfile>) -> Self {
        // The profile handed in is the resolution (see `parse_expr_for_profile`).
        let resolved = profile.unwrap_or_else(|| DialectProfile::plain_tcl());
        let (raw, has_unknown) = tcl_lexer::tokenise_expr_checked_for_profile(source, resolved);
        let lexical = has_unknown
            .then(|| Self::first_invalid_character(source, &raw))
            .flatten();
        Self::diagnose_tokens(
            source.as_bytes(),
            raw,
            lexical,
            super::parser::numbers_for(profile, resolved),
            resolved.expr_grammar_base,
        )
        .unwrap_or_else(|| Self::missing_operand_at_end(source.as_bytes()))
    }

    /// The first fault of a malformed literal expression: what is wrong and the
    /// byte range of the offending token. `None` when `source` parses.
    #[must_use]
    pub fn first_fault(
        source: &str,
        context: &super::parser::ExprParseContext,
    ) -> Option<(String, std::ops::Range<usize>)> {
        if !matches!(
            super::parser::parse_expr_with_syntax_context(source, context),
            super::ast::ExprNode::Raw { .. }
        ) {
            return None;
        }
        let bytes = source.as_bytes();
        let (raw, failures) = tcl_lexer::tokenise_expr_bytes_with_failures(
            bytes,
            &context.lexer_grammar,
            context.expr_grammar_base,
            context.f5_word_grammar,
        );
        if let Some(failure) = failures.first() {
            let start = failure.at;
            let end = start + source.get(start..)?.chars().next()?.len_utf8();
            let message = match failure.kind {
                ExprLexicalFailureKind::InvalidCharacter
                | ExprLexicalFailureKind::MissingVariableName => Self::naming(
                    ExprSyntaxErrorKind::InvalidCharacter,
                    start,
                    &source[start..end],
                )
                .simple_message(),
                ExprLexicalFailureKind::Variable(message) => message.to_owned(),
                ExprLexicalFailureKind::MissingBracket => "missing close-bracket".to_owned(),
                ExprLexicalFailureKind::MissingQuote => "missing close-quote".to_owned(),
                ExprLexicalFailureKind::MissingBrace => "missing close-brace".to_owned(),
            };
            return Some((message, start..end));
        }
        let extents: Vec<_> = raw
            .iter()
            .filter(|token| !token.kind.is_skipped())
            .map(|token| token.start as usize..token.end as usize + 1)
            .collect();
        let error = Self::diagnose_tokens(
            bytes,
            raw,
            None,
            context.lexer_grammar.numbers,
            context.expr_grammar_base,
        )?;
        let range = extents
            .into_iter()
            .find(|extent| extent.start == error.highlight)
            .unwrap_or(error.highlight..error.highlight);
        let message = error.simple_message();
        Some((message.trim_end_matches(" at _@_").to_owned(), range))
    }

    /// Our parser also rejects sources the scan finds well formed, when a later
    /// stage such as nesting depth gives up. C reports every truncated
    /// expression this way.
    fn missing_operand_at_end(source: &[u8]) -> Self {
        Self::at(ExprSyntaxErrorKind::MissingOperand, source.len(), 0)
    }

    /// Diagnose using independently retained lexical and expression grammar axes.
    #[must_use]
    pub fn diagnose_with_expression_grammar(
        source: &str,
        grammar: &tcl_dialect::LexerGrammar,
        expr_grammar_base: Option<TclVersion>,
        f5_word_grammar: Option<&'static tcl_dialect::model::ExprGrammar>,
    ) -> Self {
        let (raw, has_unknown) = tcl_lexer::tokenise_expr_checked_with_expression_grammar(
            source,
            grammar,
            expr_grammar_base,
            f5_word_grammar,
        );
        let lexical = has_unknown
            .then(|| Self::first_invalid_character(source, &raw))
            .flatten();
        Self::diagnose_tokens(
            source.as_bytes(),
            raw,
            lexical,
            grammar.numbers,
            expr_grammar_base,
        )
        .unwrap_or_else(|| Self::missing_operand_at_end(source.as_bytes()))
    }

    /// The simple message plus C's quoted context (and postscript, where C adds
    /// one) — `Tcl_SetObjResult`'s value at `ParseExpr`'s `error:` label.
    #[must_use]
    pub fn message(&self, source: &str) -> String {
        let mut out = self.simple_message();
        out.push_str(&self.quoted_context(source));
        if let Some(post) = self.postscript() {
            out.push_str(";\n");
            out.push_str(&post);
        }
        out
    }

    /// Exact native result bytes, including opaque source excerpts.
    #[must_use]
    pub fn message_bytes(&self, source: &[u8]) -> Vec<u8> {
        let mut out = match self.kind {
            ExprSyntaxErrorKind::InvalidCharacter => {
                let mut out = b"invalid character \"".to_vec();
                out.extend_from_slice(nul_terminated(&self.word));
                out.push(b'"');
                out
            }
            ExprSyntaxErrorKind::InvalidBareword => {
                let mut out = b"invalid bareword \"".to_vec();
                append_elided(&mut out, &self.word);
                out.push(b'"');
                out
            }
            _ => self.simple_message().into_bytes(),
        };
        out.extend_from_slice(&self.quoted_context_bytes(source));
        if self.kind == ExprSyntaxErrorKind::InvalidBareword {
            out.extend_from_slice(b";\nshould be \"$");
            append_elided(&mut out, &self.word);
            out.extend_from_slice(b"\" or \"{");
            append_elided(&mut out, &self.word);
            out.extend_from_slice(b"}\" or \"");
            append_elided(&mut out, &self.word);
            out.extend_from_slice(b"(...)\" or ...");
            if let Some(hint) = self.number_hint {
                out.extend_from_slice(hint.postscript_suffix().as_bytes());
            }
        }
        out
    }

    fn quoted_context_bytes(&self, source: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let at = self.at.min(source.len());
        let scanned = self.scanned.min(source.len() - at);
        out.extend_from_slice(b"\nin expression \"");
        if at < LIMIT {
            out.extend_from_slice(nul_terminated(&source[..at]));
        } else {
            out.extend_from_slice(b"...");
            out.extend_from_slice(nul_terminated(&source[at + 3 - LIMIT..at]));
        }
        append_elided(&mut out, &source[at..at + scanned]);
        if self.kind.marks_position() {
            out.extend_from_slice(MARK.as_bytes());
        }
        append_elided(&mut out, &source[at + scanned..]);
        out.push(b'"');
        out
    }

    pub(super) fn lexical_context(source: &[u8], at: usize) -> Vec<u8> {
        Self::at(ExprSyntaxErrorKind::UnbalancedOpenParen, at, 1).quoted_context_bytes(source)
    }

    pub(super) fn lexical_character(source: &[u8], at: usize) -> Option<Self> {
        let mut error = Self::at(ExprSyntaxErrorKind::InvalidCharacter, at, 1);
        error.word = vec![*source.get(at)?];
        Some(error)
    }

    /// Diagnose original byte source with the same token and syntax owners.
    #[must_use]
    pub fn diagnose_bytes_with_expression_grammar(
        source: &[u8],
        grammar: &tcl_dialect::LexerGrammar,
        expr_grammar_base: Option<TclVersion>,
        f5_word_grammar: Option<&'static tcl_dialect::model::ExprGrammar>,
    ) -> Self {
        let (raw, unknown) = tcl_lexer::tokenise_expr_bytes_checked_with_expression_grammar(
            source,
            grammar,
            expr_grammar_base,
            f5_word_grammar,
        );
        let lexical = unknown
            .then(|| {
                (0..source.len())
                    .find(|offset| {
                        !raw.iter().any(|token| {
                            (token.start as usize..=token.end as usize).contains(offset)
                        })
                    })
                    .and_then(|at| Self::lexical_character(source, at))
            })
            .flatten();
        Self::diagnose_tokens(source, raw, lexical, grammar.numbers, expr_grammar_base)
            .unwrap_or_else(|| Self::missing_operand_at_end(source))
    }

    fn diagnose_tokens<Text: super::ExprText>(
        source: &[u8],
        raw: Vec<ExprToken<Text>>,
        lexical: Option<Self>,
        numbers: tcl_numeric::number::NumberSyntax,
        expr_grammar_base: Option<TclVersion>,
    ) -> Option<Self> {
        let tokens: Vec<_> = raw
            .into_iter()
            .filter(|token| !token.kind.is_skipped())
            .collect();
        if let Some(error) = lexical {
            // C classifies each lexeme before advancing to the next. A later
            // rejected character cannot replace a definite earlier syntax
            // error (tcl8.5.19/generic/tclCompExpr.c:686-749). Preserve the full
            // source for quoting, but do not let tokens after that character
            // provide lookahead. EOF-dependent diagnoses point at source.len()
            // and cannot win this ordering check.
            let end = tokens.partition_point(|token| (token.end as usize) < error.at);
            let earlier = Scan::new(source, &tokens[..end], numbers, expr_grammar_base).run();
            return earlier
                .filter(|earlier| earlier.at < error.at)
                .or(Some(error));
        }
        Scan::new(source, &tokens, numbers, expr_grammar_base).run()
    }

    /// Exact original bytes in the native parse error-info frame.
    #[must_use]
    pub fn error_info_frame_bytes(source: &[u8]) -> Vec<u8> {
        let mut out = b"\n    (parsing expression \"".to_vec();
        append_elided(&mut out, source);
        out.extend_from_slice(b"\")");
        out
    }

    /// The `-errorcode` `release` sets for this error: [`Self::error_code`]
    /// where it tags one ([`TclVersion::tags_expression_parse_errors`]),
    /// `None` before.
    #[must_use]
    pub fn error_code_in(&self, release: TclVersion) -> Option<String> {
        release
            .tags_expression_parse_errors()
            .then(|| self.error_code())
    }

    /// The full Tcl `-errorcode`, `TCL PARSE EXPR <detail>`.
    #[must_use]
    pub fn error_code(&self) -> String {
        // A hinted bareword is C's `BADNUMBER <radix>` rather than `BAREWORD`
        // (`tclCompExpr.c:788-807` reassigns `errCode` and sets `subErrCode`).
        if let Some(hint) = self.number_hint {
            return format!("TCL PARSE EXPR BADNUMBER {}", hint.sub_code());
        }
        format!("TCL PARSE EXPR {}", self.kind.detail())
    }

    /// The `errorInfo` frame C appends for a failed expression parse
    /// (`tclCompExpr.c:1461-1466`), leading newline included.
    #[must_use]
    pub fn error_info_frame(source: &str) -> String {
        let (head, ellipsis) = elide(source.as_bytes(), 0, source.len());
        format!("\n    (parsing expression \"{head}{ellipsis}\")")
    }

    /// The diagnosed failure mode.
    #[must_use]
    pub const fn kind(&self) -> ExprSyntaxErrorKind {
        self.kind
    }

    fn at(kind: ExprSyntaxErrorKind, at: usize, scanned: usize) -> Self {
        Self {
            kind,
            at,
            highlight: at,
            // C zeroes `scanned` wherever it sets `insertMark`, so the mark lands
            // on the position rather than after the offending lexeme.
            scanned: if kind.marks_position() { 0 } else { scanned },
            word: Vec::new(),
            number_hint: None,
        }
    }

    fn naming(kind: ExprSyntaxErrorKind, at: usize, word: &str) -> Self {
        Self {
            kind,
            at,
            highlight: at,
            scanned: word.len(),
            word: word.as_bytes().to_vec(),
            number_hint: None,
        }
    }

    /// C's bareword error for a word that looks like a botched numeral: the
    /// same message and postscript, plus [`NumberHint`]'s parenthesised guess
    /// and `BADNUMBER` code where C adds them.
    fn bad_numeral(at: usize, word: &str, syntax: tcl_numeric::number::NumberSyntax) -> Self {
        Self {
            number_hint: NumberHint::for_word(word, syntax),
            ..Self::naming(ExprSyntaxErrorKind::InvalidBareword, at, word)
        }
    }

    /// The first source character the lexer skipped — the gap its
    /// `has_unknown` flag reports without naming.
    fn first_invalid_character(source: &str, tokens: &[ExprToken]) -> Option<Self> {
        // The lexer emits no token for a byte it rejects — it just advances past
        // it — so an uncovered offset *is* the offending character. Token spans
        // are inclusive of `end`.
        let covered = |offset: usize| {
            tokens
                .iter()
                .any(|t| (t.start as usize..=t.end as usize).contains(&offset))
        };
        source
            .char_indices()
            .find(|(offset, _)| !covered(*offset))
            .map(|(offset, ch)| {
                Self::naming(
                    ExprSyntaxErrorKind::InvalidCharacter,
                    offset,
                    &source[offset..offset + ch.len_utf8()],
                )
            })
    }

    fn simple_message(&self) -> String {
        match self.kind {
            ExprSyntaxErrorKind::EmptyExpression => "empty expression".to_owned(),
            ExprSyntaxErrorKind::InvalidCharacter => {
                format!(
                    "invalid character \"{}\"",
                    String::from_utf8_lossy(&self.word)
                )
            }
            ExprSyntaxErrorKind::InvalidBareword => {
                let (word, ellipsis) = elide(&self.word, 0, self.word.len());
                format!("invalid bareword \"{word}{ellipsis}\"")
            }
            ExprSyntaxErrorKind::MissingOperator => format!("missing operator at {MARK}"),
            ExprSyntaxErrorKind::MissingOperand => format!("missing operand at {MARK}"),
            ExprSyntaxErrorKind::MissingTernaryColon => {
                format!("missing operator \":\" at {MARK}")
            }
            ExprSyntaxErrorKind::UnexpectedColon => {
                "unexpected operator \":\" without preceding \"?\"".to_owned()
            }
            ExprSyntaxErrorKind::UnbalancedOpenParen => "unbalanced open paren".to_owned(),
            ExprSyntaxErrorKind::UnbalancedCloseParen => "unbalanced close paren".to_owned(),
            ExprSyntaxErrorKind::EmptySubexpression => format!("empty subexpression at {MARK}"),
            ExprSyntaxErrorKind::MissingFunctionArgument => {
                format!("missing function argument at {MARK}")
            }
            ExprSyntaxErrorKind::UnexpectedComma => {
                "unexpected \",\" outside function argument list".to_owned()
            }
        }
    }

    /// C's postscript (`tclCompExpr.c:769-779`): only the bareword mode has one.
    fn postscript(&self) -> Option<String> {
        if self.kind != ExprSyntaxErrorKind::InvalidBareword {
            return None;
        }
        let (word, ellipsis) = elide(&self.word, 0, self.word.len());
        let mut post = format!(
            "should be \"${word}{ellipsis}\" or \"{{{word}{ellipsis}}}\" or \"{word}{ellipsis}(...)\" or ..."
        );
        if let Some(hint) = self.number_hint {
            post.push_str(hint.postscript_suffix());
        }
        Some(post)
    }

    /// `\nin expression "<head><lexeme><mark><tail>"`, with each of the three
    /// slices independently elided at [`LIMIT`] exactly as
    /// `Tcl_AppendPrintfToObj` at `tclCompExpr.c:1434-1445` does.
    fn quoted_context(&self, source: &str) -> String {
        let bytes = source.as_bytes();
        let at = self.at.min(bytes.len());
        let scanned = self.scanned.min(bytes.len() - at);

        // Head: the expression up to the failure, elided from the *left* so the
        // failure position stays visible.
        let (head, head_ellipsis) = if at < LIMIT {
            (lossy(bytes, 0, at), "")
        } else {
            (lossy(bytes, at + 3 - LIMIT, at), "...")
        };
        let (lexeme, lexeme_ellipsis) = elide(bytes, at, scanned);
        let mark = if self.kind.marks_position() { MARK } else { "" };
        let (tail, tail_ellipsis) = elide(bytes, at + scanned, bytes.len() - at - scanned);

        format!(
            "\nin expression \"{head_ellipsis}{head}{lexeme}{lexeme_ellipsis}{mark}{tail}{tail_ellipsis}\""
        )
    }
}

pub(super) fn nul_terminated(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len())]
}

fn append_elided(out: &mut Vec<u8>, bytes: &[u8]) {
    if bytes.len() < LIMIT {
        out.extend_from_slice(nul_terminated(bytes));
    } else {
        out.extend_from_slice(nul_terminated(&bytes[..LIMIT - 3]));
        out.extend_from_slice(b"...");
    }
}

/// Take `len` bytes from `offset`, capped at [`LIMIT`] minus the `...` that
/// then stands in for the remainder — C's `(n < limit) ? n : limit - 3` idiom.
fn elide(bytes: &[u8], offset: usize, len: usize) -> (String, &'static str) {
    if len < LIMIT {
        (lossy(bytes, offset, offset + len), "")
    } else {
        (lossy(bytes, offset, offset + LIMIT - 3), "...")
    }
}

/// A byte slice as display text. C quotes raw bytes; a mid-character offset
/// (the expr lexer advances one byte past an unknown one) must not panic here.
fn lossy(bytes: &[u8], start: usize, end: usize) -> String {
    let start = start.min(bytes.len());
    let end = end.clamp(start, bytes.len());
    String::from_utf8_lossy(&bytes[start..end]).into_owned()
}

/// What the alternation expects next: C's `lastParsed`, reduced to the one bit
/// its syntax checks read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expecting {
    /// C's `IsOperator(lastParsed)` — `START`, or an operator awaiting its right
    /// operand.
    Operand,
    /// C's `NotOperator(lastParsed)` — a complete subexpression is in hand.
    Operator,
}

/// One open grouping, so a `,` / `)` / end-of-input can be judged against the
/// construct it is inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    /// `(` opening a parenthesised subexpression.
    Paren,
    /// `(` opening a function call's argument list.
    ArgList,
    /// `?` awaiting its `:`.
    Ternary,
}

/// C's `ParseExpr` main loop, reduced to the syntax checks that decide *which*
/// error to report.
struct Scan<'a, Text: super::ExprText = String> {
    source: &'a [u8],
    tokens: &'a [ExprToken<Text>],
    pos: usize,
    expecting: Expecting,
    open: Vec<(Group, usize)>,
    /// The release's numeric grammar, so a `Number` token the lexer only
    /// delimited can be re-tested here the way C's `ParseLexeme` does.
    numbers: tcl_numeric::number::NumberSyntax,
    /// The paired expression word-operator grammar for the shared numeral
    /// boundary check.
    expr_grammar_base: Option<TclVersion>,
}

impl<'a, Text: super::ExprText> Scan<'a, Text> {
    fn new(
        source: &'a [u8],
        tokens: &'a [ExprToken<Text>],
        numbers: tcl_numeric::number::NumberSyntax,
        expr_grammar_base: Option<TclVersion>,
    ) -> Self {
        Self {
            source,
            tokens,
            numbers,
            expr_grammar_base,
            pos: 0,
            // C seeds the tree with a `START` node, which `IsOperator` accepts.
            expecting: Expecting::Operand,
            open: Vec::new(),
        }
    }

    /// Walk the tokens left to right, returning the first check that trips.
    fn run(mut self) -> Option<ExprSyntaxError> {
        if self.tokens.is_empty() {
            // C reaches `END` with `lastParsed == START` only after its main
            // loop has skipped every whitespace run and comment, so its `start`
            // — the offset the quote is centred on (`tclCompExpr.c:1435-1444`)
            // — is the end of the input, not its beginning. The distinction is
            // invisible for a short expression, where head and tail together
            // reproduce the source either way, but decides which end gets
            // elided once the skipped run passes `LIMIT`: C keeps the *last* 22
            // bytes behind a leading `...`. Only a body that is entirely
            // comment reaches this with anything to elide.
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::EmptyExpression,
                self.source.len(),
                0,
            ));
        }
        while self.pos < self.tokens.len() {
            if let Some(error) = self.step() {
                return Some(error);
            }
        }
        self.at_end()
    }

    fn token(&self, index: usize) -> Option<&'a ExprToken<Text>> {
        self.tokens.get(index)
    }

    fn start_of(&self, index: usize) -> usize {
        self.token(index)
            .map_or(self.source.len(), |t| t.start as usize)
    }

    /// The lexeme before the one [`Self::step`] is handling — C's `nodePtr[-1]`,
    /// which several of its checks branch on. `None` stands for C's `START`.
    fn previous_kind(&self) -> Option<ExprTokenType> {
        self.pos
            .checked_sub(2)
            .and_then(|i| self.token(i))
            .map(|t| t.kind)
    }

    /// Classify one token and check it against the alternation.
    fn step(&mut self) -> Option<ExprSyntaxError> {
        let token = self.token(self.pos)?;
        let at = token.start as usize;
        self.pos += 1;
        match token.kind {
            // A bareword is a function call only when `(` follows; our lexer
            // cannot tell the two apart, so the check lands here rather than in
            // the lexer (C decides it at `tclCompExpr.c:716-780`).
            ExprTokenType::Function | ExprTokenType::Bool => {
                self.function_boolean_or_bareword(token, at)
            }
            // The lexer delimits a numeric-looking run without validating it,
            // so a radix-invalid numeral (`0o8`), a bare prefix (`0x`), or a
            // prefix this release lacks (`0d99` before 9.0) arrives as a
            // `Number`. C classifies exactly those as barewords, with a radix
            // hint where it can guess (`tclCompExpr.c:716-809`).
            ExprTokenType::Number
                if !tcl_numeric::number::is_expr_number(
                    token
                        .text
                        .try_text()
                        .expect("ASCII expression grammar token"),
                    self.numbers,
                    self.expr_grammar_base,
                ) =>
            {
                Some(ExprSyntaxError::bad_numeral(
                    at,
                    token
                        .text
                        .try_text()
                        .expect("ASCII expression grammar token"),
                    self.numbers,
                ))
            }
            ExprTokenType::Number
            | ExprTokenType::String
            | ExprTokenType::Variable
            | ExprTokenType::Command => self.push_operand(at),
            ExprTokenType::Operator => self.operator(token, at),
            ExprTokenType::ParenOpen => self.paren_open(at),
            ExprTokenType::ParenClose => self.paren_close(at),
            ExprTokenType::Comma => self.comma(at),
            ExprTokenType::TernaryQ => self.ternary_question(at),
            ExprTokenType::TernaryC => self.ternary_colon(at),
            // Filtered out before the scan (whitespace and comments) or never
            // emitted by the lexer at all (`Eof`).
            ExprTokenType::Whitespace | ExprTokenType::Comment | ExprTokenType::Eof => None,
        }
    }

    /// A complete operand: legal only where an operand is expected.
    fn push_operand(&mut self, at: usize) -> Option<ExprSyntaxError> {
        if self.expecting == Expecting::Operator {
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::MissingOperator,
                at,
                0,
            ));
        }
        self.expecting = Expecting::Operator;
        None
    }

    /// An identifier: a function call when `(` follows, then a boolean literal
    /// when the shared boolean owner recognises it, else C's bareword error.
    fn function_boolean_or_bareword(
        &mut self,
        token: &ExprToken<Text>,
        at: usize,
    ) -> Option<ExprSyntaxError> {
        if self.token(self.pos).map(|t| t.kind) != Some(ExprTokenType::ParenOpen) {
            if tcl_numeric::boolean::parse_boolean_word(
                token
                    .text
                    .try_text()
                    .expect("ASCII expression grammar token"),
            )
            .is_some()
            {
                return self.push_operand(at);
            }
            return Some(ExprSyntaxError::naming(
                ExprSyntaxErrorKind::InvalidBareword,
                at,
                token
                    .text
                    .try_text()
                    .expect("ASCII expression grammar token"),
            ));
        }
        if self.expecting == Expecting::Operator {
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::MissingOperator,
                at,
                0,
            ));
        }
        // Consume the `(` here so it opens an argument list, not a
        // parenthesised subexpression: `f()` is legal where `()` is not.
        self.open.push((Group::ArgList, self.start_of(self.pos)));
        self.pos += 1;
        self.expecting = Expecting::Operand;
        None
    }

    /// `+`, `-`, `!`, `eq`, a dialect word operator … — unary where an operand
    /// is expected, binary where an operator is.
    fn operator(&mut self, token: &ExprToken<Text>, at: usize) -> Option<ExprSyntaxError> {
        let word = token
            .text
            .try_text()
            .expect("ASCII expression grammar token");
        if word.bytes().all(|byte| byte.is_ascii_alphabetic())
            && self.expr_grammar_base.is_some_and(|version| {
                super::parser::binop_from_text(word)
                    .and_then(|op| op.spec().expr_grammar_min_version)
                    .is_some_and(|since| version < since)
            })
        {
            return Some(ExprSyntaxError::naming(
                ExprSyntaxErrorKind::InvalidBareword,
                at,
                word,
            ));
        }
        if self.expecting == Expecting::Operand {
            if super::parser::is_unary_operator(
                token
                    .text
                    .try_text()
                    .expect("ASCII expression grammar token"),
            ) {
                return None;
            }
            // A binary operator with no left operand: C reports the hole rather
            // than the operator (`tclCompExpr.c:1151`).
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::MissingOperand,
                at,
                0,
            ));
        }
        if !super::parser::is_binary_operator(
            token
                .text
                .try_text()
                .expect("ASCII expression grammar token"),
        ) {
            // A prefix-only operator (`~`, `!`, `not`) after a complete operand:
            // C reads it as the operand of an operator that never appeared
            // (`tclCompExpr.c:1053` — the `UNARY` case's `NotOperator` check).
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::MissingOperator,
                at,
                0,
            ));
        }
        self.expecting = Expecting::Operand;
        None
    }

    fn paren_open(&mut self, at: usize) -> Option<ExprSyntaxError> {
        if self.expecting == Expecting::Operator {
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::MissingOperator,
                at,
                0,
            ));
        }
        if self.token(self.pos).map(|t| t.kind) == Some(ExprTokenType::ParenClose) {
            // `()` is an argument list, never a subexpression — and the
            // argument-list form was consumed by
            // `function_boolean_or_bareword`.
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::EmptySubexpression,
                self.start_of(self.pos),
                0,
            ));
        }
        self.open.push((Group::Paren, at));
        None
    }

    fn paren_close(&mut self, at: usize) -> Option<ExprSyntaxError> {
        // A `?` still awaiting its `:` binds tighter than the paren it sits in.
        if self.group() == Some(Group::Ternary) {
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::MissingTernaryColon,
                at,
                0,
            ));
        }
        if self.expecting == Expecting::Operand {
            return Some(match self.previous_kind() {
                // A leading `)` closes nothing: C's `START` node does not
                // outrank `CLOSE_PAREN`, so the balance check reports it
                // (`tclCompExpr.c:1140` — parseExpr-21.20).
                None => ExprSyntaxError::naming(ExprSyntaxErrorKind::UnbalancedCloseParen, at, ")"),
                // `f(1,)` — the hole is a missing argument (parseExpr-21.18).
                Some(ExprTokenType::Comma) => {
                    ExprSyntaxError::at(ExprSyntaxErrorKind::MissingFunctionArgument, at, 0)
                }
                // `(1+)` / `f(1+)` — a dangling operator, wherever it sits.
                Some(_) => ExprSyntaxError::at(ExprSyntaxErrorKind::MissingOperand, at, 0),
            });
        }
        if self.open.pop().is_none() {
            return Some(ExprSyntaxError::naming(
                ExprSyntaxErrorKind::UnbalancedCloseParen,
                at,
                ")",
            ));
        }
        self.expecting = Expecting::Operator;
        None
    }

    fn comma(&mut self, at: usize) -> Option<ExprSyntaxError> {
        // C checks for the missing operand before the comma's placement
        // (`tclCompExpr.c` 8.6.18:1093-1128), so a leading `,` is a missing
        // operand.
        if self.expecting == Expecting::Operand {
            // `a(,0)` — nothing at all before the comma is a missing argument
            // (parseExpr-21.21); `a(1+,0)` is a dangling operator instead, which
            // C reports as a missing operand (parseExpr-21.25).
            let kind = if self.previous_kind() == Some(ExprTokenType::ParenOpen)
                && self.group() == Some(Group::ArgList)
            {
                ExprSyntaxErrorKind::MissingFunctionArgument
            } else {
                ExprSyntaxErrorKind::MissingOperand
            };
            return Some(ExprSyntaxError::at(kind, at, 0));
        }
        if self.group() != Some(Group::ArgList) {
            return Some(ExprSyntaxError::naming(
                ExprSyntaxErrorKind::UnexpectedComma,
                at,
                ",",
            ));
        }
        self.expecting = Expecting::Operand;
        None
    }

    fn ternary_question(&mut self, at: usize) -> Option<ExprSyntaxError> {
        if self.expecting == Expecting::Operand {
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::MissingOperand,
                at,
                0,
            ));
        }
        self.open.push((Group::Ternary, at));
        self.expecting = Expecting::Operand;
        None
    }

    fn ternary_colon(&mut self, at: usize) -> Option<ExprSyntaxError> {
        if self.group() != Some(Group::Ternary) {
            return Some(ExprSyntaxError::naming(
                ExprSyntaxErrorKind::UnexpectedColon,
                at,
                ":",
            ));
        }
        if self.expecting == Expecting::Operand {
            return Some(ExprSyntaxError::at(
                ExprSyntaxErrorKind::MissingOperand,
                at,
                0,
            ));
        }
        self.open.pop();
        self.expecting = Expecting::Operand;
        None
    }

    fn group(&self) -> Option<Group> {
        self.open.last().map(|&(group, _)| group)
    }

    /// End of input: whatever is still open, or still expected, is the error.
    fn at_end(self) -> Option<ExprSyntaxError> {
        let end = self.source.len();
        let (kind, highlight) = match self.open.last().copied() {
            Some((Group::Paren | Group::ArgList, at)) => {
                (ExprSyntaxErrorKind::UnbalancedOpenParen, at)
            }
            Some((Group::Ternary, at)) => (ExprSyntaxErrorKind::MissingTernaryColon, at),
            None if self.expecting == Expecting::Operand => (
                ExprSyntaxErrorKind::MissingOperand,
                self.tokens.last().map_or(end, |token| token.start as usize),
            ),
            None => return None,
        };
        Some(ExprSyntaxError {
            highlight,
            ..ExprSyntaxError::at(kind, end, 0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Diagnose and render in one step, as a runtime evaluator does.
    fn diagnose(source: &str) -> (String, String) {
        let error = ExprSyntaxError::diagnose(source, None);
        (error.message(source), error.error_code())
    }

    /// C's own expectations, transcribed from `tests/parseExpr.test` (Tcl
    /// 9.0.4). Every entry is a string `tclsh` prints verbatim, paired with the
    /// fourth word of the `-errorcode` it sets.
    fn c_suite_vectors() -> &'static [(&'static str, &'static str, &'static str)] {
        &[
            // parseExpr-21.19
            ("", "empty expression\nin expression \"\"", "EMPTY"),
            // parseExpr-21.1
            (
                "@",
                "invalid character \"@\"\nin expression \"@\"",
                "BADCHAR",
            ),
            // parseExpr-21.3
            (
                "x",
                "invalid bareword \"x\"\nin expression \"x\";\nshould be \"$x\" or \"{x}\" or \"x(...)\" or ...",
                "BAREWORD",
            ),
            // parseExpr-21.6
            (
                "0 0",
                "missing operator at _@_\nin expression \"0 _@_0\"",
                "MISSING",
            ),
            // parseExpr-21.15
            (
                "0~0",
                "missing operator at _@_\nin expression \"0_@_~0\"",
                "MISSING",
            ),
            // parseExpr-21.22
            (
                "0&|0",
                "missing operand at _@_\nin expression \"0&_@_|0\"",
                "MISSING",
            ),
            // parseExpr-21.16
            (
                "()",
                "empty subexpression at _@_\nin expression \"(_@_)\"",
                "EMPTY",
            ),
            // parseExpr-21.17
            (
                "(",
                "unbalanced open paren\nin expression \"(\"",
                "UNBALANCED",
            ),
            // parseExpr-21.26
            (
                "(0",
                "unbalanced open paren\nin expression \"(0\"",
                "UNBALANCED",
            ),
            // parseExpr-21.20
            (
                ")",
                "unbalanced close paren\nin expression \")\"",
                "UNBALANCED",
            ),
            // parseExpr-21.18
            (
                "a(0,)",
                "missing function argument at _@_\nin expression \"a(0,_@_)\"",
                "MISSING",
            ),
            // parseExpr-21.21
            (
                "a(,0)",
                "missing function argument at _@_\nin expression \"a(_@_,0)\"",
                "MISSING",
            ),
            // parseExpr-21.25
            (
                "a(1+,0)",
                "missing operand at _@_\nin expression \"a(1+_@_,0)\"",
                "MISSING",
            ),
            // parseExpr-21.27
            (
                "0?0",
                "missing operator \":\" at _@_\nin expression \"0?0_@_\"",
                "MISSING",
            ),
            // parseExpr-21.28
            (
                "0:0",
                "unexpected operator \":\" without preceding \"?\"\nin expression \"0:0\"",
                "SURPRISE",
            ),
            // parseExpr-21.29
            (
                "0)",
                "unbalanced close paren\nin expression \"0)\"",
                "UNBALANCED",
            ),
            // parseExpr-21.30
            (
                "0,",
                "unexpected \",\" outside function argument list\nin expression \"0,\"",
                "SURPRISE",
            ),
        ]
    }

    #[test]
    fn matches_the_c_suite_messages() {
        for (source, message, code) in c_suite_vectors() {
            let (got_message, got_code) = diagnose(source);
            assert_eq!(&got_message, message, "message for expr {{{source}}}");
            assert_eq!(
                got_code,
                format!("TCL PARSE EXPR {code}"),
                "code for {source}"
            );
        }
    }

    #[test]
    fn original_reference_bareword_precedes_later_lexical_rejection() {
        // Public observation: naming.expression.variable-reference-boundaries
        // docs/design/analysis/name-resolution-proofs/expression-variable-reference-boundaries.md
        // Native341 C8.5/C8.6 original source `${a{b}c}` reports the bareword c,
        // not the later brace. These assert only the measured public message;
        // text/byte/checked ingress parity is a separate implementation binding.
        use super::super::parser::{
            CheckedExprParse, ExprParseContext, parse_expr_bytes_checked_with_context,
        };
        let source = "${a{b}c}";
        let expected = "invalid bareword \"c\"\nin expression \"${a{b}c}\";\nshould be \"$c\" or \"{c}\" or \"c(...)\" or ...";
        for dialect in ["tcl8.5", "tcl8.6"] {
            let profile = DialectProfile::find(dialect).unwrap();
            let context = ExprParseContext::for_profile(profile);
            assert_eq!(
                ExprSyntaxError::diagnose_for_profile(source, Some(profile)).message(source),
                expected
            );
            let error = ExprSyntaxError::diagnose_with_expression_grammar(
                source,
                &context.lexer_grammar,
                context.expr_grammar_base,
                context.f5_word_grammar,
            );
            assert_eq!(error.message(source), expected);
            let error = ExprSyntaxError::diagnose_bytes_with_expression_grammar(
                source.as_bytes(),
                &context.lexer_grammar,
                context.expr_grammar_base,
                context.f5_word_grammar,
            );
            assert_eq!(error.message_bytes(source.as_bytes()), expected.as_bytes());
            let CheckedExprParse::ProvedSyntaxFailure(failure) =
                parse_expr_bytes_checked_with_context(source.as_bytes(), &context)
            else {
                panic!("original rejected source must retain syntax failure");
            };
            assert_eq!(
                failure
                    .native_diagnostic_bytes_with_context(source.as_bytes(), &context)
                    .unwrap()
                    .message,
                expected.as_bytes()
            );
        }
    }

    #[test]
    fn incomplete_prefix_does_not_replace_a_later_lexical_error() {
        // Implementation control for the public observation binding above:
        // an unfinished prefix does not prove EOF while source remains.
        for source in ["1 + @", "(@", "f(@", "@foo"] {
            let error = ExprSyntaxError::diagnose(source, Some("tcl8.6"));
            assert_eq!(
                error.kind,
                ExprSyntaxErrorKind::InvalidCharacter,
                "{source}"
            );
            assert_eq!(error.at, source.find('@').unwrap(), "{source}");
        }
    }

    /// The radix hint follows C's `switch (start[1])` exactly
    /// (`tclCompExpr.c:785-808`), pinned against real `tclsh` output.
    ///
    /// Three things the switch does that a "looks like a bad number" guess
    /// would not: it has no `x` arm at all, so `0xg` stays a plain bareword;
    /// its arms are lowercase bytes, so `0O8` and `0B2` — spellings the lexer
    /// accepts as radix prefixes — get no hint either; and the legacy
    /// leading-zero arm fires only where the release still reads `08` as
    /// octal, which is up to 8.6.
    #[test]
    fn the_radix_hint_matches_c_switch_over_the_prefix_byte() {
        const OCTAL: &str = " (invalid octal number?)";
        const BINARY: &str = " (invalid binary number?)";
        // (expression, dialect, postscript suffix, error code)
        let vectors = [
            ("0o8", "tcl9.0", OCTAL, "TCL PARSE EXPR BADNUMBER OCTAL"),
            ("0b2", "tcl9.0", BINARY, "TCL PARSE EXPR BADNUMBER BINARY"),
            ("0o", "tcl9.0", OCTAL, "TCL PARSE EXPR BADNUMBER OCTAL"),
            ("0b", "tcl9.0", BINARY, "TCL PARSE EXPR BADNUMBER BINARY"),
            // No `x` arm: a bad hex numeral is an ordinary bareword.
            ("0x", "tcl9.0", "", "TCL PARSE EXPR BAREWORD"),
            ("0xg", "tcl9.0", "", "TCL PARSE EXPR BAREWORD"),
            // The arms are lowercase bytes; the uppercase prefixes miss them.
            ("0O8", "tcl9.0", "", "TCL PARSE EXPR BAREWORD"),
            ("0B2", "tcl9.0", "", "TCL PARSE EXPR BAREWORD"),
            // Legacy leading-zero octal, while the release still has it.
            ("08", "tcl8.6", OCTAL, "TCL PARSE EXPR BADNUMBER OCTAL"),
            ("09", "tcl8.6", OCTAL, "TCL PARSE EXPR BADNUMBER OCTAL"),
            ("0O8", "tcl8.6", "", "TCL PARSE EXPR BAREWORD"),
            // `0d` and `_` are 9.0 spellings; before that they are barewords
            // with no hint, since neither is a `switch` arm.
            ("0d9", "tcl8.6", "", "TCL PARSE EXPR BAREWORD"),
            ("1_0", "tcl8.6", "", "TCL PARSE EXPR BAREWORD"),
        ];
        for (source, dialect, suffix, code) in vectors {
            let error = ExprSyntaxError::diagnose(source, Some(dialect));
            let message = error.message(source);
            assert_eq!(
                error.error_code(),
                code,
                "error code for expr {{{source}}} under {dialect}"
            );
            assert_eq!(
                message,
                format!(
                    "invalid bareword \"{source}\"\n\
                     in expression \"{source}\";\n\
                     should be \"${source}\" or \"{{{source}}}\" \
                     or \"{source}(...)\" or ...{suffix}"
                ),
                "message for expr {{{source}}} under {dialect}"
            );
        }
    }

    /// parseExpr-21.4: a bareword longer than the 25-byte window is elided at 22
    /// bytes in the message, the postscript, *and* the quoted context.
    #[test]
    fn a_long_bareword_elides_at_the_limit() {
        let (message, _) = diagnose("abcdefghijklmnopqrstuvwxyz");
        assert_eq!(
            message,
            "invalid bareword \"abcdefghijklmnopqrstuv...\"\n\
             in expression \"abcdefghijklmnopqrstuv...\";\n\
             should be \"$abcdefghijklmnopqrstuv...\" or \"{abcdefghijklmnopqrstuv...}\" \
             or \"abcdefghijklmnopqrstuv...(...)\" or ..."
        );
    }

    /// The head of the quoted context elides from the left, so a failure deep in
    /// a long expression is still shown in context.
    #[test]
    fn a_late_failure_elides_the_head() {
        let source = "1 + 1 + 1 + 1 + 1 + 1 + 1 + 1 2";
        let (message, _) = diagnose(source);
        // 22 bytes of head (the 25-byte limit less the three the `...` costs),
        // taken from immediately before the failure position.
        assert_eq!(
            message,
            "missing operator at _@_\nin expression \"...1 + 1 + 1 + 1 + 1 + 1 _@_2\""
        );
    }

    /// The `errorInfo` frame quotes the whole expression, elided at the same
    /// limit (`tclCompExpr.c:1461-1466`).
    #[test]
    fn the_error_info_frame_quotes_the_expression() {
        assert_eq!(
            ExprSyntaxError::error_info_frame("1+"),
            "\n    (parsing expression \"1+\")"
        );
        assert_eq!(
            ExprSyntaxError::error_info_frame("abcdefghijklmnopqrstuvwxyz"),
            "\n    (parsing expression \"abcdefghijklmnopqrstuv...\")"
        );
    }

    #[test]
    fn i_rules_literal_faults_have_token_ranges() {
        let profile = DialectProfile::find("f5-irules").expect("iRules dialect");
        let context = crate::expr::parser::ExprParseContext::for_profile(profile);
        for (source, expected) in [
            ("1 + ", 2..3),
            ("1 22", 2..4),
            ("(1 + 2", 0..1),
            ("1 ? 2", 2..3),
            (r#"1 eq "é"#, 5..6),
            ("1 + [set x", 4..5),
        ] {
            let (_, range) = ExprSyntaxError::first_fault(source, &context)
                .expect("malformed literal expression");
            assert_eq!(range, expected, "{source}");
        }
        assert!(ExprSyntaxError::first_fault(r#""abc" starts_with "a""#, &context).is_none());
    }

    /// A truncated expression — the shape the runtime meets most often.
    #[test]
    fn a_dangling_operator_is_a_missing_operand() {
        assert_eq!(
            diagnose("1+"),
            (
                "missing operand at _@_\nin expression \"1+_@_\"".to_owned(),
                "TCL PARSE EXPR MISSING".to_owned()
            )
        );
    }

    /// An iRules word operator is a plain bareword in a plain-Tcl grammar, which
    /// is exactly what C Tcl reports for it — the same diagnosis the dialect
    /// profile gives when the word *is* an operator but the release is too old
    /// (`tcl_registry::expr_surface`).
    #[test]
    fn a_word_operator_outside_its_dialect_is_a_bareword() {
        let (message, code) = diagnose("$x contains \"y\"");
        assert_eq!(
            message,
            "invalid bareword \"contains\"\nin expression \"$x contains \"y\"\";\n\
             should be \"$contains\" or \"{contains}\" or \"contains(...)\" or ..."
        );
        assert_eq!(code, "TCL PARSE EXPR BAREWORD");
        // Under the iRules dialect the same word *is* an operator, so the whole
        // expression parses and there is nothing to diagnose.
        assert!(!matches!(
            crate::expr::parse_expr("$x contains \"y\"", Some("f5-irules")),
            crate::expr::ExprNode::Raw { .. }
        ));
    }

    /// Whitespace-only input is C's empty expression, not a bareword.
    #[test]
    fn whitespace_only_is_an_empty_expression() {
        let (message, code) = diagnose("   ");
        assert_eq!(message, "empty expression\nin expression \"   \"");
        assert_eq!(code, "TCL PARSE EXPR EMPTY");
    }

    /// A multi-word bareword run names the *first* word, as C's left-to-right
    /// lexeme classification does.
    #[test]
    fn the_first_bareword_wins() {
        let (message, _) = diagnose("foo bar baz");
        assert!(
            message.starts_with("invalid bareword \"foo\"\nin expression \"foo bar baz\";"),
            "got: {message}"
        );
    }

    /// A non-ASCII byte the lexer skips is named without panicking on the
    /// mid-character offset its one-byte advance leaves behind.
    #[test]
    fn a_non_ascii_character_is_named_safely() {
        let (message, code) = diagnose("1 + \u{43f}");
        assert_eq!(code, "TCL PARSE EXPR BADCHAR");
        assert!(
            message.starts_with("invalid character \""),
            "got: {message}"
        );
    }

    // TIP 582 `#` comments

    /// A comment is never the reported fault: it is skipped like whitespace, so
    /// the diagnosis names whatever *else* is wrong — and `#` must never come
    /// back as `invalid character`.
    #[test]
    fn a_comment_is_never_the_reported_fault() {
        // A dangling operator followed by a comment: the fault is the missing
        // operand, at the end of the input, not the `#`.
        let (message, code) = diagnose("1 +#c");
        assert_eq!(
            message,
            "missing operand at _@_\nin expression \"1 +#c_@_\""
        );
        assert_eq!(code, "TCL PARSE EXPR MISSING");
        // Two operands with a comment between them: still `missing operator`,
        // marked at the second operand rather than at the comment.
        let (message, code) = diagnose("1 # c\n2");
        assert_eq!(
            message,
            "missing operator at _@_\nin expression \"1 # c\n_@_2\""
        );
        assert_eq!(code, "TCL PARSE EXPR MISSING");
        // A bareword is still a bareword when a comment trails it.
        let (message, code) = diagnose("foo # c");
        assert!(
            message.starts_with("invalid bareword \"foo\"\nin expression \"foo # c\";"),
            "got: {message}"
        );
        assert_eq!(code, "TCL PARSE EXPR BAREWORD");
        // No diagnosis anywhere should blame the `#` itself.
        for src in ["1 +#c", "1 # c\n2", "foo # c", "# c", "1 + 2 # ok"] {
            let (message, code) = diagnose(src);
            assert!(
                !message.contains("invalid character"),
                "{src:?} blamed a character: {message}"
            );
            assert_ne!(code, "TCL PARSE EXPR BADCHAR", "{src:?}");
        }
    }

    /// A comment-only body is C's empty expression: the comment is skipped, so
    /// `ParseExpr` reaches `END` with `lastParsed == START`
    /// (`tclCompExpr.c:1135`). There is no operand for it to be.
    #[test]
    fn a_comment_only_expression_is_the_empty_expression() {
        for src in ["# c", "#", "  # c", "# a\n# b"] {
            let (message, code) = diagnose(src);
            assert_eq!(
                message,
                format!("empty expression\nin expression \"{src}\""),
                "{src:?}"
            );
            assert_eq!(code, "TCL PARSE EXPR EMPTY", "{src:?}");
        }
    }

    /// C centres the quote on `start`, which for an all-skipped body sits at the
    /// *end* of the input — so once the comment passes the 25-byte window it is
    /// the head that elides, keeping the last 22 bytes behind a leading `...`
    /// (`tclCompExpr.c:1435-1444`). Only an all-comment body can be long
    /// enough to make this observable.
    #[test]
    fn a_long_comment_only_expression_elides_from_the_left() {
        // 27 bytes: longer than `LIMIT`, so the head cannot be quoted whole.
        let src = "# 0123456789abcdefghijklmno";
        assert_eq!(src.len(), 27);
        let (message, code) = diagnose(src);
        assert_eq!(code, "TCL PARSE EXPR EMPTY");
        // Head elides from the left: `...` then the final `LIMIT - 3` == 22
        // bytes, i.e. from offset `27 + 3 - 25` == 5. C computes the same slice
        // as `limit - 3` bytes at `start - limit + 3`.
        assert_eq!(
            message,
            "empty expression\nin expression \"...3456789abcdefghijklmno\""
        );
        assert_eq!(src[5..].len(), LIMIT - 3);
        // The tail is empty — nothing follows the failure position, which sits
        // at the end of the input.
        assert!(message.ends_with("o\""), "got: {message}");
    }

    /// The gate: before 9.0 `#` really is an invalid expression character, and
    /// C 8.4-8.6 reports exactly that. The diagnoser must keep saying so for an
    /// 8.x dialect.
    #[test]
    fn before_tcl9_a_hash_is_still_an_invalid_character() {
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "f5-irules"] {
            let error = ExprSyntaxError::diagnose("1 + 2 # note", Some(dialect));
            assert_eq!(
                error.message("1 + 2 # note"),
                "invalid character \"#\"\nin expression \"1 + 2 # note\"",
                "{dialect}"
            );
            assert_eq!(error.error_code(), "TCL PARSE EXPR BADCHAR", "{dialect}");
        }
    }
}
