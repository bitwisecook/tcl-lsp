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

//! The command being typed at the cursor, wherever a script can be written
//! (#3540): after a `;`, in a body on one line, in a bracket.
//!
//! The text is read up to the cursor only, so a word that is still open there
//! is the one the cursor is in. Which open words hold a script is the
//! registry's answer, never a command name here.

use tcl_compiler::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_dialect::DialectProfile;
use tcl_lexer::{LexerConfig, Token, TokenType};
use tcl_registry::definer::DefinitionBodyGrammar;
use tcl_registry::{ArgRole, CommandRegistry};

use crate::oo_body::{HeadWords, is_member, member_body_indices_in, next_definition_grammar};

/// Deeper nesting than this answers nothing.
const MAX_DEPTH: u32 = 32;

/// Stands for the character being typed, so the word at the cursor is never
/// empty and a command always ends the text.
const TYPED: char = 'x';

pub(crate) struct CursorCommand {
    pub(crate) head: String,
    /// The word being typed; 0 is the head itself.
    pub(crate) word: usize,
    /// The heads of the commands whose words it is written in, outermost first.
    pub(crate) owners: Vec<String>,
}

/// The words, up to the cursor, of the innermost command at `offset`, also
/// where the last of them is data. That one may still be open.
pub(crate) fn words_at(
    source: &str,
    offset: usize,
    registry: &CommandRegistry,
    profile: &'static DialectProfile,
) -> Option<Vec<String>> {
    let mut text = source.get(..offset)?.to_owned();
    text.push(TYPED);
    let mut walk = Walk::new(&text, registry, profile);
    walk.script(0, 0, registry.document_grammar());
    let last = walk.innermost.last_mut()?;
    last.truncate(last.len().checked_sub(TYPED.len_utf8())?);
    Some(walk.innermost)
}

/// The command at `offset`; `None` where the text is data.
pub(crate) fn command_at(
    source: &str,
    offset: usize,
    registry: &CommandRegistry,
    profile: &'static DialectProfile,
) -> Option<CursorCommand> {
    let mut text = source.get(..offset)?.to_owned();
    text.push(TYPED);
    let mut walk = Walk::new(&text, registry, profile);
    let (head, word) = walk.script(0, 0, registry.document_grammar())?;
    Some(CursorCommand {
        head,
        word,
        owners: walk.owners,
    })
}

struct Walk<'a> {
    text: &'a str,
    registry: &'a CommandRegistry,
    profile: &'static DialectProfile,
    config: LexerConfig,
    owners: Vec<String>,
    /// The words of the last command read; empty in a comment.
    innermost: Vec<String>,
}

impl<'a> Walk<'a> {
    fn new(text: &'a str, registry: &'a CommandRegistry, profile: &'static DialectProfile) -> Self {
        Self {
            text,
            registry,
            profile,
            config: LexerConfig::from_grammar(profile.grammar),
            owners: Vec::new(),
            innermost: Vec::new(),
        }
    }

    /// The command at the end of the script that starts at `start`.
    fn script(
        &mut self,
        start: usize,
        depth: u32,
        grammar: Option<&'static DefinitionBodyGrammar>,
    ) -> Option<(String, usize)> {
        self.innermost.clear();
        if depth > MAX_DEPTH {
            return None;
        }
        let command = segment_commands_with_offset_and_config(
            self.text.get(start..)?,
            u32::try_from(start).ok()?,
            self.config.at_depth(depth),
        )
        .pop()?;
        // A comment at the end leaves the command before it as the last one.
        let end = command
            .all_tokens
            .iter()
            .map(|token| token.span.end() as usize)
            .max()?;
        if end < self.text.len() {
            return None;
        }
        let last = command.argv.len().checked_sub(1)?;
        self.innermost.clone_from(&command.texts);
        if let Some(open) = self.open_bracket(&command) {
            self.owners.push(command.name().to_owned());
            return self.script(open + 1, depth + 1, None);
        }
        let word = command.argv[last];
        if word.kind != TokenType::Str {
            return Some((command.name().to_owned(), last));
        }
        self.owners.push(command.name().to_owned());
        let inner = word.span.start() as usize + usize::from(word.content_offset);
        let at = last.checked_sub(1)?;
        let args: Vec<&str> = command.texts.iter().skip(1).map(String::as_str).collect();
        let head = HeadWords::plain(command.name());
        let bodies = match grammar {
            Some(g) if is_member(g, head.written) => {
                member_body_indices_in(g, head.written, &args, Some(self.profile.surface_query()))
            }
            _ => self
                .registry
                .arg_indices_for_role(head.resolved, &args, ArgRole::Body),
        };
        if bodies.contains(&at) {
            let next = next_definition_grammar(head, &args, grammar, self.registry);
            return self.script(inner, depth + 1, next);
        }
        if self
            .registry
            .arg_indices_for_role(head.resolved, &args, ArgRole::Expr)
            .contains(&at)
        {
            let open = open_bracket_in_expression(self.text, inner)?;
            return self.script(open + 1, depth + 1, None);
        }
        None
    }

    /// The bracket still open at the end of `command`'s last word.
    fn open_bracket(&self, command: &SegmentedCommand) -> Option<usize> {
        let token: &Token = command
            .all_tokens
            .iter()
            .rfind(|token| !matches!(token.kind, TokenType::Eol | TokenType::Eof))?;
        let open = token.span.start() as usize;
        (token.kind == TokenType::Cmd
            && token.content_offset == 1
            && tcl_lexer::command_substitution_end(self.text, open).is_none())
        .then_some(open)
    }
}

/// The first bracket of the expression from `start` that is still open at the
/// end of `text`; `None` when a braced operand or an array index is open
/// instead: an open index takes the lines below it too.
fn open_bracket_in_expression(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = start;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'[' => match tcl_lexer::command_substitution_end(text, at) {
                Some(end) => at = end,
                None => return Some(at),
            },
            b'{' => at = closing_brace(bytes, at)?,
            b'$' => at = variable_end(text, at)?,
            _ => at += 1,
        }
    }
    None
}

/// Just after the variable at `dollar`, with its index when it has one.
fn variable_end(text: &str, dollar: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = dollar + 1;
    while bytes
        .get(at)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':'))
    {
        at += 1;
    }
    if bytes.get(at) != Some(&b'(') {
        return Some(at);
    }
    loop {
        match bytes.get(at)? {
            b'\\' => at += 2,
            b'[' => at = tcl_lexer::command_substitution_end(text, at)?,
            b')' => return Some(at + 1),
            _ => at += 1,
        }
    }
}

/// Just after the brace that closes the one at `open`.
fn closing_brace(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0;
    let mut at = open;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command at the `|` in `marked`.
    fn at(marked: &str) -> Option<(String, usize)> {
        let offset = marked.find('|').expect("a cursor");
        let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
        command_at(
            &marked.replacen('|', "", 1),
            offset,
            context.commands(),
            crate::profile_for_dialect("tcl8.6"),
        )
        .map(|command| (command.head, command.word))
    }

    #[test]
    fn a_command_is_found_wherever_a_script_is_written_3540() {
        for marked in [
            "string le|",
            "set a 1; string le|",
            "if {1} {string le| abc}",
            "if {1} {set a 1; string le|",
            "proc p {} {string le| abc}",
            "time {set c [string le| abc]} 3",
            "after 10 {set c [string le| abc]}",
            "try {set c [string le| abc]} finally {}",
            "try {} finally {set c [string le| abc]}",
            "oo::define C {method m {} {set c [string le| abc]}}",
            "oo::class create C {\n  constructor {} {string le|}\n}",
            "if {[catch {set c [string le| abc]} m]} {}",
            "if {1} {set c [expr {[string le|}",
            "puts \"n: [string le|\"",
            "namespace eval n {proc p {} {string le|}}",
        ] {
            assert_eq!(at(marked), Some(("string".to_owned(), 1)), "{marked}");
        }
    }

    #[test]
    fn data_holds_no_command_3540() {
        for marked in [
            "set a {string le|}",
            "set a {[string le|]}",
            "expr {{[string le|]}}",
            "proc p {string le|} {}",
            "# string le|",
            "if {1} {\n  # string le|\n}",
            "set a 1\n# string le|",
            "if {$a(x\n# [string le|",
        ] {
            assert_eq!(at(marked), None, "{marked}");
        }
        assert_eq!(at("puts string le|"), Some(("puts".to_owned(), 2)));
        assert_eq!(at("string length a; le|"), Some(("lex".to_owned(), 0)));
    }
}
