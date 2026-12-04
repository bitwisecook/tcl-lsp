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

//! The value of a literal source word as Tcl substitutes it, under the
//! document's grammar: the one decoder lowering, CFG building, constant
//! substitution and value transfer read a literal word by.

use std::borrow::Cow;
use tcl_lexer::{LexerConfig, TokenType};
use tcl_syntax::word_rules::WordValueRules;

/// A single-token literal word's value as Tcl substitutes it: a bare or
/// quoted word (`Esc`) under the document's escape grammar, a braced word
/// (`Str`) with its backslash-newlines collapsed. The const-fold engine
/// (`const_subst.rs`) cooks a literal word by this same rule, so a
/// declared route and the engine read one value for one word; `None` for
/// any other token kind. A word's raw spelling is not its value: `"a\tb"`
/// is three characters and `{$x}` is not a read of `x`.
#[must_use]
pub fn literal_token_value<'t>(
    text: &'t str,
    kind: TokenType,
    config: &LexerConfig,
) -> Option<Cow<'t, str>> {
    match kind {
        TokenType::Esc => Some(tcl_lexer::backslash_subst_in(text, config.escapes)),
        TokenType::Str => Some(WordValueRules::from_config(config).collapse_braced_word(text)),
        _ => None,
    }
}

/// The value of a word a case-list statement recorded as `text`, when the
/// source states one: a braced word is its content with backslash-newlines
/// collapsed; a bare or quoted word with nothing to substitute is its escapes
/// decoded under the document's grammar; `None` for a word that substitutes.
/// The one decoder of a recorded word, read by the selection's arguments
/// (`value_transfer::switch_arguments`) and by the flattened `switch` chain's operands, so
/// the two cannot read one word two ways: `a\nb` is three characters and
/// `{a\b}` is three characters, whichever way the statement is analysed.
#[must_use]
pub fn recorded_word_value<'t>(
    text: &'t str,
    braced: bool,
    config: &LexerConfig,
) -> Option<Cow<'t, str>> {
    if braced {
        return Some(WordValueRules::from_config(config).collapse_braced_word(text));
    }
    (!substitutes(text)).then(|| tcl_lexer::backslash_subst_in(text, config.escapes))
}

/// Whether a bare or quoted word still has a substitution to make: a `$` or
/// `[` that no backslash escapes, so `a\$b` is the literal `a$b`. A backslash
/// escapes the byte after it, and all three bytes are ASCII, so walking bytes
/// never splits a character.
fn substitutes(text: &str) -> bool {
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'$' | b'[' => return true,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::recorded_word_value;
    use std::borrow::Cow;
    use tcl_lexer::LexerConfig;

    /// A recorded word has the value Tcl substitutes, or none: a bare or
    /// quoted word has its escapes decoded, and an escaped `$` or `[` is data;
    /// a braced word is its content with the line continuation collapsed and
    /// nothing else decoded; a word with a live substitution, which an escaped
    /// backslash before the `$` does not hide, has no value.
    #[test]
    fn a_recorded_word_has_the_value_tcl_substitutes() {
        let config = LexerConfig::default();
        let value = |text: &str, braced: bool| {
            recorded_word_value(text, braced, &config).map(Cow::into_owned)
        };
        for (text, braced, expected) in [
            (r"a\nb", false, Some("a\nb")),
            (r"a\tb", false, Some("a\tb")),
            (r"a\\b", false, Some(r"a\b")),
            (r"a\$b", false, Some("a$b")),
            (r"a\[b", false, Some("a[b")),
            (r"a\b", true, Some(r"a\b")),
            ("a\\\nb", true, Some("a b")),
            ("${x}", true, Some("${x}")),
            ("a${x}b", false, None),
            ("a[b]", false, None),
            (r"\\$x", false, None),
        ] {
            assert_eq!(
                value(text, braced).as_deref(),
                expected,
                "{text:?} braced: {braced}"
            );
        }
    }
}
