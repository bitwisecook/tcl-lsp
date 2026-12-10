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

//! The lexer, the expr lexer, minify and hover end a `$` reference where
//! [`tcl_lexer::var_ref_extent`] does, release by release.
//!
//! Each case is a reference C Tcl reads completely in the listed releases
//! (tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0; the per-release extents are
//! pinned in `tcl-lexer/tests/var_scan_oracle.rs`).

use tcl_lexer::{
    ExprTokenType, Lexer, LexerConfig, TokenType, tokenise_expr_for_profile, var_ref_extent,
    word_closer_offset_at,
};
use tcl_lsp_core::hover::find_var_at_position;
use tcl_lsp_core::minify::minify_tcl;
use tcl_registry::model::ingress::static_context_for;

const ALL: &[&str] = &["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"];
const TCL8: &[&str] = &["tcl8.4", "tcl8.5", "tcl8.6"];
const TCL9: &[&str] = &["tcl9.0", "tcl9.1"];

/// A reference, the text after it, and the releases that read it completely.
const CASES: &[(&str, &str, &[&str])] = &[
    ("$a(b)", "", ALL),
    ("$a(b(c)", ")", TCL8),
    ("$a([list p)])", "", ALL),
    ("$a($b(c))", "", ALL),
    ("$a($(k))", "", ALL),
    ("$a($b[c])", "", ALL),
    ("$a(1 + 2)", "", ALL),
    ("${a b}", "", ALL),
    ("${a{b}", "c}", TCL8),
    ("${a{b}c}", "", TCL9),
    ("$ns::x", "", ALL),
    ("$a:::b", "", ALL),
    ("$::::a", "", ALL),
    ("$a", ":b", ALL),
    ("$aŁ", "", &["tcl8.4"]),
    ("$a", "Ł", &["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]),
];

const DOLLAR: usize = "puts ".len();

#[test]
fn every_reader_ends_a_reference_where_the_owner_does() {
    for &(reference, rest, releases) in CASES {
        for &release in releases {
            let profile = tcl_lsp_core::profile_for_dialect(release);
            let config = LexerConfig::from_grammar(profile.grammar);
            let source = format!("puts {reference}{rest}");
            let at = format!("{release}: {source:?}");

            let extent = var_ref_extent(source.as_bytes(), DOLLAR, config)
                .unwrap_or_else(|| panic!("{at}: no extent"));
            assert!(extent.is_complete(), "{at}");
            assert_eq!(extent.end, DOLLAR + reference.len(), "{at}: owner");

            assert_eq!(lexer_end(&source, config), extent.end, "{at}: lexer");
            assert_eq!(
                expr_end(&source[DOLLAR..], profile) + DOLLAR,
                extent.end,
                "{at}: expr lexer"
            );

            let name_column = u32::try_from(DOLLAR + 1 + usize::from(extent.braced)).unwrap();
            assert_eq!(
                find_var_at_position(&source, 0, name_column, config).as_deref(),
                Some(extent.name_in(&source)),
                "{at}: hover"
            );

            // Minify may re-spell a reference (`$a:b` as `${a}:b`) but must
            // keep what it reads and the text after it.
            let registry = static_context_for(release).commands();
            let minified = minify_tcl(&format!("{source}\n"), profile, registry);
            let after = var_ref_extent(minified.as_bytes(), DOLLAR, config)
                .unwrap_or_else(|| panic!("{at}: minified {minified:?}"));
            assert!(after.is_complete(), "{at}: minified {minified:?}");
            assert_eq!(
                (
                    after.name_in(&minified),
                    after.index_in(&minified),
                    &minified[after.end..]
                ),
                (extent.name_in(&source), extent.index_in(&source), rest),
                "{at}: minified {minified:?}"
            );
        }
    }
}

/// The end of the lexer's first `Var` token, widened over a `${…}` closer.
fn lexer_end(source: &str, config: LexerConfig) -> usize {
    let (tokens, _) = Lexer::with_config(source, config)
        .tokenise_all_with_warnings()
        .expect("non-strict lexing never errors");
    let token = tokens
        .iter()
        .find(|token| token.kind == TokenType::Var)
        .expect("a Var token");
    let end = word_closer_offset_at(source, token.span).map_or(token.span.end(), |at| at + 1);
    end as usize
}

/// The end of the expr lexer's leading variable token.
fn expr_end(source: &str, profile: &tcl_dialect::DialectProfile) -> usize {
    let tokens = tokenise_expr_for_profile(source, profile);
    let first = tokens.first().expect("an expr token");
    assert_eq!(
        first.kind,
        ExprTokenType::Variable,
        "{source:?}: {tokens:?}"
    );
    first.end as usize + 1
}

/// Go-to-definition reads the name under the cursor by the document's release:
/// 8.4 tests the low byte of `Ł`, so `$aŁ` reads `aŁ` (tclsh 8.4.20 prints
/// `1`), where 8.5+ reads `a` and leaves `Ł` as text (tclsh 8.6.18 prints
/// `2Ł`).
#[test]
fn definition_follows_the_document_release() {
    let source = "set aŁ 1\nset a 2\nputs $aŁ\n";
    for (release, line) in [("tcl8.4", 0), ("tcl8.6", 1)] {
        let mut analyser = tcl_compiler::analyser::Analyser::new();
        let analysis = analyser.analyse(source, release).clone();
        let found = tcl_lsp_core::definition::definition(source, 2, 6, &analysis);
        assert_eq!(
            found
                .iter()
                .map(|range| range.start_line)
                .collect::<Vec<_>>(),
            [line],
            "{release}: {found:?}"
        );
    }
}

/// A receiver word with text after its reference is a different command, so
/// navigation from `$x-suffix bark` must not land on the method `x` holds.
/// tclsh 8.6.18 and 9.0.5: `set x [Dog new]; $x-suffix bark` fails with
/// `invalid command name "::oo::Obj<n>-suffix"`.
#[test]
fn receiver_with_trailing_text_is_not_the_variable() {
    let source = "oo::class create Dog {\n    method bark {} {}\n}\nset x [Dog new]\n$x bark\n$x-suffix bark\n";
    let mut analyser = tcl_compiler::analyser::Analyser::new();
    let analysis = analyser.analyse(source, "tcl8.6").clone();
    let whole = tcl_lsp_core::definition::definition(source, 4, 4, &analysis);
    assert_eq!(
        whole
            .iter()
            .map(|range| range.start_line)
            .collect::<Vec<_>>(),
        [1],
        "{whole:?}"
    );
    let suffixed = tcl_lsp_core::definition::definition(source, 5, 11, &analysis);
    assert!(suffixed.is_empty(), "{suffixed:?}");
}
