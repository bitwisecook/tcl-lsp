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

//! A command whose options are all written in one word, as a list:
//! `test name description {-body {…} -result …}`. Which argument that is, the
//! registry says ([`tcl_registry::test_call::TestCallSpec::packed_at`]).

use tcl_lexer::{LexerConfig, Token, TokenType};
use tcl_registry::CommandSpec;

use crate::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};

/// The words of the list `token` writes, each where it stands in `source`.
///
/// List elements and command words are quoted alike, so the segmenter reads
/// them; a newline only separates them. `None` when the text has a `;` or a
/// `#` the two grammars read differently, or an unclosed delimiter.
fn list_words(source: &str, token: Token, config: LexerConfig) -> Option<Vec<SegmentedCommand>> {
    let start = token.span.start() as usize + usize::from(token.content_offset);
    let end = tcl_lexer::word_closer_offset_at(source, token.span).map(|at| at as usize)?;
    let text = source.get(start..end)?;
    let lines = segment_commands_with_offset_and_config(text, u32::try_from(start).ok()?, config);
    let mut from = start;
    for line in &lines {
        let at = line.span.start() as usize;
        if line.is_partial
            || line.preceding_comment.is_some()
            || !source.get(from..at)?.chars().all(char::is_whitespace)
        {
            return None;
        }
        from = line.execution_span(source).end() as usize;
    }
    source
        .get(from..end)?
        .chars()
        .all(char::is_whitespace)
        .then_some(lines)
}

/// A command that starts with a list in braces, `{*}{g 1} 2`, with the words
/// of the list written as words of their own. Nothing in them is substituted.
/// `None` when it does not start that way, or the list can't be read word by
/// word.
#[must_use]
pub fn unpacked_head(
    source: &str,
    command: &SegmentedCommand,
    config: LexerConfig,
) -> Option<SegmentedCommand> {
    let token = *command.argv.first()?;
    let expanded = command.expand_word.as_deref()?;
    if expanded.first() != Some(&true) || token.kind != TokenType::Str {
        return None;
    }
    let mut whole = command.clone();
    whole.argv.clear();
    whole.texts.clear();
    whole.word_fragments.clear();
    whole.single_token_word.clear();
    for line in list_words(source, token, config)? {
        if line.expand_word.is_some() || line.single_token_word.contains(&false) {
            return None;
        }
        for (mut word, text) in line.argv.into_iter().zip(line.texts) {
            let substituted = matches!(word.kind, TokenType::Var | TokenType::Cmd);
            let skipped = if substituted { 0 } else { word.content_offset };
            let start = word.span.start() as usize + usize::from(skipped);
            let is_one_element = !substituted || !text.contains(char::is_whitespace);
            if text.contains('\\')
                || !is_one_element
                || !source.get(start..)?.starts_with(text.as_str())
            {
                return None;
            }
            if text.contains(['$', '[']) {
                word.kind = TokenType::Str;
                word.content_offset = skipped;
            }
            whole.argv.push(word);
            whole.texts.push(text);
            whole.word_fragments.push(Vec::new());
            whole.single_token_word.push(true);
        }
    }
    let added = whole.argv.len();
    whole.argv.extend_from_slice(&command.argv[1..]);
    whole.texts.extend_from_slice(&command.texts[1..]);
    whole
        .word_fragments
        .extend(command.word_fragments.iter().skip(1).cloned());
    whole
        .single_token_word
        .extend(command.single_token_word.iter().skip(1));
    let mut flags = vec![false; added];
    flags.extend_from_slice(&expanded[1..]);
    whole.expand_word = flags.contains(&true).then_some(flags);
    Some(whole)
}

/// `command`, which runs `spec`, with the options its last word holds written
/// as words of their own; `None` when it is not written that way.
#[must_use]
pub fn unpacked(
    source: &str,
    spec: &CommandSpec,
    command: &SegmentedCommand,
    config: LexerConfig,
) -> Option<SegmentedCommand> {
    let word = spec
        .test_call?
        .packed_at(command.argv.len().checked_sub(1)?)?
        + 1;
    let token = *command.argv.get(word)?;
    if token.kind != TokenType::Str
        || command.single_token_word.get(word) != Some(&true)
        || command
            .expand_word
            .as_deref()
            .is_some_and(|words| words.iter().any(|&expanded| expanded))
    {
        return None;
    }
    let lines = list_words(source, token, config)?;
    // One word is a list of one option: nothing more to unpack.
    if lines.iter().map(|line| line.argv.len()).sum::<usize>() < 2 {
        return None;
    }
    let mut whole = command.clone();
    whole.argv.truncate(word);
    whole.texts.truncate(word);
    whole.word_fragments.truncate(word);
    whole.single_token_word.truncate(word);
    whole
        .all_tokens
        .retain(|written| written.span.start() < token.span.start());
    let mut expanded = vec![false; word];
    for line in lines {
        expanded.extend(
            line.expand_word
                .unwrap_or_else(|| vec![false; line.argv.len()]),
        );
        whole.argv.extend(line.argv);
        whole.texts.extend(line.texts);
        whole.word_fragments.extend(line.word_fragments);
        whole.single_token_word.extend(line.single_token_word);
        whole.all_tokens.extend(line.all_tokens);
    }
    whole.expand_word = expanded.contains(&true).then_some(expanded);
    Some(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(source: &str) -> Option<Vec<String>> {
        let registry = tcl_registry::CommandRegistry::build_default();
        let spec = registry.get("tcltest::test").expect("a spec");
        let config = LexerConfig::default();
        let command = crate::segmenter::segment_commands(source).remove(0);
        let whole = unpacked(source, spec, &command, config)?;
        for (token, text) in whole.argv.iter().zip(&whole.texts) {
            let start = token.span.start() as usize + usize::from(token.content_offset);
            assert!(source[start..].starts_with(text.as_str()), "{text:?}");
        }
        Some(whole.texts[3..].to_vec())
    }

    #[test]
    fn options_in_one_word_become_words() {
        assert_eq!(
            words("test a b {-body {set x 1} -result 1}").expect("options"),
            ["-body", "set x 1", "-result", "1"]
        );
        assert_eq!(
            words("test a b {\n  -setup {\n    set q 1\n  }\n  -body {set q}\n  -result 1\n}")
                .expect("options"),
            [
                "-setup",
                "\n    set q 1\n  ",
                "-body",
                "set q",
                "-result",
                "1"
            ]
        );
    }

    #[test]
    fn other_forms_are_left_alone() {
        for source in [
            "test a b",
            "test a b {}",
            "test a b {-body}",
            "test a b -body {set x 1}",
            "test a b {set x} 1",
            "test a b $options",
            "test a b \"-body {set x 1}\"",
            "test a b {-body {set x 1}; -result 1}",
            "test a b {\n  # note\n  -body {set x 1}\n}",
        ] {
            assert_eq!(words(source), None, "{source}");
        }
    }
}
