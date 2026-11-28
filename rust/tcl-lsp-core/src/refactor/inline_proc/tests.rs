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

use super::*;

#[test]
fn inline_recheck_declines_additional_commands_or_failed_syntax() {
    let config = tcl_lexer::LexerConfig::default();
    assert!(check_inline_script("puts value", config).is_some());
    assert!(check_inline_script("puts value; puts unexpected", config).is_none());
    assert!(check_inline_script("puts {value", config).is_none());
}

// -- FP: a body's nested statements are guarded like its top level ----

/// The body is one command, but that command carries a script. A `set`
/// inside it lands in the caller's frame just as a top-level one would.
///
/// Oracle (tclsh 8.6.18 and 9.0.4 alike): `total` is 99 after the call in
/// the original and 0 if the body is inlined, so the extraction is refused.

#[test]
fn plain_word_rejects_every_parser_significant_character() {
    assert!(is_plain_word("abc"));
    assert!(is_plain_word("1.5"));
    assert!(is_plain_word("a-b_c.d/e"));
    assert!(!is_plain_word(""));
    for value in ["a b", "a$b", "a[b", "a{b", "a\"b", "a\\b", "a;b", "a#b"] {
        assert!(!is_plain_word(value), "{value} must not be a plain word");
    }
}

#[test]
fn expr_literal_accepts_what_expr_parses_as_a_number() {
    let n = NumberSyntax::Tcl90;
    for value in ["0", "42", "-7", "+7", "1.5", "1e3", "0xff", "0b1010"] {
        assert!(is_expr_literal(value, n), "{value} is a number");
    }
    for value in ["abc", "", "-", "1a2"] {
        assert!(!is_expr_literal(value, n), "{value} is not a number");
    }
}

/// The bug the shared numeral facility fixes: the old recogniser accepted
/// any *alphanumeric* run after a radix prefix, so `0xZZZ` / `0b999` /
/// `0o8` passed as numbers.  Splicing one of those into an `expr` operand
/// turns a working script into a runtime error — `expr` reads a
/// non-numeric bareword as a function name.
#[test]
fn expr_literal_rejects_radix_invalid_digits() {
    for syntax in [
        NumberSyntax::Tcl84,
        NumberSyntax::Tcl85,
        NumberSyntax::Tcl90,
    ] {
        for value in ["0xZZZ", "0b999", "0o8", "0b2", "0x", "0x_", "--5", "+-5"] {
            assert!(
                !is_expr_literal(value, syntax),
                "{value} is not a number under {syntax:?}"
            );
        }
    }
}

/// A radix prefix only exists from the release that added it: `0o`/`0b`
/// from 8.5, `0d` from 9.0, `_` digit separators from 9.0.  Before that the
/// word is a bareword, which `expr` would read as a function name.
#[test]
fn expr_literal_gates_radix_prefixes_on_the_release() {
    for syntax in [NumberSyntax::Tcl85, NumberSyntax::Tcl90] {
        assert!(is_expr_literal("0o17", syntax), "{syntax:?}");
    }
    assert!(!is_expr_literal("0o17", NumberSyntax::Tcl84));
    assert!(is_expr_literal("0d99", NumberSyntax::Tcl90));
    assert!(is_expr_literal("1_000", NumberSyntax::Tcl90));
    for syntax in [NumberSyntax::Tcl84, NumberSyntax::Tcl85] {
        assert!(!is_expr_literal("0d99", syntax), "{syntax:?}");
        assert!(!is_expr_literal("1_000", syntax), "{syntax:?}");
    }
}

/// End-to-end: the dialect the document was analysed under decides whether
/// an `0o17` argument may be substituted into an `expr` operand.

#[test]
fn variable_references_finds_whole_names_only() {
    let found = variable_references("puts $n$nn ${n}x", BracedVarStyle::Tcl9Nesting);
    let names: Vec<&str> = found.iter().map(|(name, _, _)| name.as_str()).collect();
    assert_eq!(names, vec!["n", "nn", "n"]);
}

/// Inline-proc **rewrites** each reference's own byte
/// span, so the span must be the one the document's release parses. On a
/// 9.x document `${a{b}c}` is one reference spanning all 8 bytes; on 8.x
/// it ends at the first `}` and the trailing `c}` is word text that must
/// survive the substitution untouched.
///
/// Oracle: `puts ${a{b}c}` prints `NINE` on tclsh 9.0.4 and `EIGHTc}` on
/// 8.6.16.
#[test]
fn variable_reference_spans_follow_the_documents_release() {
    let text = "puts ${a{b}c}";
    let nine = variable_references(text, BracedVarStyle::Tcl9Nesting);
    assert_eq!(nine.len(), 1, "{nine:?}");
    assert_eq!(nine[0].0, "a{b}c");
    // `$` at 5 through the closing `}` at 12 inclusive.
    assert_eq!((nine[0].1, nine[0].2), (5, 13));

    let eight = variable_references(text, BracedVarStyle::FirstClose);
    assert_eq!(eight.len(), 1, "{eight:?}");
    assert_eq!(eight[0].0, "a{b");
    // The reference stops before `c}`, which stays ordinary word text.
    assert_eq!((eight[0].1, eight[0].2), (5, 11));
    assert_eq!(&text[eight[0].2..], "c}");
}
