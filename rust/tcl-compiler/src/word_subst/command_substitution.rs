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

//! The command and argument words of one `[cmd arg …]` substitution, split by
//! the real lexer with each argument's span.

use crate::expr_ast::ExprNode;
use tcl_lexer::{Lexer, Span, TokenType};

/// Extract command name and args from `[cmd arg1 arg2 …]`.
///
/// Returns `None` when `text` is not bracket-wrapped, or when the
/// inside is empty. Arguments are split on whitespace at the *top* nesting
/// level only: `[...]`, `{...}` and `"..."` groups keep their inner
/// whitespace, so a nested command substitution like `[list [read $fd]]`
/// yields the single arg `[read $fd]` rather than the two broken halves
/// `[read` and `$fd]` (which would hide a taint source nested in an
/// argument). Callers that need full Tcl list quoting handle it upstream.
#[must_use]
pub fn parse_command_substitution_with_config(
    text: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, Vec<String>)> {
    let (command, args) = parse_command_substitution_with_spans_and_config(text, config)?;
    Some((command, args.into_iter().map(|(text, _)| text).collect()))
}

/// Like [`parse_command_substitution_with_config`], but additionally returns each
/// argument's byte span *within `text`* (the caller adds its own base
/// offset to get an absolute source position) — for diagnostics that need
/// to anchor on the specific offending argument rather than the whole
/// substitution.
///
/// Uses the real [`Lexer`] rather than a hand-rolled bracket/brace
/// counter, so word boundaries follow Tcl's actual quoting rules (this
/// also makes it correct on inputs a naive counter gets wrong, e.g. a
/// `#` comment or an escaped delimiter at the top level). Returns `None`
/// for the same shapes as
/// [`parse_command_substitution_with_config`], plus when the bracket body doesn't lex
/// as a single command (an embedded `;`/newline followed by more words).
#[must_use]
pub fn parse_command_substitution_with_spans_and_config(
    text: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, Vec<(String, Span)>)> {
    let leading_ws = u32::try_from(text.len() - text.trim_start().len()).unwrap_or(u32::MAX);
    let stripped = text.trim();
    let inner = stripped.strip_prefix('[')?.strip_suffix(']')?;
    // Offset of `inner`'s first byte within `text`: leading whitespace + `[`.
    let base = leading_ws + 1;

    let tokens = Lexer::with_config(inner, config.nested())
        .tokenise_all()
        .ok()?;
    // One `SourceMap` for the whole scan — `widened_token_text` needs the
    // lexer's content geometry to widen a word over its closing delimiter,
    // and building a map per token would re-index `inner`'s lines each time.
    let sm = tcl_lexer::SourceMap::new(inner);
    let mut words: Vec<(String, Span)> = Vec::new();
    let mut prev_kind = TokenType::Eol;
    let mut saw_terminator = false;

    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenType::Comment | TokenType::Sep => {
                prev_kind = tok.kind;
                continue;
            }
            TokenType::Eol => {
                if !words.is_empty() {
                    saw_terminator = true;
                }
                prev_kind = tok.kind;
                continue;
            }
            TokenType::Eof => break,
            _ => {}
        }
        if saw_terminator {
            return None;
        }
        let (word_text, tok_end) = widened_token_text(inner, &sm, tok)?;
        // Two closing delimiters the raw token stream can leave
        // unclaimed by any token's span, needing manual recovery here:
        //
        // - The `in_quote` closing `"` — unlike `Str`/`Cmd`, there is no
        //   dedicated token kind for a double-quoted word to attach
        //   `group_closer()` to, so a trailing `"` immediately after the
        //   last fragment of a quoted word (e.g. `"/api/*"`, or `"a[foo]"`
        //   right after the nested command substitution's own widened
        //   `]`) is silently dropped.
        // - A non-degenerate braced-var's closing `}` (`${p}`) — `Var`
        //   also covers the unbraced `$name` form, which has no closer at
        //   all, so `group_closer()` can't unconditionally claim `}` for
        //   the whole kind the way it does for `Str`/`Cmd`.
        //
        // Only claim the byte when the *next* token doesn't already start
        // there (e.g. `"a$b"` emits the closing `"` as its own adjacent
        // token — nothing orphaned to recover in that shape, and claiming
        // it here too would double it).
        let next_start = tokens.get(idx + 1).map(|t| t.span.start());
        let orphaned_closer = match inner.as_bytes().get(tok_end as usize) {
            Some(b'"') => true,
            Some(b'}') if tok.kind == TokenType::Var => true,
            _ => false,
        } && next_start != Some(tok_end);
        let (word_text, tok_end) = if orphaned_closer {
            let start = usize::try_from(tok.span.start()).ok()?;
            let widened_end = tok_end as usize + 1;
            (
                inner.get(start..widened_end)?.to_owned(),
                u32::try_from(widened_end).unwrap_or(u32::MAX),
            )
        } else {
            (word_text, tok_end)
        };
        let abs_span = Span::new(base + tok.span.start(), base + tok_end);
        // segmentation-drift-ok: a private word grouper over the `[...]`
        // interior, kept because it also recovers the two orphaned closers
        // documented above, which `WordSpan` does not carry.  See the tcl-lexer
        // owner section of shared-utility-contracts-rust.md.
        if matches!(prev_kind, TokenType::Sep | TokenType::Eol) || words.is_empty() {
            words.push((word_text, abs_span));
        } else {
            // Adjacent tokens with no separator concatenate onto the
            // previous word (e.g. `$a$b` or `foo$x`).
            //
            // Extend by slicing `inner` from where the word so far ends,
            // never by appending this token's own raw text: raw token spans
            // *overlap* when a quoted word opens directly on a substitution.
            // `parse_quoted`'s documented empty-content clamp extends a
            // zero-content `Esc` one byte over the `$`/`[` that stopped the
            // scan — so `"[lindex $x 0]"` lexes `Esc 5..7` (`"[`) followed by
            // `Cmd 6..18`, and both claim the `[`. The clamp is the lexer's
            // convention, resolved there by `SourceMap::token_text`; a
            // consumer that wants the raw source spelling has to reconcile
            // it. Appending raw text emitted the shared byte twice
            // (`"[[lindex $x 0]"`), leaving the text disagreeing with its own
            // (correct) span. Slicing the gap keeps the two in lockstep by
            // construction: the word's text is always exactly the source
            // covered by the word's span.
            let (last_text, last_span) =
                words.last_mut().expect("words is non-empty in this branch");
            let joined_end = abs_span.end().max(last_span.end());
            if joined_end > last_span.end() {
                let from = usize::try_from(last_span.end() - base).ok()?;
                let to = usize::try_from(joined_end - base).ok()?;
                last_text.push_str(inner.get(from..to)?);
            }
            *last_span = Span::new(last_span.start(), joined_end);
        }
        prev_kind = tok.kind;
    }

    let mut it = words.into_iter();
    let (cmd, _cmd_span) = it.next()?;
    Some((cmd, it.collect()))
}

/// Return `tok`'s text and exclusive end offset (both relative to `inner`),
/// widened to include a `{…}` / `[…]` word's closing delimiter when the raw
/// token span omits it.
///
/// The widening itself — and the inner-end convention it compensates for —
/// is [`tcl_lexer::word_span`]'s single authoritative answer; this only
/// slices `inner` with it.  A local copy of the arithmetic, discriminating on
/// "does the extracted text already end with the closer?", silently drops the
/// real closer of a word whose last *inner* byte is one (`{a\}}`).  `sm` must map `inner`, the same frame `tok` is in.
///
/// The braced/bracketed type gate is kept: a quoted `"…"` word's closing
/// quote is recovered by the caller's `orphaned_closer` step instead, which
/// also handles the closer of a braced *variable* (`${p}`) — neither is
/// derivable from the token *kind*, so neither belongs to this arm.
fn widened_token_text(
    inner: &str,
    sm: &tcl_lexer::SourceMap<'_>,
    tok: &tcl_lexer::Token,
) -> Option<(String, u32)> {
    let span = if tok.kind.group_closer().is_some() {
        tcl_lexer::word_span(sm, *tok)
    } else {
        tok.span
    };
    let text = inner.get(span.start() as usize..span.end() as usize)?;
    Some((text.to_owned(), span.end()))
}

/// Return `true` when `node` contains any command-substitution
/// subtree.
#[must_use]
pub fn expr_has_command_subst(node: &ExprNode) -> bool {
    // Public entry: the top of an expression tree is nesting depth 0; the
    // recursion cap lives in [`expr_has_command_subst_at`].
    expr_has_command_subst_at(node, 0)
}

fn expr_has_command_subst_at(node: &ExprNode, depth: u32) -> bool {
    // Native-stack safety net: past the cap, assume "yes, has a
    // command substitution" — the conservative direction, since callers use
    // this to *suppress* an optimisation when a command sub is present, so a
    // false `true` only forgoes a rewrite, never enables an unsound one.
    if tcl_source::limits::MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return true;
    }
    match node {
        ExprNode::Command { .. } => true,
        ExprNode::Binary { left, right, .. } => {
            expr_has_command_subst_at(left, depth + 1)
                || expr_has_command_subst_at(right, depth + 1)
        }
        ExprNode::Unary { operand, .. } => expr_has_command_subst_at(operand, depth + 1),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            expr_has_command_subst_at(condition, depth + 1)
                || expr_has_command_subst_at(true_branch, depth + 1)
                || expr_has_command_subst_at(false_branch, depth + 1)
        }
        ExprNode::Call { args, .. } => args.iter().any(|a| expr_has_command_subst_at(a, depth + 1)),
        // A `"…"` operand substitutes, so a `[cmd]` in it runs: O110 rewrote
        // `expr {"[incr x]" && 0}` to `0`, losing the `incr` (#2227, found in
        // review).
        ExprNode::String { text, .. } => super::quoted_operand_body(text).is_some(),
        ExprNode::Literal { .. }
        | ExprNode::Var { .. }
        | ExprNode::Raw { .. }
        // A word, not an expression: it holds no command substitution.
        | ExprNode::CompiledWord { .. } => false,
    }
}
