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

//! Where a `$` reference's name and array index end, per release, pinned
//! against the reference interpreters.
//!
//! Every expectation below was captured from tclsh 8.4.20, 8.5.19, 8.6.18,
//! 9.0.5 and 9.1.0 by running `subst "x<case>"` in a fresh child interpreter
//! and answering each `can't read "NAME"` by setting `NAME` to `<NAME>`, so the
//! output shows which name and index each reference read and where the word
//! text resumes. 8.5 and 8.6 agree on every row, as do 9.0 and 9.1.
//!
//! The surface under test is [`tcl_lexer::scan_var_ref`], the reference scan
//! the runtimes' `subst` and the word decomposer share; the lexer's own token
//! boundaries are checked against the same table.

use tcl_lexer::{
    Lexer, LexerConfig, TokenType, scan_var_ref, var_ref_extent, whole_var_ref,
    word_closer_offset_at,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    /// A reference: its name, its raw index, and the text after it.
    Ref(&'static str, Option<&'static str>, &'static str),
    /// The `$` starts no reference and is literal text.
    Literal,
    /// C's parse error.
    Err(&'static str),
}

use Want::{Err, Literal, Ref};

const RELEASES: [&str; 5] = ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"];

const INVALID: Want = Err("invalid character in array index");
const MISSING_PAREN: Want = Err("missing )");

/// One row: the source after `x`, and the answer for 8.4, 8.5–8.6, and 9.x.
type Row = (&'static str, Want, Want, Want);

fn check(rows: &[Row]) {
    for &(case, tcl84, tcl85, tcl9) in rows {
        for (release, want) in RELEASES.iter().zip([tcl84, tcl85, tcl85, tcl9, tcl9]) {
            let config = LexerConfig::for_dialect(release);
            let got = match scan_var_ref(case.as_bytes(), 0, config) {
                Ok(Some(raw)) => Ref(
                    leak(raw.name),
                    raw.index.map(leak),
                    leak(&case.as_bytes()[raw.next..]),
                ),
                Ok(None) => Literal,
                Result::Err(message) => Err(message),
            };
            assert_eq!(got, want, "{release}: {case:?}");
            check_lexer(case, release, config, want);
            check_extent(case, release, config, want);
        }
    }
}

/// The lexer's `Var` token covers the same bytes the reference scan read.
fn check_lexer(case: &str, release: &str, config: LexerConfig, want: Want) {
    let source = format!("x{case}");
    let (tokens, _) = Lexer::with_config(&source, config)
        .tokenise_all_with_warnings()
        .unwrap_or_else(|err| panic!("{release}: non-strict lexing never errors, got {err}"));
    let first = tokens.get(1).map(|token| {
        // A `${…}` token's span ends on its last inner byte (#527).
        let end = word_closer_offset_at(&source, token.span)
            .map_or(token.span.end(), |closer| closer + 1);
        (
            token.kind,
            &source[token.span.start() as usize..end as usize],
        )
    });
    match want {
        Ref(_, _, rest) => {
            let text = &case[..case.len() - rest.len()];
            assert_eq!(
                first,
                Some((TokenType::Var, text)),
                "{release}: lexer on {case:?}"
            );
        }
        Literal => assert_ne!(
            first.map(|(kind, _)| kind),
            Some(TokenType::Var),
            "{release}: lexer on {case:?}"
        ),
        Err(_) => {}
    }
}

/// [`var_ref_extent`] reads the same reference, and [`whole_var_ref`] accepts
/// exactly the reference without the text after it.
fn check_extent(case: &str, release: &str, config: LexerConfig, want: Want) {
    let extent = var_ref_extent(case.as_bytes(), 0, config);
    match want {
        Ref(name, index, rest) => {
            let extent = extent.unwrap_or_else(|| panic!("{release}: extent of {case:?}"));
            assert!(extent.is_complete(), "{release}: {case:?}");
            assert_eq!(extent.name_in(case), name, "{release}: {case:?}");
            assert_eq!(extent.index_in(case), index, "{release}: {case:?}");
            assert_eq!(&case[extent.end..], rest, "{release}: {case:?}");
            let text = &case[..extent.end];
            assert_eq!(
                whole_var_ref(text, config),
                Some(extent),
                "{release}: {case:?}"
            );
            if !rest.is_empty() {
                assert_eq!(whole_var_ref(case, config), None, "{release}: {case:?}");
            }
        }
        Literal => assert_eq!(extent, None, "{release}: {case:?}"),
        Err(_) => {
            assert!(
                extent.is_some_and(|extent| !extent.is_complete()),
                "{release}: {case:?}"
            );
            assert_eq!(whole_var_ref(case, config), None, "{release}: {case:?}");
        }
    }
}

fn leak(bytes: &[u8]) -> &'static str {
    Box::leak(String::from_utf8(bytes.to_vec()).unwrap().into_boxed_str())
}

/// `$a(b)` with nested parens and brackets. C Tcl stops an index at the first
/// token-level `)`; 9.x additionally rejects a literal `(` in an index
/// (tclsh 9.0.5 / 9.1.0: `invalid character in array index`), where
/// 8.4.20–8.6.18 read `$a(b(c)` and leave `)y` as text.
#[test]
fn nested_parens_and_brackets_in_an_index() {
    check(&[
        (
            "$a(b)y",
            Ref("a", Some("b"), "y"),
            Ref("a", Some("b"), "y"),
            Ref("a", Some("b"), "y"),
        ),
        (
            "$a(b(c))y",
            Ref("a", Some("b(c"), ")y"),
            Ref("a", Some("b(c"), ")y"),
            INVALID,
        ),
        (
            "$a((k)y",
            Ref("a", Some("(k"), "y"),
            Ref("a", Some("(k"), "y"),
            INVALID,
        ),
        (
            "$a([list p)])y",
            Ref("a", Some("[list p)]"), "y"),
            Ref("a", Some("[list p)]"), "y"),
            Ref("a", Some("[list p)]"), "y"),
        ),
        (
            "$a([set b(c)])y",
            Ref("a", Some("[set b(c)]"), "y"),
            Ref("a", Some("[set b(c)]"), "y"),
            Ref("a", Some("[set b(c)]"), "y"),
        ),
        (
            "$a($b(c))y",
            Ref("a", Some("$b(c)"), "y"),
            Ref("a", Some("$b(c)"), "y"),
            Ref("a", Some("$b(c)"), "y"),
        ),
        (
            "$a(${b)})y",
            Ref("a", Some("${b)}"), "y"),
            Ref("a", Some("${b)}"), "y"),
            Ref("a", Some("${b)}"), "y"),
        ),
        (
            "$a(${b}(c))y",
            Ref("a", Some("${b}(c"), ")y"),
            Ref("a", Some("${b}(c"), ")y"),
            INVALID,
        ),
        (
            "$a(\\))y",
            Ref("a", Some("\\)"), "y"),
            Ref("a", Some("\\)"), "y"),
            Ref("a", Some("\\)"), "y"),
        ),
    ]);
}

/// The 9.x index byte mask: tclsh 9.0.5 / 9.1.0 reject a raw `{`, `"` or `}`
/// in an index that 8.4.20–8.6.18 accept; an escaped one is accepted by all.
#[test]
fn index_byte_mask_by_release() {
    check(&[
        (
            "$a({k})y",
            Ref("a", Some("{k}"), "y"),
            Ref("a", Some("{k}"), "y"),
            INVALID,
        ),
        (
            "$a(\"k\")y",
            Ref("a", Some("\"k\""), "y"),
            Ref("a", Some("\"k\""), "y"),
            INVALID,
        ),
        (
            "$a(}k)y",
            Ref("a", Some("}k"), "y"),
            Ref("a", Some("}k"), "y"),
            INVALID,
        ),
        (
            "$a(\\}k)y",
            Ref("a", Some("\\}k"), "y"),
            Ref("a", Some("\\}k"), "y"),
            Ref("a", Some("\\}k"), "y"),
        ),
    ]);
}

/// `${…}` names. 8.4.20–8.6.18 end the name at the first `}`; 9.0.5 / 9.1.0
/// nest braces and treat `\X` as an inert pair.
#[test]
fn braced_names() {
    check(&[
        (
            "${a b}y",
            Ref("a b", None, "y"),
            Ref("a b", None, "y"),
            Ref("a b", None, "y"),
        ),
        (
            "${a{b}c}y",
            Ref("a{b", None, "c}y"),
            Ref("a{b", None, "c}y"),
            Ref("a{b}c", None, "y"),
        ),
        (
            "${a\\}b}y",
            Ref("a\\", None, "b}y"),
            Ref("a\\", None, "b}y"),
            Ref("a\\}b", None, "y"),
        ),
        (
            "${a",
            Err("missing close-brace for variable name"),
            Err("missing close-brace for variable name"),
            Err("missing close-brace for variable name"),
        ),
    ]);
}

/// `::`-qualified names. Every release consumes a whole colon run once two
/// colons start it, and stops at a lone colon (tclsh 8.4.20 through 9.1.0).
#[test]
fn qualified_names_and_colon_runs() {
    check(&[
        (
            "$::a y",
            Ref("::a", None, " y"),
            Ref("::a", None, " y"),
            Ref("::a", None, " y"),
        ),
        (
            "$a::b y",
            Ref("a::b", None, " y"),
            Ref("a::b", None, " y"),
            Ref("a::b", None, " y"),
        ),
        (
            "$a:::b y",
            Ref("a:::b", None, " y"),
            Ref("a:::b", None, " y"),
            Ref("a:::b", None, " y"),
        ),
        (
            "$::::a y",
            Ref("::::a", None, " y"),
            Ref("::::a", None, " y"),
            Ref("::::a", None, " y"),
        ),
        (
            "$a:: y",
            Ref("a::", None, " y"),
            Ref("a::", None, " y"),
            Ref("a::", None, " y"),
        ),
        (
            "$a:b y",
            Ref("a", None, ":b y"),
            Ref("a", None, ":b y"),
            Ref("a", None, ":b y"),
        ),
        (
            "$a::(k)y",
            Ref("a::", Some("k"), "y"),
            Ref("a::", Some("k"), "y"),
            Ref("a::", Some("k"), "y"),
        ),
        (
            "$a:::(k)y",
            Ref("a:::", Some("k"), "y"),
            Ref("a:::", Some("k"), "y"),
            Ref("a:::", Some("k"), "y"),
        ),
        (
            "$a::b(c)y",
            Ref("a::b", Some("c"), "y"),
            Ref("a::b", Some("c"), "y"),
            Ref("a::b", Some("c"), "y"),
        ),
        (
            "$_a1 y",
            Ref("_a1", None, " y"),
            Ref("_a1", None, " y"),
            Ref("_a1", None, " y"),
        ),
    ]);
}

/// An index holding `$` and `[…]` substitutions is kept raw, whole, by every
/// release (tclsh 8.4.20 through 9.1.0 read `<b><c>` inside the index).
#[test]
fn substitutions_inside_an_index() {
    check(&[
        (
            "$a($b[set c])y",
            Ref("a", Some("$b[set c]"), "y"),
            Ref("a", Some("$b[set c]"), "y"),
            Ref("a", Some("$b[set c]"), "y"),
        ),
        (
            "$a($b$c)y",
            Ref("a", Some("$b$c"), "y"),
            Ref("a", Some("$b$c"), "y"),
            Ref("a", Some("$b$c"), "y"),
        ),
        // A nested `$(k)` is the empty-named array's element, so its `)` is
        // its own and the outer index runs on to the next one.
        (
            "$a($(k))y",
            Ref("a", Some("$(k)"), "y"),
            Ref("a", Some("$(k)"), "y"),
            Ref("a", Some("$(k)"), "y"),
        ),
        (
            "$a(${b}c)y",
            Ref("a", Some("${b}c"), "y"),
            Ref("a", Some("${b}c"), "y"),
            Ref("a", Some("${b}c"), "y"),
        ),
    ]);
}

/// An index with no `)` is C's `missing )` in every release (tclsh 8.4.20
/// through 9.1.0), including when the only `)` closes a nested reference.
#[test]
fn unterminated_index() {
    check(&[
        ("$a(b", MISSING_PAREN, MISSING_PAREN, MISSING_PAREN),
        ("$a($b(c)", MISSING_PAREN, MISSING_PAREN, MISSING_PAREN),
        // 9.x rejects the `}` in the nested index before it misses the `)`.
        ("$a($b(})", MISSING_PAREN, MISSING_PAREN, INVALID),
    ]);
}

/// The 8.4 against 8.5+ name rule. Tcl 8.4.20 decodes a character and tests
/// the low byte of its code unit, so `Ł` (U+0141, low byte `A`) continues a
/// name and `é` (U+00E9) does not; 8.5.19 onwards accept ASCII only.
#[test]
fn tcl84_low_byte_name_rule() {
    check(&[
        ("$Łb y", Ref("Łb", None, " y"), Literal, Literal),
        (
            "$aŁ y",
            Ref("aŁ", None, " y"),
            Ref("a", None, "Ł y"),
            Ref("a", None, "Ł y"),
        ),
        ("$éb y", Literal, Literal, Literal),
        (
            "$a(Ł)y",
            Ref("a", Some("Ł"), "y"),
            Ref("a", Some("Ł"), "y"),
            Ref("a", Some("Ł"), "y"),
        ),
    ]);
}

/// A `$` with no name is literal, but `$(k)` is the element `k` of the array
/// with the empty name (tclsh 8.4.20 through 9.1.0 read `<(k)>`).
#[test]
fn empty_names() {
    check(&[
        ("$ y", Literal, Literal, Literal),
        (
            "$(k)y",
            Ref("", Some("k"), "y"),
            Ref("", Some("k"), "y"),
            Ref("", Some("k"), "y"),
        ),
    ]);
}
