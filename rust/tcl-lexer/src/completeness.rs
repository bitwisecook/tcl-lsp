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

//! `Tcl_CommandComplete`: whether a script needs more input.
//!
//! This follows `tclParse.c`'s command parser for each release's grammar, so
//! `info complete`, the stdin split and the interactive prompt cannot differ.

use tcl_core_types::RecursionLimit;
use tcl_dialect::ArrayIndexSyntax;

use crate::LexerConfig;
use crate::ranges::{BracedVarEnd, bare_var_name_end, braced_var_name_end};

/// Substitutions nested past this depth are read as plain text, so hostile
/// input cannot exhaust the stack.
const MAX_DEPTH: RecursionLimit = RecursionLimit(128);

/// Why a parse stopped before the end of its command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// More input could complete the construct.
    Incomplete,
    /// No further input can repair it, which C counts as complete.
    Malformed,
}

impl Stop {
    /// A syntax error, which keeps the incomplete flag raised before it.
    const fn malformed(incomplete: bool) -> Self {
        if incomplete {
            Self::Incomplete
        } else {
            Self::Malformed
        }
    }
}

/// Where `ParseTokens` stops, besides the end of the script.
#[derive(Clone, Copy)]
enum Until {
    Quote,
    Index,
    Word { nested: bool },
}

struct Command {
    /// The terminator, or the end of the script.
    term: usize,
    /// Where the next command starts.
    next: usize,
    /// C's `Tcl_Parse.incomplete` of a command that parsed.
    incomplete: bool,
}

struct Scan<'a> {
    src: &'a [u8],
    config: &'a LexerConfig,
}

/// Whether `source` holds only complete commands under `config`'s grammar.
#[must_use]
pub fn script_is_complete_in(source: &[u8], config: &LexerConfig) -> bool {
    let scan = Scan {
        src: source,
        config,
    };
    let mut at = 0;
    loop {
        match scan.command(at, false, 0) {
            Err(stop) => return stop == Stop::Malformed,
            Ok(command) if command.next >= source.len() => return !command.incomplete,
            Ok(command) => at = command.next,
        }
    }
}

/// [`script_is_complete_in`] under the default grammar, Tcl 9's.
#[must_use]
pub fn script_is_complete(source: &str) -> bool {
    script_is_complete_in(source.as_bytes(), &LexerConfig::default())
}

/// Where each chunk `tclsh` evaluates from its stdin ends: it reads lines
/// until the lines read form complete commands and evaluates them. An
/// incomplete last chunk never runs, so has no end here.
#[must_use]
pub fn stdin_chunk_ends(src: &[u8], config: &LexerConfig) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut start = 0;
    let mut end = 0;
    for line in src.split_inclusive(|&byte| byte == b'\n') {
        end += line.len();
        if script_is_complete_in(&src[start..end], config) {
            ends.push(end);
            start = end;
        }
    }
    ends
}

/// One past the `"` that closes the quoted word whose text starts at `start`.
pub(crate) fn quoted_word_end(
    src: &[u8],
    start: usize,
    config: &LexerConfig,
) -> Result<usize, Stop> {
    let scan = Scan { src, config };
    scan.quoted(start, 0, &mut false)
}

const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | 0x0b | 0x0c)
}

impl Scan<'_> {
    fn at(&self, i: usize) -> Option<u8> {
        self.src.get(i).copied()
    }

    /// `Tcl_ParseCommand`.
    fn command(&self, start: usize, nested: bool, depth: u32) -> Result<Command, Stop> {
        let mut incomplete = false;
        let mut i = self.comments(start, &mut incomplete);
        if nested && i == self.src.len() {
            incomplete = true;
        }
        let mut separated = true;
        loop {
            match self.at(i) {
                Some(byte) if !(matches!(byte, b'\n' | b';') || nested && byte == b']') => {}
                ended => {
                    return Ok(Command {
                        term: i,
                        next: i + usize::from(ended.is_some()),
                        incomplete,
                    });
                }
            }
            if !separated {
                return Err(Stop::malformed(incomplete));
            }
            let word = i;
            i = self.word(i, nested, depth, &mut incomplete)?;
            let end = self.white_space(i, &mut incomplete);
            separated = end > i
                || self.config.irules_brace_separator
                || !matches!(self.src[word], b'"' | b'{');
            i = end;
        }
    }

    /// One word, its `{*}` prefix included.
    fn word(
        &self,
        start: usize,
        nested: bool,
        depth: u32,
        incomplete: &mut bool,
    ) -> Result<usize, Stop> {
        let expands = self.config.expand_syntax && self.src[start..].starts_with(b"{*}") && {
            let next = start + 3;
            self.white_space(next, incomplete) == next
                && !matches!(self.at(next), None | Some(b'\n' | b';'))
        };
        let start = if expands { start + 3 } else { start };
        match self.src[start] {
            b'"' => self.quoted(start + 1, depth, incomplete),
            b'{' => self.braced(start),
            _ => self.tokens(start, Until::Word { nested }, depth, incomplete),
        }
    }

    /// `ParseWhiteSpace`.
    fn white_space(&self, mut i: usize, incomplete: &mut bool) -> usize {
        loop {
            while self.at(i).is_some_and(is_space) {
                i += 1;
            }
            if !self.src[i..].starts_with(b"\\\n") {
                return i;
            }
            i += 2;
            if i == self.src.len() {
                *incomplete = true;
                return i;
            }
        }
    }

    /// `ParseComment`: the blank lines and comments before a command.
    fn comments(&self, mut i: usize, incomplete: &mut bool) -> usize {
        // Tcl 9 lets any escaped newline that ends a comment's text hold the
        // command open. Tcl 8 does so only at the end of the script.
        let tcl9 = self.config.array_index == ArrayIndexSyntax::Tcl9;
        loop {
            i = self.white_space(i, incomplete);
            match self.at(i) {
                Some(b'\n') => i += 1,
                Some(b'#') => {
                    i += 1;
                    while let Some(byte) = self.at(i) {
                        i += 1;
                        if byte == b'\n' {
                            break;
                        }
                        let mut continues = false;
                        if byte == b'\\' {
                            // A last lone backslash leaves the flag as it was.
                            let Some(escaped) = self.at(i) else { break };
                            i += 1;
                            continues = escaped == b'\n';
                        }
                        if tcl9 {
                            *incomplete = continues;
                        } else if continues {
                            i = self.white_space(i - 2, incomplete);
                        }
                    }
                }
                _ => return i,
            }
        }
    }

    /// `Tcl_ParseBraces`, from the opening brace.
    fn braced(&self, start: usize) -> Result<usize, Stop> {
        let mut level = 0usize;
        let mut i = start;
        while let Some(byte) = self.at(i) {
            i += 1;
            match byte {
                b'\\' => i += 1,
                b'{' => level += 1,
                b'}' => {
                    level -= 1;
                    if level == 0 {
                        return Ok(i);
                    }
                }
                _ => {}
            }
        }
        Err(Stop::Incomplete)
    }

    /// `Tcl_ParseQuotedString`, from the byte after the opening quote.
    fn quoted(&self, start: usize, depth: u32, incomplete: &mut bool) -> Result<usize, Stop> {
        let end = self.tokens(start, Until::Quote, depth, incomplete)?;
        if self.at(end).is_some() {
            Ok(end + 1)
        } else {
            Err(Stop::Incomplete)
        }
    }

    /// `ParseTokens`: the offset of the byte that stops it.
    fn tokens(
        &self,
        mut i: usize,
        until: Until,
        depth: u32,
        incomplete: &mut bool,
    ) -> Result<usize, Stop> {
        while let Some(byte) = self.at(i) {
            let stops = match until {
                Until::Quote => byte == b'"',
                Until::Index => byte == b')' || self.config.array_index.rejects_literal(byte),
                Until::Word { nested } => {
                    is_space(byte) || matches!(byte, b'\n' | b';') || (nested && byte == b']')
                }
            };
            if stops {
                break;
            }
            i = match byte {
                b'$' => self.variable(i, depth, incomplete)?,
                b'[' if !MAX_DEPTH.exceeded(depth) => self.brackets(i + 1, depth + 1)?,
                b'\\' if self.at(i + 1) == Some(b'\n') => {
                    if i + 2 == self.src.len() {
                        *incomplete = true;
                    }
                    if matches!(until, Until::Word { .. }) {
                        break;
                    }
                    i + 2
                }
                b'\\' => (i + 2).min(self.src.len()),
                _ => i + 1,
            };
        }
        Ok(i)
    }

    /// The commands of a `[…]`, from the byte after the bracket.
    fn brackets(&self, mut i: usize, depth: u32) -> Result<usize, Stop> {
        loop {
            let command = self.command(i, true, depth)?;
            if self.at(command.term) == Some(b']') && !command.incomplete {
                return Ok(command.next);
            }
            if command.next >= self.src.len() {
                return Err(Stop::Incomplete);
            }
            i = command.next;
        }
    }

    /// `Tcl_ParseVarName`, from the `$`.
    fn variable(&self, start: usize, depth: u32, incomplete: &mut bool) -> Result<usize, Stop> {
        let name = start + 1;
        if self.at(name) == Some(b'{') {
            return match braced_var_name_end(self.src, name + 1, self.config.braced_var) {
                BracedVarEnd::Closed(close) => Ok(close + 1),
                BracedVarEnd::Unterminated => Err(Stop::Incomplete),
            };
        }
        let end = bare_var_name_end(self.src, name, self.config.var_syntax);
        if self.at(end) != Some(b'(') || MAX_DEPTH.exceeded(depth) {
            return Ok(end);
        }
        let close = self.tokens(end + 1, Until::Index, depth + 1, incomplete)?;
        match self.at(close) {
            None => Err(Stop::Incomplete),
            Some(b')') => Ok(close + 1),
            Some(_) => Err(Stop::malformed(*incomplete)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(dialect: &str) -> LexerConfig {
        LexerConfig::for_dialect(dialect)
    }

    #[test]
    fn stdin_chunks_end_where_the_lines_read_complete_commands() {
        let config = LexerConfig::default();
        let ends = |src: &[u8]| stdin_chunk_ends(src, &config);
        assert_eq!(ends(b"set a 1\nset b {\n2}\nputs \"\xe9"), [8, 19]);
        assert_eq!(ends(b"a; b\nc"), [5, 6]);
        assert_eq!(ends(b""), Vec::<usize>::new());
    }

    #[test]
    fn a_braced_expansion_spans_lines_where_the_release_has_one() {
        let src = b"puts [list {*}{a\nb}]\n";
        assert_eq!(stdin_chunk_ends(src, &config("tcl8.4")), [17, 21]);
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            assert_eq!(stdin_chunk_ends(src, &config(dialect)), [21], "{dialect}");
        }
    }

    #[test]
    fn deep_nesting_is_answered_without_exhausting_the_stack() {
        for unit in ["[a ", "$a(", "\"["] {
            let _ = script_is_complete(&unit.repeat(20_000));
        }
    }
}
