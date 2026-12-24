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

//! Completion inside a command substitution whose `]` is not written yet.
//!
//! An unclosed bracket swallows the rest of its script, so no script region
//! reaches the cursor. The request is answered over the source with the
//! missing delimiters written at the cursor; every position up to it stays.

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_lexer::{SourceImage, Span};

/// The source with the delimiters open at `cursor` closed there, and its
/// analysis. `None` when no `[` is open at the cursor.
pub(super) fn closed_at(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<(String, AnalysisResult)> {
    let (before, after) = source.split_at_checked(cursor as usize)?;
    let closers = open_closers(before);
    let bracket = closers.iter().position(|&closer| closer == ']')?;
    let input = analysis.resolved_input.as_ref()?;
    // The text after the cursor may already hold the outer delimiters, as it
    // does in an editor that writes closing quotes and braces.
    let closed = (bracket + 1..=closers.len())
        .map(|count| {
            let written: String = closers[..count].iter().collect();
            format!("{before}{written}{after}")
        })
        .find(|closed| {
            u32::try_from(closed.len()).is_ok_and(|end| {
                tcl_lexer::native_script_words_in(
                    SourceImage::document(closed),
                    Span::new(0, end),
                    input.lexer_config(),
                )
                .is_ok_and(|plan| plan.fatal_tail.is_none())
            })
        })?;
    let result = Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(&closed, analysis.resolved_profile()?.name);
    let result = if analysis.is_name_advice() {
        result.for_name_advice()
    } else {
        result
    };
    Some((closed, result))
}

/// The closing delimiters `text` still needs, innermost first. A brace that
/// `text` closes is one word; an open one is read as a script or expression.
fn open_closers(text: &str) -> Vec<char> {
    let bytes = text.as_bytes();
    let mut open = Vec::new();
    let (mut at, mut word_start, mut command_start) = (0, true, true);
    while let Some(&byte) = bytes.get(at) {
        let code = !matches!(open.last(), Some('"' | ')'));
        let (word, command) = (word_start, command_start);
        (word_start, command_start) = (false, false);
        at += 1;
        match byte {
            b'\\' => at += 1,
            b'[' => {
                open.push(']');
                (word_start, command_start) = (true, true);
            }
            b'$' => at = after_variable(bytes, at, &mut open),
            b'"' if open.last() == Some(&'"') => {
                open.pop();
            }
            b')' if open.last() == Some(&')') => {
                open.pop();
            }
            _ if !code => {}
            b']' if open.last() == Some(&']') => {
                open.pop();
            }
            b'"' if word => open.push('"'),
            b'{' if word => {
                if let Some(end) = closing_brace(bytes, at) {
                    at = end;
                } else {
                    open.push('}');
                    (word_start, command_start) = (true, true);
                }
            }
            b'#' if command => {
                while bytes.get(at).is_some_and(|&byte| byte != b'\n') {
                    at += 1 + usize::from(bytes[at] == b'\\');
                }
            }
            b'\n' | b';' => (word_start, command_start) = (true, true),
            _ if byte.is_ascii_whitespace() => (word_start, command_start) = (true, command),
            // An operand of an expression starts after an operator.
            _ => word_start = b"(,=<>!&|+-*/%?:~^".contains(&byte) && open.last() == Some(&'}'),
        }
    }
    open.reverse();
    open
}

/// The offset after the variable name that starts at `at`, opening its index.
fn after_variable(bytes: &[u8], mut at: usize, open: &mut Vec<char>) -> usize {
    if bytes.get(at) == Some(&b'{') {
        let rest = bytes.get(at..).unwrap_or_default();
        return at
            + rest
                .iter()
                .position(|&byte| byte == b'}')
                .map_or(rest.len(), |end| end + 1);
    }
    while bytes
        .get(at)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':'))
    {
        at += 1;
    }
    if bytes.get(at) == Some(&b'(') {
        open.push(')');
        at += 1;
    }
    at
}

/// The offset after the brace that closes the word whose content starts at `at`.
fn closing_brace(bytes: &[u8], mut at: usize) -> Option<usize> {
    let mut depth = 1_u32;
    while let Some(&byte) = bytes.get(at) {
        at += 1;
        match byte {
            b'\\' => at += 1,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::open_closers;

    #[test]
    fn open_delimiters_are_listed_innermost_first() {
        for (text, closers) in [
            ("puts [string le", "]"),
            ("puts \"x [string le", "]\""),
            ("puts \"$a([string le", "])\""),
            ("expr {\"$b [string le", "]\"}"),
            ("expr {$a([string le", "])}"),
            ("proc p {x} {\n    set {a[} [lindex $x", "]}"),
            ("puts [list {]} \\[ [string length x] ", "]"),
            ("# [a\nputs ${a[}", ""),
            ("puts a\"[b]", ""),
        ] {
            assert_eq!(
                open_closers(text).into_iter().collect::<String>(),
                closers,
                "{text}"
            );
        }
    }
}
