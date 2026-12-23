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

//! Token / source-range helpers for the optimiser.
//!
//! The full-command-range helper is a thin passthrough: the IR
//! statement `span` (produced by `lowering::structured`) already
//! covers the whole command, including trailing whitespace and
//! closing braces, so there is no need to re-run the lexer.
//!
//! Consumers: [`super::super::structure_elimination`] (body
//! extraction when replacing a dead if/while/for/switch with its
//! surviving branch).

use tcl_lexer::Span;

use crate::ir::{Script, Statement};

/// Return the source text enclosed by `body_span`, stripped of
/// its outer braces, leading newline, trailing whitespace, and
/// re-indented to match `stmt_span`'s column.
///
/// Extracts body text as follows:
///
/// 1. Slice `source[body_span]`.
/// 2. Strip one leading `{` and one trailing `}`.
/// 3. Strip a single leading `\n` or `\r\n`.
/// 4. Rstrip spaces / tabs / CR / LF, a line continuation that nothing follows
///    included, but not a space that a backslash makes part of a word.
/// 5. Compute the target indent from `stmt_span`'s column (bytes
///    between the start of its line and `stmt_span.start()`).
/// 6. Compute the minimum common leading whitespace of non-empty
///    body lines.
/// 7. Re-indent every line (except the first, which keeps its
///    current indent) to the target column.
///
/// A line that starts inside a word of a command in `body` keeps its
/// indentation, which is part of a string there, and takes no part in step 6.
/// A comment that ends the body is ended by a newline, or it would run on into
/// what follows the statement.
///
/// Returns an empty string for nonsense ranges or empty bodies.
#[must_use]
pub fn extract_body_text(source: &str, body: &Script, body_span: Span, stmt_span: Span) -> String {
    let mut text = reindented_body(source, body, body_span, stmt_span);
    if ends_in_comment(source, body, body_span) {
        // A comment's own last backslash would take the first newline.
        if text.ends_with('\\') {
            text.push('\n');
        }
        if !source[(stmt_span.end() as usize).min(source.len())..]
            .trim_start_matches(['}', ' ', '\t', '\r'])
            .starts_with('\n')
        {
            text.push('\n');
        }
    }
    text
}

/// Whether text after the last command of `body` holds a comment.
fn ends_in_comment(source: &str, body: &Script, body_span: Span) -> bool {
    let start = body
        .statements
        .last()
        .map_or(body_span.start(), |last| last.span().end());
    source
        .get(start as usize..body_span.end() as usize)
        .is_some_and(|tail| tail.contains('#'))
}

/// The script bodies `statement` holds as words, each with its word's span.
pub(in crate::optimiser) fn bodies_of(statement: &Statement) -> Vec<(&Script, Span)> {
    match statement {
        Statement::If {
            clauses,
            else_body,
            else_span,
            ..
        } => clauses
            .iter()
            .map(|clause| (&clause.body, clause.body_span))
            .chain(else_body.as_ref().zip(*else_span))
            .collect(),
        Statement::While {
            body, body_span, ..
        }
        | Statement::Foreach {
            body, body_span, ..
        }
        | Statement::Catch {
            body, body_span, ..
        } => vec![(body, *body_span)],
        Statement::For {
            init,
            init_span,
            next,
            next_span,
            body,
            body_span,
            ..
        } => vec![(init, *init_span), (next, *next_span), (body, *body_span)],
        Statement::Try {
            body,
            body_span,
            handlers,
            finally_body,
            finally_span,
            ..
        } => std::iter::once((body, *body_span))
            .chain(
                handlers
                    .iter()
                    .map(|handler| (&handler.body, handler.body_span)),
            )
            .chain(finally_body.as_ref().zip(*finally_span))
            .collect(),
        Statement::Switch {
            arms,
            default_body,
            default_span,
            ..
        } => arms
            .iter()
            .filter_map(|arm| arm.body.as_ref().zip(arm.body_span))
            .chain(default_body.as_ref().zip(*default_span))
            .collect(),
        _ => Vec::new(),
    }
}

/// The parts of `script`'s commands that are not themselves script bodies:
/// a newline there is part of a word.
fn word_spans(script: &Script, out: &mut Vec<Span>, depth: u32) {
    for statement in &script.statements {
        let span = statement.span();
        let mut bodies = bodies_of(statement);
        if let Statement::Switch {
            subject_span, arms, ..
        } = statement
        {
            // The arm list's own newlines only separate its elements.
            out.push(*subject_span);
            out.extend(arms.iter().map(|arm| arm.pattern_span));
            for (body, _) in bodies {
                word_spans(body, out, depth + 1);
            }
            continue;
        }
        // A body with no word of its own is recorded at the statement's span.
        if super::super::MAX_OPTIMISER_WALK_DEPTH.exceeded(depth)
            || bodies.iter().any(|(_, body)| body.start() <= span.start())
        {
            bodies.clear();
        }
        bodies.sort_by_key(|(_, body)| body.start());
        let mut from = span.start();
        for (body, body_span) in bodies {
            out.push(Span::new(from, body_span.start().max(from)));
            word_spans(body, out, depth + 1);
            from = body_span.end().max(from);
        }
        out.push(Span::new(from, span.end().max(from)));
    }
}

fn reindented_body(source: &str, body: &Script, body_span: Span, stmt_span: Span) -> String {
    let body_range = body_span.as_range();
    if body_range.end > source.len() || body_range.start > body_range.end {
        return String::new();
    }
    let mut text_start = body_range.start;
    let raw = &source[body_range];
    // The structured lowerer admits quoted scripts only when the word is
    // literal. Keep its value verbatim and terminate any final comment before
    // the statements after the original command.
    if raw.starts_with('"')
        && let Some(script) = source[tcl_lexer::word_span_at(source, body_span).as_range()]
            .strip_prefix('"')
            .and_then(|inner| inner.strip_suffix('"'))
    {
        return format!("{script}\n");
    }
    let mut text = raw;

    // Strip one level of braces. The span may stop at the body's last inner
    // character rather than on its closer, so a trailing `}` is the outer
    // closer only when the whole text is one braced word: `{for … {}}` ending
    // at the inner `}` keeps it (#2383).
    if let Some(inner) = tcl_syntax::word_rules::whole_braced_word(text) {
        text = inner;
        text_start += 1;
    } else if let Some(inner) = text.strip_prefix('{') {
        text = inner;
        text_start += 1;
    }

    // Strip a single leading newline.
    let unbroken = text
        .strip_prefix("\r\n")
        .or_else(|| text.strip_prefix('\n'))
        .unwrap_or(text);
    text_start += text.len() - unbroken.len();

    // Right-trim whitespace.
    let blank = [' ', '\t', '\r', '\n'];
    let mut trimmed = unbroken.trim_end_matches(blank);
    while (trimmed.len() - trimmed.trim_end_matches('\\').len()) % 2 == 1 {
        let after = &unbroken[trimmed.len()..];
        if after.starts_with('\n') || after.starts_with("\r\n") {
            // A continued line that is the last ends the command.
            trimmed = trimmed[..trimmed.len() - 1].trim_end_matches(blank);
        } else {
            // A space after a backslash is a character of the last word.
            trimmed = &unbroken[..trimmed.len() + usize::from(!after.is_empty())];
            break;
        }
    }
    if trimmed.is_empty() {
        return String::new();
    }

    // Target indent = byte column of stmt_span.start().
    let target_col = column_of_offset(source, stmt_span.start() as usize);
    let target_indent = " ".repeat(target_col);

    let mut words = Vec::new();
    word_spans(body, &mut words, 0);
    // Whether the line at `offset` in `trimmed` starts inside a word. A
    // backslash-newline there reads as one space however the next line is
    // indented.
    let in_word = |offset: usize| {
        let before = &trimmed[..offset.saturating_sub(1)];
        let backslashes = before.len() - before.trim_end_matches('\\').len();
        let newline = text_start + before.len();
        backslashes.is_multiple_of(2)
            && offset > 0
            && words.iter().any(|word| word.as_range().contains(&newline))
    };
    let mut lines: Vec<(&str, bool)> = Vec::new();
    let mut offset = 0;
    for line in trimmed.split('\n') {
        lines.push((line, in_word(offset)));
        offset += line.len() + 1;
    }

    // Compute the minimum common leading whitespace of non-empty
    // body lines.
    let mut min_indent: Option<usize> = None;
    for (line, _) in lines.iter().filter(|(_, in_word)| !in_word) {
        let stripped = line.trim_start_matches([' ', '\t']);
        if stripped.is_empty() {
            continue;
        }
        let leading = line.len() - stripped.len();
        min_indent = Some(match min_indent {
            Some(m) => m.min(leading),
            None => leading,
        });
    }
    let min_indent = min_indent.unwrap_or(0);

    // Re-indent.
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    for (i, (line, in_word)) in lines.iter().enumerate() {
        let stripped = line.trim_start_matches([' ', '\t']);
        if *in_word {
            out.push((*line).to_owned());
        } else if stripped.is_empty() {
            out.push(String::new());
        } else if i == 0 {
            out.push(line[min_indent.min(line.len())..].to_owned());
        } else {
            let dedented = &line[min_indent.min(line.len())..];
            out.push(format!("{target_indent}{dedented}"));
        }
    }
    out.join("\n")
}

/// Column (byte offset into its line) of `offset` within
/// `source`. Used to compute target-indent for
/// [`extract_body_text`].
#[must_use]
pub fn column_of_offset(source: &str, offset: usize) -> usize {
    let clamped = offset.min(source.len());
    let prefix = &source[..clamped];
    match prefix.rfind('\n') {
        Some(nl) => clamped - (nl + 1),
        None => clamped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_simple_cases() {
        assert_eq!(column_of_offset("abcdef", 3), 3);
        assert_eq!(column_of_offset("abc\ndef", 4), 0);
        assert_eq!(column_of_offset("abc\ndef", 6), 2);
        assert_eq!(column_of_offset("ab\ncd\nef", 7), 1);
        // Offset past end clamps.
        assert_eq!(column_of_offset("abc", 100), 3);
    }

    #[test]
    fn extract_body_text_strips_braces_and_newlines() {
        let source = "if {1} {\n    puts hi\n}";
        // len=22. Body span covers `{\n    puts hi\n}` → 7..22.
        let body_span = Span::new(7, 22);
        // stmt_span starts at col 0 → target indent "".
        let stmt_span = Span::new(0, 22);
        let out = extract_body_text(source, &Script::new(), body_span, stmt_span);
        assert_eq!(out, "puts hi");
    }

    /// #2383: a body span ending on its last inner `}` keeps that brace.
    #[test]
    fn extract_body_text_keeps_an_inner_closing_brace() {
        let source = "if {$c} {for {set j 0} {$j < 3} {incr j} {}}";
        let stmt_span = Span::new(0, u32::try_from(source.len()).unwrap());
        let expected = "for {set j 0} {$j < 3} {incr j} {}";
        for end in [source.len() - 1, source.len()] {
            let body_span = Span::new(8, u32::try_from(end).unwrap());
            assert_eq!(
                extract_body_text(source, &Script::new(), body_span, stmt_span),
                expected
            );
        }
    }

    #[test]
    fn extract_body_text_preserves_multi_line_and_reindents() {
        let source = "    while {1} {\n        a\n        b\n    }";
        let body_span = Span::new(14, u32::try_from(source.len()).unwrap());
        let stmt_span = Span::new(4, u32::try_from(source.len()).unwrap());
        let out = extract_body_text(source, &Script::new(), body_span, stmt_span);
        // Target indent = 4 spaces; min body indent = 8; each
        // subsequent line loses 4 cols of indent (from 8 → 4).
        assert_eq!(out, "a\n    b");
    }

    fn unwrapped(source: &str) -> String {
        let registry = tcl_registry::CommandRegistry::build_default();
        let unit = crate::compilation_unit::CompilationUnit::build_for(source, &registry, false);
        let Some(Statement::If { span, clauses, .. }) = unit.ir_module.top_level.statements.first()
        else {
            panic!("an `if` first in {source}");
        };
        extract_body_text(source, &clauses[0].body, clauses[0].body_span, *span)
    }

    #[test]
    fn extract_body_text_keeps_the_lines_of_a_string() {
        let source = "if {$c} {\n    set s \"a\n    b\"\n    if {$d} {\n        set l {\n    x}\n    }\n    puts a \\\n        b\n}\n";
        assert_eq!(
            unwrapped(source),
            "set s \"a\n    b\"\nif {$d} {\n    set l {\n    x}\n}\nputs a \\\n    b"
        );
    }

    #[test]
    fn extract_body_text_ends_a_final_comment() {
        assert_eq!(unwrapped("if {$c} {f; # n}; g"), "f; # n\n");
        assert_eq!(unwrapped("if {$c} {# n}; g"), "# n\n");
        assert_eq!(unwrapped("if {$c} {f; # n}\ng"), "f; # n");
        assert_eq!(unwrapped("if {$c} {f #n}; g"), "f #n");
    }

    #[test]
    fn extract_body_text_empty_for_whitespace_only_body() {
        let source = "if {0} { \n  \n }";
        let body_span = Span::new(7, u32::try_from(source.len()).unwrap());
        let stmt_span = Span::new(0, u32::try_from(source.len()).unwrap());
        let out = extract_body_text(source, &Script::new(), body_span, stmt_span);
        assert!(out.is_empty());
    }

    #[test]
    fn extract_body_text_handles_out_of_bounds_span() {
        let out = extract_body_text("hi", &Script::new(), Span::new(5, 10), Span::new(0, 2));
        assert!(out.is_empty());
    }
}
