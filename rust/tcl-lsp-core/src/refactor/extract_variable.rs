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

use tcl_lexer::{LexerConfig, TokenType, word_span_at};
use tcl_registry::CommandRegistry;

use super::{RefactorEdit, Refactoring, find_command_at};
use crate::code_actions::ActionKind;

/// Extract one complete argument word into an assignment in its own script.
/// The argument must be evaluated before any other substituted word.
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
    let value = source.get(start_off as usize..end_off as usize)?;
    let command = find_command_at(source, start_off, None, registry, config)?;
    let argument = command.argv.iter().position(|token| {
        let span = word_span_at(source, token.span);
        span.start() == start_off && span.end() == end_off
    })?;
    if argument == 0
        || command.is_partial
        || command.expand_word.is_some()
        || command.word_fragments[..argument]
            .iter()
            .flatten()
            .any(|fragment| !matches!(fragment.token.kind, TokenType::Str | TokenType::Esc))
    {
        return None;
    }

    let command_start = command.span.start();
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
        let r = extract_variable(source, 5, 21, "total", &registry, LexerConfig::default())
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
        // #2635: the old whole-command extraction emits a malformed `set`.
        // Tcl 8.6 and 9.0 require `set varName ?newValue?`.
        assert!(run("proc f {} {\n    return $x\n}\n", 12, 26, "result").is_none());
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
    fn operator_spelling_does_not_make_multiple_words_an_expression() {
        // #2635: Tcl 8.6 and 9.0 return `1 + 2` for `list 1 + 2`.
        // Evaluating `[expr {1 + 2}]` first changes the result to `3`.
        for source in ["list 1 + 2", "list 1 << 2", "list 1 lt 2"] {
            assert!(run(source, 5, u32::try_from(source.len()).unwrap(), "result").is_none());
        }
    }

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

    #[test]
    fn multiword_selection_with_a_braced_argument_is_rejected() {
        // #2635: Tcl 8.6 and 9.0 reject `set result helper {a and b} $x`
        // with `wrong # args: should be "set varName ?newValue?"`.
        let source = "list helper {a and b} $x";
        assert!(run(source, 5, 24, "result").is_none());
    }

    #[test]
    fn does_not_move_a_word_past_an_earlier_substitution() {
        let source = "list [incr i] [incr i]";
        assert!(run(source, 14, 22, "result").is_none());
    }
}
