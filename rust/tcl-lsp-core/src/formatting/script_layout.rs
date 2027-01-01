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

//! The blanks of a script that its words do not own.
//!
//! The formatter lays out text it has already built: it joins continued
//! lines, splits long ones and trims line ends. A blank is layout only
//! where the lexer reads it as a separator; inside a word it is data. The
//! commands of a bare `[…]` are read the same way.

use std::borrow::Cow;
use std::ops::Range;

use tcl_lexer::{Lexer, LexerConfig, SourceMap, Token, TokenType};

/// `[…]` nested deeper than this keeps its text.
const MAX_NESTING: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(128);

/// A token of a script, or of a command substitution in it.
struct Placed {
    kind: TokenType,
    /// Its bytes in the whole text, delimiters included.
    span: Range<usize>,
    /// How many `[…]` enclose it.
    depth: u32,
    /// It is in a `"…"` word, or in a command one runs.
    quoted: bool,
}

/// The tokens of `text`, those of each command substitution in its place.
/// `None` where the text does not tokenise.
fn placed_tokens(text: &str, config: LexerConfig) -> Option<Vec<Placed>> {
    let mut out = Vec::new();
    place(text, config, (0, 0, false), &mut out)?;
    Some(out)
}

fn place(
    script: &str,
    config: LexerConfig,
    (base, depth, quoted): (usize, u32, bool),
    out: &mut Vec<Placed>,
) -> Option<()> {
    let sm = SourceMap::new(script);
    let tokens = Lexer::with_source_map(SourceMap::new(script), config)
        .tokenise_all()
        .ok()?;
    let mut word_quoted = false;
    let mut previous = TokenType::Eol;
    for token in tokens {
        if token.kind == TokenType::Eof {
            break;
        }
        word_quoted = match previous {
            _ if matches!(token.kind, TokenType::Sep | TokenType::Eol) => false,
            TokenType::Sep | TokenType::Eol => opens_quoted(script, token),
            TokenType::Expand => word_quoted || opens_quoted(script, token),
            _ => word_quoted,
        };
        previous = token.kind;
        let quoted = quoted || word_quoted;
        let start = token.span.start() as usize;
        if token.kind == TokenType::Cmd && !MAX_NESTING.exceeded(depth) {
            let inner = base + start + usize::from(token.content_offset);
            place(
                sm.token_text(token),
                config,
                (inner, depth + 1, quoted),
                out,
            )?;
            continue;
        }
        out.push(Placed {
            kind: token.kind,
            span: base + start..base + token.span.end() as usize,
            depth,
            quoted,
        });
    }
    Some(())
}

/// The tokens of `script`. `None` where it does not tokenise, or where a quote,
/// brace or bracket in it is not closed: Tcl refuses such a script when it
/// gets there, and any other spelling of it could run.
pub(crate) fn closed_tokens(script: &str, config: LexerConfig) -> Option<Vec<Token>> {
    let (tokens, warnings) = Lexer::with_config(script, config)
        .tokenise_all_with_warnings()
        .ok()?;
    let unclosed = |message: &str| {
        message != tcl_lexer::EXTRA_AFTER_CLOSE_QUOTE
            && message != tcl_lexer::EXTRA_AFTER_CLOSE_BRACE
    };
    (!warnings.iter().any(|warning| unclosed(&warning.message))).then_some(tokens)
}

/// Whether `token`, the first of a word or the one after its `{*}`, opens a
/// `"…"` word.
pub(super) fn opens_quoted(script: &str, token: Token) -> bool {
    script.as_bytes().get(token.span.start() as usize) == Some(&b'"')
}

/// `script`, the text of a `[…]`, with each backslash-newline between two
/// words as one space. One in a word stays: the blanks before it are data.
pub(super) fn join_continued_lines(script: &str, config: LexerConfig) -> Cow<'_, str> {
    if !script.contains("\\\n") && !script.contains("\\\r\n") {
        return Cow::Borrowed(script);
    }
    let Some(tokens) = placed_tokens(script, config) else {
        return Cow::Borrowed(script);
    };
    let mut out = String::with_capacity(script.len());
    let mut copied = 0;
    // The blanks before a backslash-newline are a separator of their own.
    let separators = tokens.chunk_by(|left, right| {
        left.kind == TokenType::Sep
            && right.kind == TokenType::Sep
            && left.span.end == right.span.start
    });
    for run in separators.filter(|run| run[0].kind == TokenType::Sep) {
        let (start, end) = (run[0].span.start, run[run.len() - 1].span.end);
        out.push_str(&script[copied..start]);
        out.push_str(
            &tcl_syntax::backslash::collapse_separator_continuations_str(&script[start..end]),
        );
        copied = end;
    }
    out.push_str(&script[copied..]);
    Cow::Owned(out)
}

/// Blanks between two words of a script, or of a command substitution in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Separator {
    pub(super) span: Range<usize>,
    /// How many `[…]` enclose it.
    pub(super) depth: u32,
}

/// The separators of `text`, a backslash-newline with the blanks around it as
/// one of them. Those in a `"…"` word aren't there. `None` where the text does
/// not tokenise.
pub(super) fn separators(text: &str, config: LexerConfig) -> Option<Vec<Separator>> {
    let mut out: Vec<Separator> = Vec::new();
    for token in placed_tokens(text, config)? {
        if token.kind != TokenType::Sep || token.quoted {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.span.end == token.span.start && last.depth == token.depth => {
                last.span.end = token.span.end;
            }
            _ => out.push(Separator {
                span: token.span,
                depth: token.depth,
            }),
        }
    }
    Some(out)
}

/// Whether `left` and `right` have the same words, in the same `[…]`. Only the
/// blanks between them may differ.
pub(super) fn same_words(left: &str, right: &str, config: LexerConfig) -> bool {
    let words = |text: &str| {
        let text = text.trim_start();
        let mut from = (0, 0);
        let mut words = Vec::new();
        for separator in separators(text, config)? {
            words.push((text[from.0..separator.span.start].to_owned(), from.1));
            from = (separator.span.end, separator.depth);
        }
        words.push((text[from.0..].to_owned(), from.1));
        Some(words)
    };
    words(left).is_some_and(|words_left| words(right) == Some(words_left))
}

/// Each space of `line` that separates two words, with the number of `[…]`
/// around it. A backslash-newline may stand there instead.
pub(super) fn separator_spaces(line: &str, config: LexerConfig) -> Vec<(usize, u32)> {
    placed_tokens(line, config)
        .unwrap_or_default()
        .into_iter()
        .filter(|token| token.kind == TokenType::Sep && !token.quoted)
        .filter(|token| !line[token.span.clone()].contains('\n'))
        .flat_map(|token| {
            let blanks = line[token.span.clone()].bytes().enumerate();
            blanks
                .filter(|&(_, byte)| byte == b' ')
                .map(|(at, _)| (token.span.start + at, token.depth))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// `text` without the blanks at its end. One that a backslash escapes stays:
/// without it the backslash would continue the line.
pub(super) fn trim_end_blanks(text: &str) -> &str {
    let end = text.trim_end().len();
    let backslashes = text[..end].bytes().rev().take_while(|b| *b == b'\\');
    let escaped = text[end..]
        .chars()
        .next()
        .filter(|_| backslashes.count() % 2 == 1);
    &text[..end + escaped.map_or(0, char::len_utf8)]
}

/// `text` with the blanks at the end of each line trimmed, but for those a
/// word holds. A text that does not tokenise is left as it is.
pub(super) fn trim_line_ends(text: &str, config: LexerConfig) -> String {
    let Some(tokens) = placed_tokens(text, config) else {
        return text.to_owned();
    };
    let mut words = tokens
        .into_iter()
        .filter(|token| {
            !matches!(
                token.kind,
                TokenType::Sep | TokenType::Eol | TokenType::Comment
            )
        })
        .map(|token| token.span)
        .peekable();
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    for line in text.split('\n') {
        if start > 0 {
            out.push('\n');
        }
        let trimmed = trim_end_blanks(line);
        let blanks = start + trimmed.len();
        while words.next_if(|word| word.end <= blanks).is_some() {}
        let data = words
            .peek()
            .filter(|word| word.start <= blanks)
            .map_or(blanks, |word| word.end.min(start + line.len()));
        out.push_str(&text[start..data]);
        start += line.len() + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> LexerConfig {
        super::super::FormatterConfig::default().lexer_config()
    }

    #[test]
    fn a_continued_line_is_joined_between_words_only_3596() {
        for (script, joined) in [
            ("a \\\n  b", "a b"),
            ("a \"x  \\\n y\" \\\n b", "a \"x  \\\n y\" b"),
            ("a {x  \\\n y} [b \\\n c]", "a {x  \\\n y} [b c]"),
            ("a \"[b \\\n c]\"", "a \"[b c]\""),
        ] {
            assert_eq!(join_continued_lines(script, config()), joined);
        }
    }

    #[test]
    fn only_the_blanks_between_words_may_differ() {
        for (left, right, same) in [
            ("a  b [c   d]", "  a b [c d]", true),
            ("a \\\n  b", "a b", true),
            ("a   b ;# c  d", "a b ;# c  d", true),
            ("set h ello", "set hello", false),
            ("a {b  c}", "a {b c}", false),
            (r#"a "b  c""#, r#"a "b c""#, false),
            ("a ;# b  c", "a ;# b c", false),
            ("a [b c]", "a [b] c", false),
            ("a b", "a b c", false),
        ] {
            assert_eq!(same_words(left, right, config()), same, "{left} | {right}");
        }
    }

    #[test]
    fn only_a_separator_is_a_place_to_split_3596() {
        for (line, spaces) in [
            ("a b [c d]", vec![(1, 0), (3, 0), (6, 1)]),
            (r#"a x"y "b c""#, vec![(1, 0), (5, 0)]),
            (r#"a "b [c "d e"] f""#, vec![(1, 0)]),
            (
                r#"a "b" "" [c "d" e]"#,
                vec![(1, 0), (5, 0), (8, 0), (11, 1), (15, 1)],
            ),
            (r"a $b(c d) {e f} g\ h", vec![(1, 0), (9, 0), (15, 0)]),
        ] {
            assert_eq!(separator_spaces(line, config()), spaces, "{line}");
        }
    }

    #[test]
    fn a_blank_in_a_word_is_not_trimmed_3596() {
        for (text, trimmed) in [
            ("a 1   \nb 2  ", "a 1\nb 2"),
            ("a b\\  \nc", "a b\\ \nc"),
            ("# a \\  \nc", "# a \\ \nc"),
            ("a x\"y  \nb \"c  \nd\"  \n", "a x\"y\nb \"c  \nd\"\n"),
            ("a {b  \n}  \n", "a {b  \n}\n"),
            ("a [b  \nc]  \n", "a [b\nc]\n"),
        ] {
            assert_eq!(trim_line_ends(text, config()), trimmed, "{text}");
        }
    }
}
