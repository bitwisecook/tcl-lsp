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

use std::borrow::Cow;

use rustc_hash::FxHashSet;
use tcl_compiler::brace_edit::written_span;
use tcl_lexer::{LexerConfig, TokenType};
use tcl_registry::CommandRegistry;

use super::{RefactorEdit, Refactoring, find_command_at};
use crate::code_actions::ActionKind;

/// Choose a variable name no word of the source spells, so the assignment
/// cannot overwrite an existing variable. One pass over the source collects
/// both the exact spelling and its `_N` siblings.
fn available_variable_name<'a>(source: &str, name: &'a str) -> Option<Cow<'a, str>> {
    if !tcl_syntax::naming::is_bare_var_name(name) {
        return None;
    }
    let is_name_byte = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let bytes = source.as_bytes();
    let mut taken = false;
    let mut used = FxHashSet::default();
    for (start, _) in source.match_indices(name) {
        if start > 0 && is_name_byte(bytes[start - 1]) {
            continue;
        }
        let tail = &source[start + name.len()..];
        let word = tail.bytes().take_while(|&byte| is_name_byte(byte)).count();
        if word == 0 {
            taken = true;
        } else if let Some(Ok(suffix)) = tail[..word].strip_prefix('_').map(str::parse::<u32>) {
            used.insert(suffix);
        }
    }
    if !taken {
        return Some(name.into());
    }
    // A qualified name was chosen explicitly. Preserve that identity.
    if name.contains("::") {
        return None;
    }
    let last = u32::try_from(used.len()).ok()?.checked_add(2)?;
    let suffix = (2..=last).find(|suffix| !used.contains(suffix))?;
    Some(format!("{name}_{suffix}").into())
}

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
    let argument = command.word_fragments.iter().position(|fragments| {
        written_span(fragments, source, config)
            .is_some_and(|span| span.start() == start_off && span.end() == end_off)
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

    let var_name = available_variable_name(source, var_name)?;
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

    /// An assignment between the clauses of a `switch` would be a clause.
    #[test]
    fn an_assignment_stays_inside_the_clause_that_uses_it() {
        assert_eq!(
            run("switch $a {b {puts [f]} c {puts n}}", 19, 22, "v").as_deref(),
            Some("switch $a {b {set v [f]; puts $v} c {puts n}}")
        );
        assert_eq!(run("switch $a {b {puts y} c {puts n}}", 13, 21, "v"), None);
    }

    /// The last bracket of `![f x]` is part of the word.
    #[test]
    fn a_word_of_several_parts_is_taken_whole() {
        let source = "if ![f x] {puts y}";
        assert_eq!(run(source, 3, 8, "v"), None);
        assert_eq!(
            run(source, 3, 9, "v").as_deref(),
            Some("set v ![f x]\nif $v {puts y}")
        );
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
    fn generated_name_avoids_only_whole_word_spellings_2635() {
        // `length` and `results` are other names; `len` and `result_2` are taken.
        assert_eq!(
            run("puts [string length x]", 5, 22, "len").as_deref(),
            Some("set len [string length x]\nputs $len"),
        );
        assert_eq!(
            run(
                "set results 1; set result_2 2; puts [incr results]",
                36,
                50,
                "result"
            )
            .as_deref(),
            Some("set results 1; set result_2 2; set result [incr results]; puts $result"),
        );
        assert_eq!(
            run(
                "set result 1; set result_2 2; puts [incr result]",
                35,
                48,
                "result"
            )
            .as_deref(),
            Some("set result 1; set result_2 2; set result_3 [incr result]; puts $result_3"),
        );
        assert!(run("set ::a::b 1; puts [incr x]", 19, 27, "::a::b").is_none());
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
