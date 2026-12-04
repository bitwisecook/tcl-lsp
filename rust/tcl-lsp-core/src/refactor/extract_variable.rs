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

//! Extract variable — replace a selected expression with a named
//! variable.

use tcl_compiler::segmenter::has_exactly_one_command_with_config;
use tcl_lexer::{LexerConfig, TokenType, word_span_at};
use tcl_registry::CommandRegistry;

use super::{RefactorEdit, Refactoring, find_command_at};
use crate::code_actions::ActionKind;

/// Whitespace-delimited binary operators that mark an arithmetic /
/// logical expression which must be wrapped in `[expr { … }]` so the
/// resulting `set` stays a valid two-argument call.
///
/// Derived from `tcl_syntax::expr::operators::ALL_BIN_OPS`, every entry of
/// which is by construction a genuine infix binary operator, so the set
/// covers the bitwise / shift symbols (`<<`/`>>`/`&`/`|`/`^`), the TIP 461
/// string-ordering words (`lt`/`le`/`gt`/`ge`), and the iRules word
/// operators (`contains`/`starts_with`/…). Missing one is not a missed
/// suggestion: extracting `$a << 2` unwrapped writes `set myvar $a << 2`,
/// a four-argument `set`, which is a Tcl runtime error.
fn expr_op_spellings() -> &'static [&'static str] {
    static OPS: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    OPS.get_or_init(|| {
        tcl_syntax::expr::operators::ALL_BIN_OPS
            .iter()
            .map(|op| op.spec().spelling)
            .collect()
    })
}

/// `true` when `text` contains a whitespace-delimited binary operator
/// outside of a quoted string or a nested `(…)`/`{…}`/`[…]` substitution.
///
/// A whitespace-delimited operator has a single whitespace byte on each
/// side (`\s OP \s`); this scans for ` OP ` with single ASCII spaces,
/// skipping any byte range inside a `"…"` word or inside nested
/// brackets/braces/parens. The quote check is what keeps an ordinary
/// string selection like `"salt and pepper"` from matching the iRules
/// `and` word operator and being wrapped in `[expr {…}]`, which fails at
/// runtime because `"salt"` is not a valid `expr` bareword.
fn looks_like_expr(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut in_quotes = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if i + 1 < bytes.len() => {
                i += 2;
                continue;
            }
            b'"' => in_quotes = !in_quotes,
            b'(' | b'{' | b'[' if !in_quotes => depth += 1,
            b')' | b'}' | b']' if !in_quotes => depth -= 1,
            b' ' if !in_quotes && depth == 0 => {
                let rest = &text[i + 1..];
                let hit = expr_op_spellings().iter().any(|op| {
                    rest.strip_prefix(op)
                        .is_some_and(|after| after.starts_with(' '))
                });
                if hit {
                    return true;
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// `true` when `selected` holds more than one command.
///
/// A `set` takes a single value word, so extracting two commands would
/// build `set result set x 1` and drop the rest of the selection into the
/// assignment. Command boundaries come from the segmenter, which owns
/// where a Tcl command ends.
fn spans_multiple_commands(selected: &str, config: LexerConfig) -> bool {
    !has_exactly_one_command_with_config(selected, config)
}

/// Extract the selection `[start_off, end_off)` into a `set` assignment.
///
/// Returns `None` when the selection is empty, only whitespace, or spans
/// more than one command. `start_off` and `end_off` are byte offsets into
/// `source`. The registry identifies nested script bodies.
#[must_use]
pub fn extract_variable(
    source: &str,
    start_off: u32,
    end_off: u32,
    var_name: &str,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Option<Refactoring> {
    if end_off <= start_off {
        return None;
    }
    let selected = source.get(start_off as usize..end_off as usize)?;
    if selected.trim().is_empty() || spans_multiple_commands(selected, config) {
        return None;
    }

    let selection_start =
        start_off + u32::try_from(selected.len() - selected.trim_start().len()).ok()?;
    let command = find_command_at(source, selection_start, None, registry, config)?;
    // A replacement inside a braced word would be literal variable syntax.
    if command.argv.iter().any(|token| {
        if token.kind != TokenType::Str {
            return false;
        }
        let word = word_span_at(source, token.span);
        start_off < word.end()
            && word.start() < end_off
            && (word.start() < start_off || end_off < word.end())
    }) {
        return None;
    }
    let command_start = command.span.start();

    // A bare operator expression (`$a * $b`) is not a valid value word
    // for `set` — wrap it in `[expr { … }]`.  A selection that is already
    // a command substitution (`[cmd …]`) or a single word is kept
    // verbatim.
    let stripped = selected.trim();
    let value = if !stripped.starts_with('[') && looks_like_expr(stripped) {
        format!("[expr {{{stripped}}}]")
    } else {
        selected.to_owned()
    };
    let before = source.get(..command_start as usize)?;
    let line_start = before.rfind('\n').map_or(0, |nl| nl + 1);
    let prefix = &before[line_start..];
    // Put the assignment in the same script and execution path as the use.
    let (insertion, assignment) = if prefix.trim().is_empty() {
        (
            u32::try_from(line_start).ok()?,
            format!("{prefix}set {var_name} {value}\n"),
        )
    } else {
        (command_start, format!("set {var_name} {value}; "))
    };
    let edits = vec![
        RefactorEdit {
            start: insertion,
            end: insertion,
            new_text: assignment,
        },
        RefactorEdit {
            start: start_off,
            end: end_off,
            new_text: format!("${var_name}"),
        },
    ];

    Some(Refactoring {
        title: format!("Extract into variable '${var_name}'"),
        edits,
        kind: ActionKind::RefactorExtract,
        data_group: None,
        disabled: None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::test_registry;
    use super::*;

    fn run(source: &str, start: u32, end: u32, name: &str) -> Option<String> {
        let registry = test_registry();
        extract_variable(source, start, end, name, &registry, LexerConfig::default())
            .map(|r| r.apply(source))
    }

    #[test]
    fn extract_command_substitution() {
        let source = "set x [string length $name]";
        // selection of `[string length $name]` (cols 6..27, all ASCII).
        let applied = run(source, 6, 27, "len").expect("result");
        assert!(
            applied.contains("set len [string length $name]"),
            "{applied:?}"
        );
        assert!(applied.contains("$len"), "{applied:?}");
    }

    #[test]
    fn title_carries_custom_name() {
        let source = "puts [expr {$a + $b}]";
        let registry = test_registry();
        let r = extract_variable(source, 5, 20, "total", &registry, LexerConfig::default())
            .expect("result");
        assert!(r.title.contains("total"));
    }

    #[test]
    fn multi_command_selection_returns_none() {
        let source = "set x 0\nset x 1\nputs $x\nputs \"after=$x\"";
        assert!(run(source, 8, 23, "result").is_none());
        // A `;` separator is the same shape on one line.
        assert!(run("set a 1; set b 2", 0, 16, "result").is_none());
        // FP-guard: a newline inside a braced word is still one command.
        assert!(run("puts [expr {1 +\n2}]", 5, 19, "total").is_some());
        // FP-guard: one command plus its trailing newline is one command.
        assert!(run("proc f {} {\n    return $x\n}\n", 12, 26, "result").is_some());
    }

    #[test]
    fn empty_selection_returns_none() {
        assert!(run("set x 42", 0, 0, "result").is_none());
    }

    #[test]
    fn whitespace_selection_returns_none() {
        // "set x    42" — cols 5..9 is the run of spaces.
        assert!(run("set x    42", 5, 9, "ws").is_none());
    }

    #[test]
    fn bare_expression_is_wrapped_in_expr() {
        let source = "puts $a + $b";
        let registry = test_registry();
        let r = extract_variable(source, 5, 12, "sum", &registry, LexerConfig::default())
            .expect("result");
        let applied = r.apply(source);
        assert!(applied.contains("set sum [expr {$a + $b}]"), "{applied:?}");
    }

    /// Issue #983/#986: `EXPR_OPS` used to be a hand-typed 17-entry list
    /// missing every bitwise/shift symbol and every TIP 461 string-ordering
    /// word — a genuinely broken (not just suboptimal) output, since the
    /// unwrapped `set myvar $a << $b` is a 4-argument `set` call (a Tcl
    /// runtime error, `set` takes 1 or 2 args).
    #[test]
    fn bitwise_and_tip461_expressions_are_wrapped_in_expr() {
        let registry = test_registry();
        let r = extract_variable(
            "puts $a << $b",
            5,
            13,
            "shifted",
            &registry,
            LexerConfig::default(),
        )
        .expect("result");
        assert!(
            r.apply("puts $a << $b")
                .contains("set shifted [expr {$a << $b}]"),
            "{:?}",
            r.apply("puts $a << $b")
        );

        let r2 = extract_variable(
            "puts $a lt $b",
            5,
            13,
            "ordered",
            &registry,
            LexerConfig::default(),
        )
        .expect("result");
        assert!(
            r2.apply("puts $a lt $b")
                .contains("set ordered [expr {$a lt $b}]"),
            "{:?}",
            r2.apply("puts $a lt $b")
        );
    }

    /// `expr_op_spellings()` includes the
    /// iRules word operators (`and`/`or`/`contains`/…), and an ordinary
    /// quoted string containing one of those words as English prose must
    /// NOT be mistaken for a real operator token — `set myvar "salt and
    /// pepper"` is already valid, wrapping it in `expr {…}` breaks it.
    #[test]
    fn quoted_string_containing_operator_words_is_not_wrapped_in_expr() {
        let source = r#"puts "salt and pepper""#;
        let registry = test_registry();
        let r = extract_variable(
            source,
            5,
            22,
            "seasoning",
            &registry,
            LexerConfig::default(),
        )
        .expect("result");
        let applied = r.apply(source);
        assert!(
            applied.contains(r#"set seasoning "salt and pepper""#),
            "{applied:?}"
        );
        assert!(!applied.contains("[expr"), "{applied:?}");
    }

    /// A word-operator spelling nested inside a brace-quoted argument
    /// (depth > 0) is not a real top-level operator token — a plain
    /// command call like `helper {a and b} $x` must not be wrapped in
    /// `expr {…}` just because "and" appears somewhere inside its braces.
    #[test]
    fn braced_word_operator_at_nonzero_depth_does_not_trigger_expr_wrap() {
        let source = "puts helper {a and b} $x";
        let registry = test_registry();
        // selection of `helper {a and b} $x` (cols 5..24).
        let r = extract_variable(source, 5, 24, "result", &registry, LexerConfig::default())
            .expect("result");
        let applied = r.apply(source);
        assert!(
            applied.contains("set result helper {a and b} $x"),
            "{applied:?}"
        );
        assert!(!applied.contains("[expr"), "{applied:?}");
    }
}
