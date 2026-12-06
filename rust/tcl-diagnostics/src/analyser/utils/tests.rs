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
use std::collections::HashSet;
use tcl_lexer::Span;

#[test]
fn parse_file_suppression_finds_codes() {
    let src = "# tcl-lsp: disable=W210,W211\nproc foo {} {}\n";
    let codes = parse_file_suppression(src);
    assert!(codes.contains("W210"));
    assert!(codes.contains("W211"));
    assert_eq!(codes.len(), 2);
}

#[test]
fn parse_file_suppression_handles_whitespace_and_case() {
    let src = "  #  TCL-LSP : DISABLE = W210  W211  \n\n# more\nproc foo {} {}\n";
    let codes = parse_file_suppression(src);
    assert!(codes.contains("W210"));
    assert!(codes.contains("W211"));
}

#[test]
fn parse_file_suppression_stops_at_first_non_comment() {
    let src = "# tcl-lsp: disable=W210\nproc foo {} {}\n# tcl-lsp: disable=W211\n";
    let codes = parse_file_suppression(src);
    assert!(codes.contains("W210"));
    assert!(!codes.contains("W211"));
}

#[test]
fn parse_file_suppression_skips_blank_lines() {
    let src = "\n\n# tcl-lsp: disable=W210\n\nproc foo {} {}\n";
    let codes = parse_file_suppression(src);
    assert!(codes.contains("W210"));
}

#[test]
fn parse_file_suppression_handles_wildcard() {
    let src = "# tcl-lsp: disable=*\nproc foo {} {}\n";
    let codes = parse_file_suppression(src);
    assert!(codes.contains("*"));
}

#[test]
fn parse_file_suppression_no_directive_returns_empty() {
    let src = "# Just a comment\nproc foo {} {}\n";
    let codes = parse_file_suppression(src);
    assert_eq!(codes.len(), 0);
}

/// The `package … provides …` directive is read anywhere in
/// the file and names the loading package, so it does not depend on where
/// it sits.
#[test]
fn parse_provides_directives_read_edges_from_the_whole_file() {
    let src = "# tcl-lsp: package myExtension provides Tk\n\
                   package require myExtension\n\
                   proc build {} {\n\
                   \x20   # TCL-LSP: Package bigWrapper Provides Img snit\n\
                   }\n\
                   # tcl-lsp: package myExtension provides Tk Img\n";
    assert_eq!(
        parse_provides_directives(src),
        vec![
            (
                "myExtension".to_owned(),
                vec!["Tk".to_owned(), "Img".to_owned()],
            ),
            (
                "bigWrapper".to_owned(),
                vec!["Img".to_owned(), "snit".to_owned()],
            ),
        ],
        "edges merge per loader, in first-declaration order",
    );
}

/// A directive that declares no edge, and the neighbouring members of the
/// `# tcl-lsp:` family, are not this one.
#[test]
fn parse_provides_directives_ignore_other_shapes() {
    for src in [
        "# tcl-lsp: package myExtension provides\n",
        "# tcl-lsp: package myExtension\n",
        "# tcl-lsp: package provides Tk\n",
        "# tcl-lsp: packages myExtension provides Tk\n",
        "# tcl-lsp: supports Tk 8.5-8.6\n",
        "# tcl-lsp: disable=W120\n",
        "# tcl-lsp: stub myproc {a b}\n",
        "set x {package require Tk}\n",
    ] {
        assert_eq!(
            parse_provides_directives(src).len(),
            0,
            "must declare no edge: {src:?}"
        );
    }
}

#[test]
fn parse_supports_directives_reads_the_top_of_file_block() {
    // Multi-clause ranges, case-insensitive keywords, and one
    // declaration per provider (a later line replaces the earlier).
    let src = "# tcl-lsp: supports tcl 8.5-9.0\n\
                   # TCL-LSP: Supports Tk 8.5 8.6\n\
                   # tcl-lsp: supports tcl 8.6\n\
                   proc foo {} {}\n\
                   # tcl-lsp: supports struct 1.5-2.2\n";
    let declarations = parse_supports_directives(src);
    assert_eq!(
        declarations,
        vec![
            ("Tk".to_owned(), "8.5 8.6".to_owned()),
            ("tcl".to_owned(), "8.6".to_owned()),
        ],
        "the tcl redeclaration replaces; the post-code directive is out of the scan window"
    );
    // Not-this-directive shapes declare nothing.
    for line in [
        "# tcl-lsp: supports\n",
        "# tcl-lsp: supportsx tcl 8.5\n",
        "# tcl-lsp: supports tcl\n",
        "# tcl-lsp: disable=W150\n",
        "# supports tcl 8.5\n",
        "# — tcl-lsp: supports tcl 8.5\n",
    ] {
        assert_eq!(parse_supports_directives(line).len(), 0, "{line:?}");
    }
}

#[test]
fn parse_file_suppression_multibyte_leading_comment_does_not_panic() {
    // A fixed-byte-offset keyword check that sliced `line[..kw_end]` /
    // `line[..dis_end]` unconditionally would panic
    // (`byte index N is not a char boundary`) whenever a multi-byte
    // UTF-8 character — an em dash, an accented letter, any ordinary
    // non-ASCII text — straddles that offset. Neither of these is
    // adversarial input: both are plausible header-comment text.
    //
    // An em dash a few bytes into the leading comment straddles the
    // "tcl-lsp" keyword's 7-byte check.
    let em_dash_early = "# E001 \u{2014} missing dispatch word\nproc foo {} {}\n";
    assert_eq!(parse_file_suppression(em_dash_early).len(), 0);

    // An em dash inside the post-colon text straddles the "disable"
    // keyword's own 7-byte check.
    let em_dash_after_colon = "# tcl-lsp: abcdef\u{2014}ghi\nproc foo {} {}\n";
    assert_eq!(parse_file_suppression(em_dash_after_colon).len(), 0);
}

#[test]
fn line_suppressed_honours_the_named_code_the_wildcard_and_the_file_bucket() {
    // The one contract every diagnostic surface asks through: an exact code
    // match on the line, the `"*"` wildcard a bare `# noqa` records, and the
    // file-wide `-1` bucket a `# tcl-lsp: disable=…` directive fills.
    let mut map: HashMap<i32, HashSet<String>> = HashMap::new();
    map.insert(3, std::iter::once("W210".to_owned()).collect());
    map.insert(4, std::iter::once("*".to_owned()).collect());

    assert!(line_suppressed("W210", 3, &map));
    assert!(
        !line_suppressed("W211", 3, &map),
        "another code on that line"
    );
    assert!(!line_suppressed("W210", 2, &map), "another line");
    assert!(
        line_suppressed("S100", 4, &map),
        "the wildcard takes every code"
    );

    map.insert(
        FILE_SUPPRESS_KEY,
        std::iter::once("S100".to_owned()).collect(),
    );
    assert!(
        line_suppressed("S100", 99, &map),
        "the file bucket applies to every line"
    );
    assert!(!line_suppressed("W211", 99, &map));
}

#[test]
fn line_suppressed_is_false_for_an_empty_map() {
    let map: HashMap<i32, HashSet<String>> = HashMap::new();
    assert!(!line_suppressed("W210", 0, &map));
    assert!(!line_suppressed("W210", FILE_SUPPRESS_KEY, &map));
}

#[test]
fn parse_noqa_marker_reads_the_documented_shapes_and_rejects_prose() {
    // Bare and coded directives, including the coded form after an
    // explanatory prefix.
    assert!(
        parse_noqa_marker("# noqa")
            .expect("bare directive")
            .contains("*")
    );
    assert!(
        parse_noqa_marker("noqa")
            .expect("directive without the `#`")
            .contains("*")
    );
    assert!(
        parse_noqa_marker("# noqa: W210, W211")
            .expect("coded directive")
            .contains("W211")
    );
    assert!(
        parse_noqa_marker("# see #123, noqa: W210")
            .expect("coded directive after a prefix")
            .contains("W210")
    );
    assert!(
        parse_noqa_marker("# noqa:")
            .expect("directive naming nothing")
            .contains("*")
    );

    // Prose that only mentions the word, and a word that merely ends in
    // it, are not directives.
    for prose in [
        "# do not use noqa here",
        "# noqa is how you would silence this",
        "# renoqa: W210",
        "# ordinary comment",
    ] {
        assert!(
            parse_noqa_marker(prose).is_none(),
            "prose must not be a directive: {prose}"
        );
    }
}

#[test]
fn original_comment_projection_keeps_whole_image_geometry_and_declines_unmapped_text() {
    // naming.core.original-comment-source-context
    // docs/design/analysis/name-resolution-proofs/core-original-comment-source-context.md
    let source = "hold {\n    # café 😀 \\\n    puts hidden\n}\n";
    let image = tcl_lexer::SourceImage::document(source);
    let start = u32::try_from(source.find('\n').unwrap() + 1).unwrap();
    let end = u32::try_from(source.rfind('}').unwrap()).unwrap();
    let config = tcl_lexer::LexerConfig::for_file_dialect("tcl8.6");
    let facts =
        original_script_comment_facts(&image, &[(Span::new(start, end), 1)], config).unwrap();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].line, 1);
    assert_eq!(
        source.get(facts[0].span.as_range()),
        Some(facts[0].text.as_str())
    );
    let inline = tcl_lexer::SourceImage::document("hold {# inline \\\nputs hidden\n}");
    let inline_end = u32::try_from(inline.len() - 1).unwrap();
    assert_eq!(
        original_script_comment_facts(&inline, &[(Span::new(6, inline_end), 1)], config).unwrap(),
        [] as [crate::analyser::utils::ScriptCommentFact; 0]
    );
    let bad_boundary = u32::try_from(source.find('é').unwrap() + 1).unwrap();
    assert!(
        original_script_comment_facts(&image, &[(Span::new(bad_boundary, end), 1)], config)
            .is_none()
    );
    assert!(
        original_script_comment_facts(&image, &[(Span::new(start, u32::MAX), 1)], config).is_none()
    );
    let opaque = tcl_lexer::SourceImage::native(std::sync::Arc::<[u8]>::from([0xff]));
    assert!(original_script_comment_facts(&opaque, &[(Span::new(0, 1), 0)], config).is_none());
}

#[test]
fn parse_file_suppression_caps_at_scan_lines() {
    // 200 blank/comment lines, directive at line 150 — should
    // NOT be picked up because the cap is 100.
    let mut src = String::new();
    for _ in 0..150 {
        src.push_str("# noise\n");
    }
    src.push_str("# tcl-lsp: disable=W210\n");
    let codes = parse_file_suppression(&src);
    assert_eq!(codes.len(), 0);
}

#[test]
fn format_literal_truncates_long_values() {
    let long = "a".repeat(50);
    let formatted = format_literal_for_message(&long);
    assert!(formatted.ends_with("..."));
    // 37 chars + 3 dots = 40 chars total.
    assert_eq!(formatted.chars().count(), 40);
}

#[test]
fn format_literal_replaces_newlines() {
    assert_eq!(format_literal_for_message("a\nb"), "a\\nb");
}

#[test]
fn format_literal_short_passes_through() {
    assert_eq!(format_literal_for_message("hello"), "hello");
}

#[test]
fn possible_paste_fingerprint_assign_const() {
    let stmt = Statement::AssignConst {
        name: "x".to_string(),
        value: "  hello  ".to_string(),
        span: Span::new(0, 0),
        name_braced: false,
        value_span: None,
    };
    assert_eq!(
        possible_paste_fingerprint(&stmt),
        Some(("x".to_string(), "hello".to_string()))
    );
}

fn assign_value(value: &str) -> Statement {
    Statement::AssignValue {
        name: "x".to_string(),
        value: value.to_string(),
        span: Span::new(0, 0),
        name_braced: false,
        value_needs_backsubst: false,
        tokens: None,
    }
}

#[test]
fn possible_paste_fingerprint_assign_value_with_dollar_rejected() {
    assert_eq!(possible_paste_fingerprint(&assign_value("$y")), None);
}

#[test]
fn possible_paste_fingerprint_assign_value_with_bracket_rejected() {
    assert_eq!(possible_paste_fingerprint(&assign_value("[expr 1]")), None);
}

#[test]
fn possible_paste_fingerprint_assign_value_pure_literal() {
    assert_eq!(
        possible_paste_fingerprint(&assign_value("  hello  ")),
        Some(("x".to_string(), "hello".to_string()))
    );
}

#[test]
fn possible_paste_fingerprint_other_stmt_returns_none() {
    // A non-assign statement — return.
    let stmt = Statement::Return {
        expr_base: None,
        tokens: None,
        value: None,
        value_word: None,
        expr: None,
        command_binding: None,
        braced: false,
        span: Span::new(0, 0),
    };
    assert_eq!(possible_paste_fingerprint(&stmt), None);
}

#[test]
fn argv_with_word_spans_is_identity() {
    // The segmenter already widens; this helper is a
    // transparent passthrough.
    use tcl_lexer::TokenType;
    let tok = Token::new(TokenType::Esc, Span::new(0, 4));
    let argv = vec![tok];
    let result = argv_with_word_spans(argv.clone(), &[]);
    assert_eq!(result, argv);
}
