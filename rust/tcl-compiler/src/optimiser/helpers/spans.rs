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

//! Span-extension helpers for producing valid rewrite targets.
//!
//! The lexer reports representative-token spans for `${name}` /
//! `[cmd …]` words without their closing `}` / `]`. Similarly,
//! IR statement spans computed from the underlying tokens inherit
//! the same truncation — so a statement like
//! `return [gcd $b [expr {$a % $b}]]` lowers to a `Statement::Return`
//! whose span stops at the inner `}` and misses the two trailing
//! `]]`.
//!
//! Passes that emit *applicable* rewrites against these spans need
//! to target the full word / statement extent; otherwise the
//! rewrite leaves orphan closing delimiters in the output.
//!
//! This module owns the *multi-word* / statement-level extension
//! helpers used by the optimiser passes. Centralising them here keeps
//! the fix consistent across `propagation`, `tail_call`,
//! `structure_elimination`, etc.
//!
//! Widening a **single** word to its own closing delimiter is not owned
//! here: that is [`tcl_lexer::word_span_at`] (the token-free sibling of
//! `tcl_lexer::word_span`), which the passes call directly. A local
//! `full_word_span` byte-counter here would be a second implementation
//! under the same name as the analyser's delegate, recognising only
//! `[…]` and `${…}`.

use tcl_lexer::Span;

/// Extend a span through trailing closing delimiters (`]`, `}`,
/// `"`) whose matching openers lie within the covered text.
///
/// The algorithm walks the covered bytes tracking `[`/`]` and
/// `{`/`}` depth, the parentheses of Jim's `$(…)` and `"…"` state (with
/// `\` escapes skipped). C Tcl's `$(…)` span holds its own `)`. If
/// any opener is unmatched at the end of the span, the span end
/// advances past the matching closer(s) immediately following.
/// Stops at the first non-matching byte so unrelated source
/// characters are never included.
///
/// Idempotent: a span that is already balanced is returned
/// unchanged. Safe against EOF / oversized spans — returns the
/// input span untouched rather than panicking.
#[must_use]
pub fn full_rewrite_span(source: &str, span: Span) -> Span {
    let bytes = source.as_bytes();
    let start = span.start() as usize;
    let mut end = span.end() as usize;
    if start > bytes.len() || end > bytes.len() || start > end {
        return span;
    }

    // Count imbalance within the covered text.
    let (mut bracket_depth, mut brace_depth, mut in_quote) = (0i32, 0i32, false);
    let mut paren_depth = 0i32;
    let mut i = start;
    while i < end {
        let b = bytes[i];
        if b == b'\\' && i + 1 < end {
            i += 2;
            continue;
        }
        match b {
            b'(' if paren_depth > 0 || (i > start && bytes[i - 1] == b'$') => paren_depth += 1,
            b')' if paren_depth > 0 => paren_depth -= 1,
            b'[' if !in_quote => bracket_depth += 1,
            b']' if !in_quote && bracket_depth > 0 => bracket_depth -= 1,
            b'{' if !in_quote => brace_depth += 1,
            b'}' if !in_quote && brace_depth > 0 => brace_depth -= 1,
            b'"' => in_quote = !in_quote,
            _ => {}
        }
        i += 1;
    }

    // Advance through matching closers immediately following.
    while (bracket_depth > 0 || brace_depth > 0 || paren_depth > 0 || in_quote) && end < bytes.len()
    {
        let b = bytes[end];
        match b {
            b')' if paren_depth > 0 => {
                paren_depth -= 1;
                end += 1;
            }
            b']' if !in_quote && bracket_depth > 0 => {
                bracket_depth -= 1;
                end += 1;
            }
            b'}' if !in_quote && brace_depth > 0 => {
                brace_depth -= 1;
                end += 1;
            }
            b'"' if in_quote => {
                in_quote = false;
                end += 1;
            }
            _ => break,
        }
    }

    Span::new(span.start(), u32::try_from(end).unwrap_or(span.end()))
}

/// The whole written word the condition span `span` denotes, the closer of its
/// last fragment included: a span stops one byte short of it, whether the
/// fragment is the word (`{$x eq {}}`) or ends it (`![info exists a]`, `!${a}`).
#[must_use]
pub fn condition_word_span(source: &str, span: Span, config: tcl_lexer::LexerConfig) -> Span {
    let start = span.start();
    // The closer of a quoted or braced word is the word's, not a fragment's.
    if matches!(source.as_bytes().get(start as usize), Some(b'"' | b'{')) {
        return tcl_lexer::word_span_at(source, span);
    }
    let range = start as usize..(span.end() as usize + 1).min(source.len());
    source
        .get(range)
        .and_then(|word| {
            let commands =
                crate::segmenter::segment_commands_with_offset_and_config(word, start, config);
            crate::segmenter::written_word_span(commands.first()?.word_fragments.first()?, source)
        })
        .filter(|word| word.end() >= span.end())
        .unwrap_or_else(|| tcl_lexer::word_span_at(source, span))
}

/// Extend a statement's span over the whole source line it occupies — back to
/// the start of its indentation, and forward over its trailing newline — so
/// removing the statement removes its line rather than leaving a blank one.
///
/// Pair it with [`full_rewrite_span`] when the span came from an IR statement:
/// this only reaches past the line's edges, and a last word that is quoted,
/// braced, or bracketed leaves its closer inside the line but outside the
/// span.
///
/// Distinct from [`statement_delete_rewrite_range`], which takes the separator
/// between two statements and is bounded by where the next one starts. This
/// one does not track a successor: a statement that shares its line with
/// another command or a comment keeps its exact span, so the line survives.
#[must_use]
pub fn line_delete_span(source: &str, span: Span) -> Span {
    let bytes = source.as_bytes();
    let mut start = span.start() as usize;
    let mut end = span.end() as usize;
    if start > bytes.len() || end > bytes.len() {
        return span;
    }
    while start > 0 && matches!(bytes.get(start - 1), Some(b' ' | b'\t')) {
        start -= 1;
    }
    while matches!(bytes.get(end), Some(b' ' | b'\t')) {
        end += 1;
    }
    if start > 0 && bytes[start - 1] != b'\n' {
        return span;
    }
    end += match &bytes[end..] {
        [] => 0,
        [b'\n', ..] => 1,
        [b'\r', b'\n', ..] => 2,
        _ => return span,
    };
    Span::new(
        u32::try_from(start).unwrap_or(span.start()),
        u32::try_from(end).unwrap_or(span.end()),
    )
}

/// The edit that puts `comment` on a line of its own above the statement at
/// `stmt`. `None` where the comment is there already, where the statement does
/// not follow `{`, `;` or a line end, so a comment could change the script, or
/// where the comment holds a character that could end the script around it.
#[must_use]
pub fn comment_above(source: &str, stmt: Span, comment: &str) -> Option<(Span, String)> {
    let start = stmt.start() as usize;
    if comment.contains(['{', '}', '[', ']', '"', '\\', '\n', '\r']) {
        return None;
    }
    let before = source.get(..start)?;
    let anchor = before.trim_end_matches([' ', '\t']);
    let Some(opener) = anchor.chars().next_back() else {
        // The first statement of the document: the edit takes its first
        // character, so that it overlaps an edit of the statement.
        let first = source[start..].chars().next()?;
        let end = u32::try_from(start + first.len_utf8()).ok()?;
        return Some((Span::new(stmt.start(), end), format!("{comment}\n{first}")));
    };
    let line = &before[before.rfind('\n').map_or(0, |at| at + 1)..];
    let indent = &line[..line.len() - line.trim_start().len()];
    let mut from = anchor.len() - opener.len_utf8();
    let text = match opener {
        '\n' => {
            let above = anchor.trim_end_matches(['\r', '\n']);
            if above.ends_with('\\') || above.lines().next_back()?.trim() == comment {
                return None;
            }
            let edit = format!("{indent}{comment}\n{indent}");
            if indent.is_empty() {
                format!("\n{edit}")
            } else {
                // Leave the line end to an edit of the line above.
                from = anchor.len();
                edit
            }
        }
        '{' | ';' => format!("{opener}\n{indent}    {comment}\n{indent}    "),
        _ => return None,
    };
    let from = u32::try_from(from).ok()?;
    Some((Span::new(from, stmt.start()), text))
}

/// Compute the deletion range for a statement being removed, swallowing
/// the trailing run of whitespace plus one statement separator (`\n` /
/// `;`) so the surviving text closes up cleanly.
///
/// `cmd_span` is the full command span (exclusive end); `next_start` is
/// the byte offset of the next statement, or `None` at end-of-script (in
/// which case the command span is returned unchanged).
#[must_use]
pub fn statement_delete_rewrite_range(
    source: &str,
    cmd_span: Span,
    next_start: Option<usize>,
) -> Span {
    let Some(next) = next_start else {
        return cmd_span;
    };
    let end = cmd_span.end() as usize;
    if next <= end || next > source.len() {
        return cmd_span;
    }
    let bytes = source.as_bytes();
    let mut cursor = end;
    while cursor < next && matches!(bytes[cursor], b' ' | b'\t' | b'\r') {
        cursor += 1;
    }
    // segmentation-drift-ok: this does not find a boundary — both ends are
    // already the segmenter's (`cmd_span`, and the next command's start). It
    // only decides whether the delete may swallow the terminator between them.
    if cursor < next && matches!(bytes[cursor], b'\n' | b';') {
        cursor += 1;
        while cursor < next && matches!(bytes[cursor], b' ' | b'\t' | b'\r') {
            cursor += 1;
        }
        if cursor > end
            && let Ok(new_end) = u32::try_from(cursor)
        {
            return Span::new(cmd_span.start(), new_end);
        }
    }
    cmd_span
}

/// Extend an argv span that points at a `"…"` composite word to
/// cover the full quoted string.
///
/// A composite word like `"$a $b $c"` segments into many tokens
/// and `CommandTokens::argv[i]` holds only the representative
/// token (the opening `"`). To rewrite the *whole* string we need
/// the span to reach the closing quote — this is the span assembly
/// around [`tcl_lexer::close_quote_offset`], the shared scanner that
/// skips `\`-escapes and whole `[…]` command substitutions.
///
/// Returns the input span unchanged when the first byte isn't `"` or
/// no close quote is found, so a rewrite anchored on the result either
/// covers the whole string or does not fire. Scanning without the
/// command-substitution rule stops `"a[foo "b"]c"` at the quote
/// opening the inner `"b"`, so O129's auto-fix replaces that truncated
/// prefix and leaves `]c"` behind.
#[must_use]
pub fn full_quoted_string_span(
    source: &str,
    argv_span: Span,
    config: tcl_lexer::LexerConfig,
) -> Span {
    let Some(close) = tcl_lexer::close_quote_offset(source, argv_span.start() as usize, config)
    else {
        return argv_span;
    };
    let Ok(end) = u32::try_from(close + 1) else {
        return argv_span;
    };
    Span::new(argv_span.start(), end)
}

#[cfg(test)]
mod tests {
    #[test]
    fn line_delete_span_takes_the_indent_and_the_newline() {
        let source = "proc f {} {\n  set a 1\n  puts $b\n}";
        assert_eq!(&source[14..21], "set a 1");
        assert_eq!(
            line_delete_span(source, Span::new(14, 21)),
            Span::new(12, 22),
            "the statement's own indentation and its newline go with it",
        );
    }

    #[test]
    fn line_delete_span_at_end_of_script_keeps_the_span() {
        let source = "set a 1";
        assert_eq!(line_delete_span(source, Span::new(0, 7)), Span::new(0, 7));
    }

    #[test]
    fn line_delete_span_takes_trailing_horizontal_whitespace() {
        for ending in ["   \n", "\t \r\n"] {
            let source = format!("  set a 1{ending}  puts $a\n");
            let deleted = line_delete_span(&source, Span::new(2, 9));
            assert_eq!(
                source.get(deleted.as_range()),
                Some(&source[..9 + ending.len()])
            );
            assert_eq!(&source[deleted.end() as usize..], "  puts $a\n");
        }
    }

    #[test]
    fn line_delete_span_keeps_a_line_shared_with_another_command() {
        let source = "  puts a; set b 1\n  set c 1; # note\n";
        assert_eq!(&source[10..17], "set b 1");
        assert_eq!(
            line_delete_span(source, Span::new(10, 17)),
            Span::new(10, 17)
        );
        assert_eq!(&source[20..27], "set c 1");
        assert_eq!(
            line_delete_span(source, Span::new(20, 27)),
            Span::new(20, 27)
        );
    }

    #[test]
    fn line_delete_span_out_of_bounds_is_unchanged() {
        assert_eq!(line_delete_span("hi", Span::new(0, 9)), Span::new(0, 9));
    }

    use super::*;

    #[test]
    fn condition_word_span_includes_the_closer_of_the_last_fragment() {
        for word in [
            "{1 < 2}",
            "{$x eq {}}",
            "{}",
            "$a",
            "${a}",
            "!${a}",
            "[f]",
            "![info exists a]",
            "![f]||[g]",
            "!$a(x)",
            "![f]&&1",
            r#"![f "]"]"#,
            "\"[f]\"",
            "\"$b == 2\"",
            "\"2 == $b\"",
            "\"2 == ${b}\"",
        ] {
            let source = format!("if {word} {{}}");
            let commands = crate::segmenter::segment_commands(&source);
            let span = commands[0].argv[1].span;
            let whole = condition_word_span(&source, span, tcl_lexer::LexerConfig::default());
            assert_eq!(&source[whole.as_range()], word);
        }
    }

    #[test]
    fn a_comment_goes_above_its_statement_once() {
        let add = |source: &str| {
            let at = u32::try_from(source.find("set v").unwrap()).unwrap();
            comment_above(source, Span::new(at, at + 7), "# c").map(|(span, text)| {
                let mut out = source.to_owned();
                out.replace_range(span.as_range(), &text);
                out
            })
        };
        let lines = add("when E {\n    set v 1\n}").unwrap();
        assert_eq!(lines, "when E {\n    # c\n    set v 1\n}");
        assert_eq!(add(&lines), None);
        assert_eq!(
            add("when E { set v 1 }").unwrap(),
            "when E {\n    # c\n    set v 1 }"
        );
        assert_eq!(
            add("  a; set v 1").unwrap(),
            "  a;\n      # c\n      set v 1"
        );
        assert_eq!(add("set v 1").unwrap(), "# c\nset v 1");
        assert_eq!(add("puts [set v 1]"), None);
        assert_eq!(add("puts \"set v 1\""), None);
    }

    #[test]
    fn full_rewrite_span_balanced_span_unchanged() {
        // `[cmd]` balanced → no extension.
        let source = "foo [cmd] bar";
        assert_eq!(full_rewrite_span(source, Span::new(4, 9)), Span::new(4, 9));
    }

    #[test]
    fn full_rewrite_span_single_unclosed_bracket() {
        // `[cmd` missing the `]` → extend by 1.
        let source = "foo [cmd] bar";
        assert_eq!(full_rewrite_span(source, Span::new(4, 8)), Span::new(4, 9));
    }

    #[test]
    fn full_rewrite_span_nested_missing_two_brackets() {
        // `return [gcd $b [expr {$a % $b}]]` — span covering
        // through `}` misses both trailing `]]`.
        let source = "return [gcd $b [expr {$a % $b}]]";
        let span = Span::new(0, 30);
        let extended = full_rewrite_span(source, span);
        assert_eq!(extended, Span::new(0, 32));
        assert_eq!(
            &source[extended.start() as usize..extended.end() as usize],
            "return [gcd $b [expr {$a % $b}]]",
        );
    }

    #[test]
    fn full_rewrite_span_closes_an_expression_substitution() {
        for (source, end) in [
            ("set c $($a*$b)", 13),
            ("set c $(($a+1)*2)", 16),
            ("set c $(($a+1))", 14),
            ("set c \"x$($a*2)\"", 15),
            ("set c $(a)", 10),
        ] {
            let whole = Span::new(0, u32::try_from(source.len()).unwrap());
            assert_eq!(
                full_rewrite_span(source, Span::new(0, end)),
                whole,
                "{source}"
            );
        }
        assert_eq!(
            full_rewrite_span("puts ($(a))", Span::new(6, 10)),
            Span::new(6, 10)
        );
    }

    #[test]
    fn full_rewrite_span_unclosed_quoted_string() {
        // `"hi"` with span truncating before the closing quote.
        let source = "puts \"hi\"";
        assert_eq!(full_rewrite_span(source, Span::new(5, 8)), Span::new(5, 9),);
    }

    #[test]
    fn full_rewrite_span_ignores_brackets_inside_quotes() {
        // `"[x]"` — inside quotes, the `[` doesn't start a
        // CMD-subst so extension must not fire. Span covering
        // `"[x]` should extend only past the closing quote.
        let source = "\"[x]\"";
        assert_eq!(full_rewrite_span(source, Span::new(0, 4)), Span::new(0, 5),);
    }

    #[test]
    fn full_rewrite_span_respects_backslash_escape() {
        // `\[` is a literal `[` — doesn't open a subst.
        let source = "foo \\[ bar";
        assert_eq!(full_rewrite_span(source, Span::new(0, 6)), Span::new(0, 6));
    }

    #[test]
    fn full_rewrite_span_stops_at_non_closer() {
        // Extension only consumes matching closers, not arbitrary
        // following text.
        let source = "[cmd] extra";
        assert_eq!(full_rewrite_span(source, Span::new(0, 4)), Span::new(0, 5));
    }

    #[test]
    fn full_rewrite_span_at_eof_no_panic() {
        // Oversized span must not panic.
        assert_eq!(full_rewrite_span("hi", Span::new(0, 5)), Span::new(0, 5));
    }

    #[test]
    fn full_quoted_string_span_extends_through_close_quote() {
        let source = "puts \"$a $b $c\"";
        // Argv span points at just the opening `"` token (5..7
        // covering `"$`). Extension should reach the closing `"`.
        assert_eq!(
            full_quoted_string_span(source, Span::new(5, 7), tcl_lexer::LexerConfig::default()),
            Span::new(5, 15),
        );
    }

    #[test]
    fn full_quoted_string_span_respects_escape() {
        // `"a\"b"` — the `\"` is an escape, not the close quote.
        let source = "\"a\\\"b\"";
        assert_eq!(
            full_quoted_string_span(source, Span::new(0, 1), tcl_lexer::LexerConfig::default()),
            Span::new(0, 6),
        );
    }

    #[test]
    fn full_quoted_string_span_no_open_quote_unchanged() {
        let source = "plain";
        assert_eq!(
            full_quoted_string_span(source, Span::new(0, 3), tcl_lexer::LexerConfig::default()),
            Span::new(0, 3),
        );
    }

    #[test]
    fn full_quoted_string_span_spans_quote_inside_command_substitution() {
        // The `"b"` belongs to the substituted command, so
        // the span must reach the *final* `"` — stopping at the inner
        // quote would make O129's auto-fix replace `"a[foo "` and leave
        // `b"]c"` behind as a stray fragment.
        let source = "set x \"a[foo \"b\"]c\"";
        let span =
            full_quoted_string_span(source, Span::new(6, 8), tcl_lexer::LexerConfig::default());
        assert_eq!(
            span,
            Span::new(6, u32::try_from(source.len()).unwrap()),
            "span must cover the whole quoted word",
        );
        assert_eq!(&source[span.as_range()], "\"a[foo \"b\"]c\"");
    }

    #[test]
    fn full_quoted_string_span_spans_a_comment_inside_a_substitution() {
        // The `]` in the command-position comment is inert in C Tcl, so the
        // word closes at the final `"`.  Stopping at the quote opening the
        // inner `"b"` would give O129 a truncated rewrite span and corrupt
        // otherwise valid source.
        let source = "set x \"a[\n# ] comment\nset y \"b\"\n]c\"";
        let span =
            full_quoted_string_span(source, Span::new(6, 8), tcl_lexer::LexerConfig::default());
        assert_eq!(
            span,
            Span::new(6, u32::try_from(source.len()).unwrap()),
            "span must cover the whole multiline quoted word",
        );
    }

    #[test]
    fn full_quoted_string_span_spans_a_comment_reached_by_a_continuation() {
        // The comment is reached across a backslash-newline, which C Tcl
        // absorbs as whitespace before it looks for the `#`.  The word still
        // closes at the final `"`; anchoring on the inner `"b"` instead made
        // O129 rewrite `set y "b"` into `set y b""b"`.
        let source = "set x \"a[\n\\\n# ] comment\nset y \"b\"\n]c\"";
        let span =
            full_quoted_string_span(source, Span::new(6, 8), tcl_lexer::LexerConfig::default());
        assert_eq!(
            span,
            Span::new(6, u32::try_from(source.len()).unwrap()),
            "a line continuation must not lose command position",
        );
    }

    #[test]
    fn full_quoted_string_span_unterminated_unchanged() {
        // No close quote at all — the span is returned untouched so no
        // rewrite anchors on a guessed offset.
        let source = "puts \"abc";
        assert_eq!(
            full_quoted_string_span(source, Span::new(5, 7), tcl_lexer::LexerConfig::default()),
            Span::new(5, 7),
        );
    }

    #[test]
    fn full_rewrite_span_only_extends_as_many_closers_as_needed() {
        // Span has 1 unclosed `[` but source has 3 `]` after. We
        // should only consume 1.
        let source = "[cmd]]]";
        assert_eq!(full_rewrite_span(source, Span::new(0, 4)), Span::new(0, 5));
    }
}
