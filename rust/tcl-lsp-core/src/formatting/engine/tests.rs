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

/// The seam's analyser ingress — the profile every test names a
/// dialect through (the exact twin of the retired name resolver).
fn profile_of(name: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(name).analyser_profile()
}

#[test]
fn count_body_commands_counts_top_level_statements() {
    // naming.editor.original-source-whitespace-geometry
    // docs/design/analysis/name-resolution-proofs/original-source-whitespace-geometry.md
    let config = FormatterConfig::default().lexer_config();
    for (source, expected) in [
        ("", 0),
        ("  \n ", 0),
        ("puts hi", 1),
        ("puts a\nputs b", 2),
        ("puts a; puts b", 2),
        ("set x {a; b}", 1),
        ("set x [expr {1; 2}]", 1),
        ("puts \"a; b\"", 1),
        ("# ignored; comment\nputs hi", 1),
    ] {
        assert_eq!(
            count_body_commands(source, config),
            Some(expected),
            "{source:?}"
        );
    }
    assert!(count_body_commands("puts \"missing", config).is_none());
}

#[test]
fn command_count_retains_complete_body_grammar() {
    // naming.editor.original-source-whitespace-geometry
    // docs/design/analysis/name-resolution-proofs/original-source-whitespace-geometry.md
    let source = "puts x\n{y}";
    let config = FormatterConfig::default().lexer_config();
    assert_eq!(count_body_commands(source, config), Some(2));
    let continued = tcl_lexer::LexerConfig {
        brace_line_continuation: tcl_dialect::BraceLineContinuation::Continues,
        ..config
    };
    assert_eq!(count_body_commands(source, continued), Some(1));
    let strict = tcl_lexer::LexerConfig {
        strict_quoting: true,
        ..config
    };
    assert!(count_body_commands("puts {missing", strict).is_none());
}

#[test]
fn trim_still_strips_structural_trailing_whitespace() {
    // Ordinary code lines (outside any literal) are still trimmed.
    let out =
        trim_trailing_ws_preserving_literals("set a 1   \nset b 2   ", &FormatterConfig::default());
    assert_eq!(out, "set a 1\nset b 2");
}

fn original_list_arg(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> (FormatterConfig, CommandArg) {
    let config = FormatterConfig::for_profile(profile);
    let lexer_config = config.lexer_config();
    let image = tcl_lexer::SourceImage::document(source);
    let plan = tcl_lexer::native_script_words_in(
        image,
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        lexer_config,
    )
    .unwrap();
    let word = &plan.commands[0].words[0];
    let policy = tcl_native_model::InvocationDialect::of_profile(profile)
        .authored_name_policy()
        .unwrap();
    let key = tcl_names::word::SignatureSourceNameKey::from_original_native_word(
        word,
        WordValueRules::from_config(&lexer_config),
        policy,
    )
    .unwrap();
    let map = SourceMap::new(source);
    let tokens = Lexer::with_config(source, lexer_config)
        .tokenise_all()
        .unwrap();
    let mut command = parse_commands(source, &map, &tokens, lexer_config)
        .unwrap()
        .0
        .remove(0);
    let mut arg = command.args.remove(0);
    arg.kind = ArgKind::ParamList;
    arg.original_word = Some(word.clone());
    arg.original_input =
        Some(tcl_compiler::signature_scan::scope::SignatureSourceNameInput::OriginalWord(key));
    (config, arg)
}

#[test]
fn original_param_spacing_retains_native_children_and_opaque_units() {
    // Implementation contract: naming.editor.original-native-formal-list-formatting
    // docs/design/analysis/name-resolution-proofs/original-native-formal-list-formatting.md
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = profile_of(name);
        for (source, expected) in [
            ("{a    b}", "{a b}"),
            (r"{a\ b    c}", "{{a b} c}"),
            (r"{{a\uD800 default}    b}", r"{{a\uD800 default} b}"),
        ] {
            let (config, arg) = original_list_arg(source, profile);
            let map = SourceMap::new(source);
            assert_eq!(
                render_param_list_arg(&map, &arg, &config, false),
                expected,
                "{name}"
            );
        }
        let opaque = r"{a\uD800    b}";
        let (config, arg) = original_list_arg(opaque, profile);
        let map = SourceMap::new(opaque);
        assert!(
            normalise_original_param_list(
                arg.original_word.as_ref().unwrap(),
                arg.original_input.as_ref().unwrap(),
                &config,
            )
            .is_none(),
            "{name}"
        );
        assert_eq!(
            render_param_list_arg(&map, &arg, &config, false),
            opaque,
            "{name}"
        );
        let source = "{😀    b}";
        let (config, arg) = original_list_arg(source, profile);
        let expected = if name.starts_with("tcl8.") {
            source
        } else {
            "{😀 b}"
        };
        assert_eq!(
            render_param_list_arg(&SourceMap::new(source), &arg, &config, false),
            expected,
            "{name}"
        );
    }
}

#[test]
fn original_param_spacing_declines_foreign_word_and_full_config() {
    // Implementation contract: naming.editor.original-native-formal-list-formatting
    // docs/design/analysis/name-resolution-proofs/original-native-formal-list-formatting.md
    let source = "{a    b}";
    let (config, mut arg) = original_list_arg(source, profile_of("tcl8.6"));
    let word = arg.original_word.as_ref().unwrap();
    let input = arg.original_input.as_ref().unwrap();
    let mut changed = config.clone();
    let mut lexer = config.lexer_config();
    lexer.strict_quoting = !lexer.strict_quoting;
    changed.lexer_config_override = Some(lexer);
    assert!(normalise_original_param_list(word, input, &changed).is_none());
    let (_, foreign) = original_list_arg(" {a    b}", profile_of("tcl8.6"));
    assert!(
        normalise_original_param_list(word, foreign.original_input.as_ref().unwrap(), &config)
            .is_none()
    );
    arg.original_input = None;
    assert_eq!(
        render_param_list_arg(&SourceMap::new(source), &arg, &config, false),
        source
    );
}

#[test]
fn original_lambda_spacing_checks_nested_formals_before_emission() {
    // Implementation contract: naming.editor.original-native-formal-list-formatting
    // docs/design/analysis/name-resolution-proofs/original-native-formal-list-formatting.md
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = profile_of(name);
        for source in [r"{{a\uD800    b} {puts    ok}}", r"{a\\uD800 {puts    ok}}"] {
            let (config, mut arg) = original_list_arg(source, profile);
            arg.kind = ArgKind::LambdaLiteral;
            arg.formatted_body = Some("puts ok".to_owned());
            assert_eq!(
                render_lambda_literal_arg(
                    &SourceMap::new(source),
                    &arg,
                    &config,
                    "",
                    0,
                    false,
                    false,
                ),
                source,
                "{name}"
            );
        }
        let source = "{{a    b} {puts    ok} ::N}";
        let (config, mut arg) = original_list_arg(source, profile);
        arg.kind = ArgKind::LambdaLiteral;
        arg.formatted_body = Some("puts ok".to_owned());
        assert_eq!(
            render_lambda_literal_arg(&SourceMap::new(source), &arg, &config, "", 0, false, false,),
            "{{a b} { puts ok } ::N}",
            "{name}"
        );
    }
}

#[test]
fn expression_wrapping_preserves_string_terms_and_declines_comments() {
    // naming.editor.original-source-whitespace-geometry
    // docs/design/analysis/name-resolution-proofs/original-source-whitespace-geometry.md
    let config = FormatterConfig::for_profile(profile_of("tcl9.0"));
    let expression = "\"a  b\" eq \"a  b\" && [string equal {c   d} {c   d}]";
    let wrapped = wrap_braced_expr(expression, &config, 0).unwrap();
    assert!(wrapped.contains("\"a  b\" eq \"a  b\""), "{wrapped}");
    assert!(
        wrapped.contains("[string equal {c   d} {c   d}]"),
        "{wrapped}"
    );
    assert!(wrap_braced_expr("1 # && comment\n&& 2", &config, 0).is_none());
    assert!(wrap_braced_expr("1 && \"missing quote", &config, 0).is_none());
}
