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
use tcl_lexer::Span;

#[test]
fn sidecar_stubs_load_nearest_dialect_bundle() {
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-sidecar-stubs-{}-{}",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    let nested = root.join("src");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(
        root.join("tcl8.6.tcl.stubs"),
        "# package API\nstub db_eval {sql script:body} -barrier\n",
    )
    .unwrap();
    let file = nested.join("main.tcl");
    let (commands, exprs) = scan_sidecar_stubs(Some(file.to_str().unwrap()), "tcl8.6");
    assert_eq!(exprs.len(), 0);
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].name, "db_eval");
    assert!(
        commands[0]
            .flags
            .contains(super::super::types::StubFlags::BARRIER)
    );
    let _ = std::fs::remove_dir_all(root);
}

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

#[test]
fn parse_param_list_reexport_works() {
    let params = parse_param_list(
        "a b {c default}",
        tcl_syntax::word_rules::WordValueRules::TCL,
    );
    assert_eq!(params.len(), 3);
    assert_eq!(params[0].name, "a");
    assert_eq!(params[2].name, "c");
    assert!(params[2].has_default);
}

#[test]
fn scan_stub_command_names_extracts_inline_stubs() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub my_cmd {arg1:var body:body} -loop
# tcl-lsp: stub my_eval {script:body} -barrier
# tcl-lsp: stubs-end
proc foo {} {}
";
    let names = scan_stub_command_names(src);
    assert!(names.contains("my_cmd"));
    assert!(names.contains("my_eval"));
    assert_eq!(names.len(), 2);
}

#[test]
fn scan_stub_command_names_ignores_outside_block() {
    let src = "\
# tcl-lsp: stub orphan_cmd {x:var}
# tcl-lsp: stubs-begin
# tcl-lsp: stub inside {x:var}
# tcl-lsp: stubs-end
# tcl-lsp: stub also_orphan {x:var}
";
    let names = scan_stub_command_names(src);
    assert!(names.contains("inside"));
    assert!(!names.contains("orphan_cmd"));
    assert!(!names.contains("also_orphan"));
}

#[test]
fn scan_stub_command_names_skips_expr_func_op_lines() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub expr-func sizeof 1
# tcl-lsp: stub expr-op contains 2
# tcl-lsp: stub regular_cmd {x:var}
# tcl-lsp: stubs-end
";
    let names = scan_stub_command_names(src);
    assert!(names.contains("regular_cmd"));
    assert!(!names.iter().any(|n| n.starts_with("expr-")));
}

#[test]
fn scan_stub_command_names_handles_multiple_blocks() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub a {x:var}
# tcl-lsp: stubs-end
proc foo {} {}
# tcl-lsp: stubs-begin
# tcl-lsp: stub b {y:var}
# tcl-lsp: stubs-end
";
    let names = scan_stub_command_names(src);
    assert!(names.contains("a"));
    assert!(names.contains("b"));
}

#[test]
fn scan_stub_command_names_empty_source() {
    let names = scan_stub_command_names("");
    assert_eq!(names.len(), 0);
}

// -- ``parse_command_stub`` + ``parse_expr_stub`` tests

fn cmd_stub(line: &str) -> Option<super::super::types::StubCommandDef> {
    let body = line.trim_start_matches('#').trim_start();
    let after_prefix = strip_tcl_lsp_prefix(body);
    let line_len = u32::try_from(line.len()).expect("test fixture fits in u32");
    parse_command_stub(after_prefix, Span::new(0, line_len))
}

fn expr_stub(line: &str) -> Option<(&'static str, String, u32)> {
    let body = line.trim_start_matches('#').trim_start();
    let after_prefix = strip_tcl_lsp_prefix(body);
    parse_expr_stub(after_prefix).map(|(k, n, a)| (k, n.to_string(), a))
}

#[test]
fn parse_command_stub_simple_command() {
    let stub = cmd_stub("# tcl-lsp: stub my_cmd {arg1 arg2}").unwrap();
    assert_eq!(stub.name, "my_cmd");
    assert_eq!(stub.args.len(), 2);
    assert_eq!(stub.args[0].name, "arg1");
    assert_eq!(stub.args[0].role, "value");
    assert_eq!(stub.args[1].name, "arg2");
}

#[test]
fn parse_command_stub_with_roles() {
    let stub =
        cmd_stub("# tcl-lsp: stub foreach_in_collection {varName:var collection body:body} -loop")
            .unwrap();
    assert_eq!(stub.name, "foreach_in_collection");
    assert_eq!(stub.args[0].role, "var");
    assert_eq!(stub.args[1].role, "value");
    assert_eq!(stub.args[2].role, "body");
    assert!(stub.flags.contains(super::super::types::StubFlags::LOOP));
    assert!(!stub.flags.contains(super::super::types::StubFlags::BARRIER));
}

#[test]
fn parse_command_stub_all_flags() {
    let stub =
        cmd_stub("# tcl-lsp: stub dangerous {script:body} -barrier -unsafe -mutator -scope_alias")
            .unwrap();
    assert!(stub.flags.contains(super::super::types::StubFlags::BARRIER));
    assert!(stub.flags.contains(super::super::types::StubFlags::UNSAFE));
    assert!(stub.flags.contains(super::super::types::StubFlags::MUTATOR));
    assert!(
        stub.flags
            .contains(super::super::types::StubFlags::SCOPE_ALIAS)
    );
    assert!(!stub.flags.contains(super::super::types::StubFlags::PURE));
    assert!(!stub.flags.contains(super::super::types::StubFlags::LOOP));
}

/// #2138: each stub flag lands on the catalogue field it names in the
/// declaration the document's command surface answers with.
#[test]
fn stub_flags_reach_their_declared_command_fields() {
    use tcl_registry::Traits;
    let declared = |flags: &str| {
        cmd_stub(&format!("# tcl-lsp: stub probe {{a}} {flags}"))
            .unwrap()
            .to_declared_command()
    };
    for (flag, traits) in [
        ("-barrier", Traits::CREATES_DYNAMIC_BARRIER),
        ("-loop", Traits::HAS_LOOP_BODY),
        ("-scope_alias", Traits::CREATES_SCOPE_ALIAS),
        ("-unsafe", Traits::UNSAFE.union(Traits::SAFE_INTERP_HIDDEN)),
        ("-mutator", Traits::READS_BEFORE_WRITE),
    ] {
        assert!(declared(flag).traits.contains(traits), "{flag}");
        assert!(!declared("").traits.contains(traits), "{flag}");
    }
    // `-pure` is the document's own statement, on the declaration's own
    // field rather than a trait (issue #1712).
    assert!(declared("-pure").pure && !declared("").pure);
    assert_ne!(declared("-mutator").side_effects, []);
    assert_eq!(declared("").side_effects, []);
}

#[test]
fn parse_command_stub_extension_flag() {
    let stub = cmd_stub("# tcl-lsp: stub pkga_calc {sub args} -extension -pure").unwrap();
    assert!(
        stub.flags
            .contains(super::super::types::StubFlags::EXTENSION)
    );
    assert!(stub.flags.contains(super::super::types::StubFlags::PURE));
    let plain = cmd_stub("# tcl-lsp: stub pkga_calc {sub args} -pure").unwrap();
    assert!(
        !plain
            .flags
            .contains(super::super::types::StubFlags::EXTENSION)
    );
    let sidecar = cmd_stub("stub pkga_calc {sub args} -extension").unwrap();
    assert!(
        sidecar
            .flags
            .contains(super::super::types::StubFlags::EXTENSION)
    );
}

#[test]
fn parse_command_stub_frame_effect() {
    use tcl_registry::model::DeclaredFrameEffect;
    let frame = |line: &str| cmd_stub(line).expect("a stub").frame;
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql}"),
        DeclaredFrameEffect::Unstated
    );
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql} -frame own"),
        DeclaredFrameEffect::Stated(None)
    );
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql} -pure -frame none"),
        DeclaredFrameEffect::Stated(None)
    );
    assert_eq!(
        frame("stub db_bind {spec} -frame caller"),
        DeclaredFrameEffect::Stated(Some(DeclaredFrameEffect::CALLER))
    );
    // The last word written wins; a word the grammar does not know, or
    // none at all, states nothing, as an unrecognised flag does.
    assert_eq!(
        frame("# tcl-lsp: stub db_bind {spec} -frame caller -frame own"),
        DeclaredFrameEffect::Stated(None)
    );
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql} -frame upvar"),
        DeclaredFrameEffect::Unstated
    );
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql} -frame"),
        DeclaredFrameEffect::Unstated
    );
    // The frame words are no flags of their own.
    let stub = cmd_stub("# tcl-lsp: stub db_query {sql} -frame own -pure").unwrap();
    assert_eq!(stub.flags, super::super::types::StubFlags::PURE);
    assert_eq!(
        stub.to_declared_command().frame_effect,
        DeclaredFrameEffect::Stated(None)
    );
}

#[test]
fn parse_command_stub_optional_args() {
    let stub = cmd_stub("# tcl-lsp: stub redirect {?-file? target body:body}").unwrap();
    assert!(stub.args[0].optional);
    assert_eq!(stub.args[0].name, "-file");
    assert!(!stub.args[1].optional);
}

#[test]
fn parse_command_stub_bare_format() {
    let stub = cmd_stub("stub get_cells {pattern:pattern} -pure").unwrap();
    assert_eq!(stub.name, "get_cells");
    assert!(stub.flags.contains(super::super::types::StubFlags::PURE));
}

#[test]
fn parse_command_stub_invalid_role_returns_none() {
    assert!(cmd_stub("# tcl-lsp: stub bad {arg:invalid_role}").is_none());
}

#[test]
fn parse_command_stub_not_a_stub_returns_none() {
    assert!(cmd_stub("# just a regular comment").is_none());
}

#[test]
fn multibyte_comment_before_keyword_length_does_not_panic() {
    // A non-ASCII byte (an em dash here) landing inside the
    // `tcl-lsp` / `stub` / `expr-func` / `expr-op` keyword's byte
    // length must simply not match, where a raw `s[..len]` slice
    // would panic. Each string below is crafted so the em
    // dash straddles the exact byte offset the check compares.
    assert!(cmd_stub("# st—b my_cmd {arg}").is_none());
    assert!(cmd_stub("# abcde—z not a stub").is_none());
    assert!(expr_stub("# st—b my_cmd {arg}").is_none());
    assert!(expr_stub("# tcl-lsp: stub expr-fun—c sizeof 1").is_none());
}

#[test]
fn parse_command_stub_empty_args() {
    let stub = cmd_stub("# tcl-lsp: stub no_args {} -pure").unwrap();
    assert_eq!(stub.args, [] as [crate::analyser::types::StubArgDef; 0]);
    assert!(stub.flags.contains(super::super::types::StubFlags::PURE));
}

#[test]
fn parse_command_stub_no_command_name_returns_none() {
    assert!(cmd_stub("# tcl-lsp: stub").is_none());
}

#[test]
fn parse_command_stub_unclosed_optional_marker() {
    // A ``?arg`` without closing ``?`` is treated as a
    // regular argument name.
    let stub = cmd_stub("# tcl-lsp: stub cmd {?arg}").unwrap();
    assert!(!stub.args[0].optional);
    assert_eq!(stub.args[0].name, "?arg");
}

#[test]
fn parse_command_stub_missing_brace_block_rejected() {
    // The ``{ARGS}`` block is required.
    assert!(cmd_stub("# tcl-lsp: stub bare_name").is_none());
}

#[test]
fn parse_expr_stub_func() {
    let (kind, name, arity) = expr_stub("# tcl-lsp: stub expr-func sizeof 1").unwrap();
    assert_eq!(kind, "function");
    assert_eq!(name, "sizeof");
    assert_eq!(arity, 1);
}

#[test]
fn parse_expr_stub_op() {
    let (kind, name, arity) = expr_stub("# tcl-lsp: stub expr-op contains 2").unwrap();
    assert_eq!(kind, "operator");
    assert_eq!(name, "contains");
    assert_eq!(arity, 2);
}

#[test]
fn parse_expr_stub_default_func_arity() {
    let (_, _, arity) = expr_stub("stub expr-func myfunc").unwrap();
    assert_eq!(arity, 1);
}

#[test]
fn parse_expr_stub_default_op_arity() {
    let (_, _, arity) = expr_stub("stub expr-op myop").unwrap();
    assert_eq!(arity, 2);
}

#[test]
fn parse_expr_stub_not_expr_returns_none() {
    assert!(expr_stub("stub get_cells {pattern:pattern}").is_none());
}

#[test]
fn scan_source_for_stubs_populates_args_and_flags() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub foreach_in_collection {varName:var collection body:body} -loop
# tcl-lsp: stub my_eval {script:body} -barrier
# tcl-lsp: stubs-end
proc foo {} {}
";
    let (cmds, exprs) = scan_source_for_stubs(src);
    assert_eq!(exprs, [] as [crate::analyser::types::StubExprDef; 0]);
    assert_eq!(cmds.len(), 2);
    let foreach = cmds
        .iter()
        .find(|c| c.name == "foreach_in_collection")
        .unwrap();
    assert!(foreach.flags.contains(super::super::types::StubFlags::LOOP));
    assert_eq!(foreach.args.len(), 3);
    assert_eq!(foreach.args[0].role, "var");
    assert_eq!(foreach.args[2].role, "body");
    let myeval = cmds.iter().find(|c| c.name == "my_eval").unwrap();
    assert!(
        myeval
            .flags
            .contains(super::super::types::StubFlags::BARRIER)
    );
    assert!(!myeval.flags.contains(super::super::types::StubFlags::LOOP));
}

#[test]
fn scan_source_for_stubs_carries_expr_arity() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub expr-func sizeof 3
# tcl-lsp: stub expr-op contains
# tcl-lsp: stubs-end
";
    let (_, exprs) = scan_source_for_stubs(src);
    assert_eq!(exprs.len(), 2);
    let sizeof = exprs.iter().find(|e| e.name == "sizeof").unwrap();
    assert_eq!(sizeof.kind, "function");
    assert_eq!(sizeof.arity, 3);
    let contains = exprs.iter().find(|e| e.name == "contains").unwrap();
    assert_eq!(contains.kind, "operator");
    assert_eq!(contains.arity, 2);
}

#[test]
fn scan_source_for_stubs_drops_invalid_role() {
    // The whole stub is dropped when any token uses an
    // unrecognised role.
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub good {arg:var}
# tcl-lsp: stub bad {arg:bogus}
# tcl-lsp: stubs-end
";
    let (cmds, _) = scan_source_for_stubs(src);
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].name, "good");
}

#[test]
fn scan_source_for_stubs_handles_non_ascii_comments() {
    // A `#` comment opening with a multi-byte char would panic
    // `matches_marker`'s byte slicing (`s[..7]` splitting inside the
    // char). Boundary-safe `str::get` must simply not match.
    let src = "\
# ═══ banner ═══
# tcl-lsp: stubs-begin
# tcl-lsp: stub good {arg:var}
# tcl-lsp: stubs-end
";
    let (cmds, _) = scan_source_for_stubs(src);
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].name, "good");
}
