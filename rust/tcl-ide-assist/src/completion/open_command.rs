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

//! Completion inside a command substitution whose `]`, or a body whose `}`, is
//! not written yet.
//!
//! An unclosed delimiter swallows the rest of its script, so no script region
//! reaches the cursor. The request is answered over the source with the
//! missing delimiters written at the cursor; every position up to it stays.

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_lexer::{
    Lexer, LexerConfig, ParseCut, ParseIssueKind, SourceImage, Span, group_commands, parse_cuts_in,
};

/// The source with the delimiters open at `cursor` closed there, and its
/// analysis. `None` when no `[` is open at the cursor and the source is complete,
/// or when `analysis` is of another text.
pub(super) fn closed_at(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<(String, AnalysisResult)> {
    let (before, after) = source.split_at_checked(cursor as usize)?;
    let input = analysis.resolved_input.as_ref()?;
    let analysed = analysis.retained_command_realm()?.original_source_image()?;
    // An analysis of older text answers nothing.
    (analysed.bytes() == source.as_bytes()).then_some(())?;
    let closers = open_closers(before, input.lexer_config());
    // The text after the cursor may already hold the outer delimiters, as it
    // does in an editor that writes closing quotes and braces.
    let parses = |closed: &str| {
        u32::try_from(closed.len()).is_ok_and(|end| {
            tcl_lexer::native_script_words_in(
                SourceImage::document(closed),
                Span::new(0, end),
                input.lexer_config(),
            )
            .is_ok_and(|plan| plan.fatal_tail.is_none())
        })
    };
    let first = match closers.iter().position(|&closer| closer == ']') {
        Some(bracket) => bracket + 1,
        None if parses(source) => return None,
        None => 1,
    };
    let written = |count: usize| {
        let written: String = closers[..count].iter().collect();
        format!("{before}{written}{after}")
    };
    let counts = first..=closers.len();
    // A bracket left open inside a braced body is no error of the script around
    // it, so prefer the count whose other delimiters the text after can supply.
    let closed = counts
        .clone()
        .filter(|&count| supplies(after, &closers[count..]))
        .chain(counts)
        .map(written)
        .find(|closed| parses(closed))?;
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

/// Whether `closers` occur in `text` in that order.
fn supplies(text: &str, closers: &[char]) -> bool {
    let mut chars = text.chars();
    closers
        .iter()
        .all(|closer| chars.any(|character| character == *closer))
}

/// The closing delimiters `text` still needs, innermost first. A brace word
/// that stays open is read as a script; an expression's operands lex alike.
fn open_closers(text: &str, config: LexerConfig) -> Vec<char> {
    let mut closed = text.to_owned();
    let mut closers = Vec::new();
    while let Some(cut) = last_command_cut(&closed, config) {
        let added = match cut.kind {
            ParseIssueKind::MissingBrace => {
                let inner = closed.get(cut.term as usize + 1..).unwrap_or_default();
                let mut added = open_closers(inner, config.nested());
                added.push('}');
                added
            }
            ParseIssueKind::MissingVariableBrace => vec!['}'],
            ParseIssueKind::MissingBracket => vec![']'],
            ParseIssueKind::MissingQuote => vec!['"'],
            ParseIssueKind::MissingArrayIndexParenthesis
            | ParseIssueKind::MissingParenthesis
            | ParseIssueKind::MissingExpressionParenthesis => vec![')'],
            ParseIssueKind::InvalidArrayIndexCharacter
            | ParseIssueKind::ExtraAfterQuote
            | ParseIssueKind::ExtraAfterBrace => break,
        };
        closed.extend(&added);
        closers.extend(added);
    }
    closers
}

/// Where the last command of `text` stops parsing. An error in an earlier
/// command leaves no delimiter open at the end.
fn last_command_cut(text: &str, config: LexerConfig) -> Option<ParseCut> {
    let tokens = Lexer::with_config(text, config).tokenise_all().ok()?;
    let commands = group_commands(&tokens, text, config);
    parse_cuts_in(&commands, &tokens, text, config)
        .ok()?
        .pop()
        .filter(|cut| cut.command + 1 == commands.len())
}

#[cfg(test)]
mod tests {
    use super::{LexerConfig, open_closers, supplies};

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
                open_closers(text, LexerConfig::default())
                    .into_iter()
                    .collect::<String>(),
                closers,
                "{text}"
            );
        }
    }

    #[test]
    fn the_text_after_supplies_delimiters_only_in_order() {
        assert!(supplies("}", &['}']));
        assert!(supplies("]} x }", &[']', '}', '}']));
        assert!(!supplies("}", &[']', '}']));
    }
}
