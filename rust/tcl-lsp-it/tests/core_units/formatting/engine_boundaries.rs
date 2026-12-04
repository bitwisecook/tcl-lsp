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

use super::{analyse_for_formatting, fmt_dialect, fmt_with, profile_of};
use tcl_ide_format::formatting::{
    FormatterConfig, format_tcl_with_input, formatting_with_analysis,
};
use tcl_lexer::{
    LexerConfig, NativeScriptWordsPlan, SourceImage, Span, native_script_words_in,
    word_parts::scan_var_ref,
};
use tcl_model::input::ResolvedAnalysisInput;

fn body_words(source: &str, grammar: LexerConfig) -> NativeScriptWordsPlan {
    native_script_words_in(
        SourceImage::document(source),
        Span::new(0, u32::try_from(source.len()).unwrap()),
        grammar,
    )
    .unwrap()
}

#[test]
fn count_body_commands_counts_top_level_statements() {
    // naming.editor.original-source-whitespace-geometry
    let grammar = FormatterConfig::default().lexer_config();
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
        let plan = body_words(source, grammar);
        assert!(plan.fatal_tail.is_none(), "{source:?}");
        assert_eq!(plan.commands.len(), expected, "{source:?}");
    }
    assert!(body_words("puts \"missing", grammar).fatal_tail.is_some());
}

#[test]
fn command_count_retains_complete_body_grammar() {
    // naming.editor.original-source-whitespace-geometry
    let source = "puts x\n{y}";
    let grammar = FormatterConfig::default().lexer_config();
    let continued = LexerConfig {
        brace_line_continuation: tcl_dialect::BraceLineContinuation::Continues,
        ..grammar
    };
    for (grammar, expected) in [(grammar, 2), (continued, 1)] {
        let plan = body_words(source, grammar);
        assert!(plan.fatal_tail.is_none());
        assert_eq!(plan.commands.len(), expected);
    }
    let strict = LexerConfig {
        strict_quoting: true,
        ..grammar
    };
    assert!(body_words("puts {missing", strict).fatal_tail.is_some());
}

#[test]
fn trim_still_strips_structural_trailing_whitespace() {
    super::super::install_surfaces();
    let config = FormatterConfig {
        ensure_final_newline: false,
        trim_trailing_whitespace: true,
        ..FormatterConfig::default()
    };
    assert_eq!(
        fmt_with("set a 1   \nset b 2   ", &config),
        "set a 1\nset b 2"
    );
    assert_eq!(
        fmt_with("set a \"one   \ntwo\"   ", &config),
        "set a \"one   \ntwo\""
    );
}

#[test]
fn original_param_spacing_retains_native_children_and_opaque_units() {
    // naming.editor.original-native-formal-list-formatting
    super::super::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = profile_of(dialect);
        let unicode = if dialect.starts_with("tcl8.") {
            "{😀    b}"
        } else {
            "{😀 b}"
        };
        for (formals, expected) in [
            ("{a    b}", "{a b}"),
            (r"{a\ b    c}", "{{a b} c}"),
            (r"{{a\uD800 default}    b}", r"{{a\uD800 default} b}"),
            (r"{a\uD800    b}", r"{a\uD800    b}"),
            ("{😀    b}", unicode),
        ] {
            let source = format!("proc p {formals} {{return}}\n");
            let formatted = fmt_dialect(&source, profile);
            assert!(
                formatted.starts_with(&format!("proc p {expected} ")),
                "{dialect}: {source:?} -> {formatted:?}"
            );
        }
    }
}

#[test]
fn original_param_spacing_declines_foreign_word_and_full_config() {
    // naming.editor.original-native-formal-list-formatting
    super::super::install_surfaces();
    let profile = profile_of("tcl8.6");
    let config = FormatterConfig::for_profile(profile);
    let grammar = config.lexer_config();
    let selected_grammar = LexerConfig {
        strict_quoting: !grammar.strict_quoting,
        ..grammar
    };
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        selected_grammar,
    );
    let source = "proc p {a    b} {return}\n";
    let analysis = analyse_for_formatting(source, &input);
    let edits = formatting_with_analysis(source, &config, &analysis);
    let [edit] = edits.as_slice() else {
        panic!("expected one edit for the current source: {edits:?}");
    };
    assert!(edit.new_text.starts_with("proc p {a b} "));

    let other_input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        grammar,
    );
    let output = format_tcl_with_input(source, &config, &input, |source, _| {
        analyse_for_formatting(source, &other_input)
    });
    assert!(output.starts_with("proc p {a    b} "), "{output:?}");

    let shifted = " proc p {a    b} {return}\n";
    assert_eq!(
        formatting_with_analysis(shifted, &config, &analysis),
        [] as [tcl_ide_model::positions::TextEdit; 0]
    );
    let output = fmt_dialect(shifted, profile);
    assert!(output.starts_with("proc p {a b} "), "{output:?}");

    let malformed = "proc p {a \"b} {return}\n";
    let output = fmt_dialect(malformed, profile);
    assert!(output.starts_with("proc p {a \"b} "), "{output:?}");
}

#[test]
fn original_lambda_spacing_checks_nested_formals_before_emission() {
    // naming.editor.original-native-formal-list-formatting
    super::super::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = profile_of(dialect);
        for source in [
            r"apply {{a\uD800    b} {puts    ok}}",
            r"apply {a\\uD800 {puts    ok}}",
        ] {
            let source = format!("{source}\n");
            assert_eq!(fmt_dialect(&source, profile), source, "{dialect}");
        }
        assert_eq!(
            fmt_dialect("apply {{a    b} {puts    ok} ::N}\n", profile),
            "apply {{a b} { puts ok } ::N}\n",
            "{dialect}"
        );
    }
}

#[test]
fn expression_wrapping_preserves_string_terms_and_declines_comments() {
    // naming.editor.original-source-whitespace-geometry
    super::super::install_surfaces();
    let config = FormatterConfig {
        max_line_length: 16,
        ..FormatterConfig::for_profile(profile_of("tcl9.0"))
    };
    let output = fmt_with(
        "if {\"a  b\" eq \"a  b\" && [string equal {c   d} {c   d}]} {}\n",
        &config,
    );
    assert!(output.contains("\"a  b\" eq \"a  b\""), "{output:?}");
    assert!(
        output.contains("\n    && [string equal {c   d} {c   d}]"),
        "{output:?}"
    );
    for expression in ["1 # && comment\n&& 2", "1 && \"missing quote"] {
        let word = format!("{{{expression}}}");
        let output = fmt_with(&format!("if {word} {{}}\n"), &config);
        assert!(output.contains(&word), "{output:?}");
    }
}

#[test]
fn configured_variable_reconstruction_reborrows_whole_words_and_refuses_changed_tokens() {
    super::super::install_surfaces();
    for dialect in ["tcl8.6", "tcl9.1", "jim"] {
        let config = FormatterConfig {
            enforce_braced_variables: true,
            ..FormatterConfig::for_dialect(dialect)
        };
        let source = "puts \"v:$a($i)\"\n";
        assert_eq!(fmt_with(source, &config), source, "{dialect}");
        assert_eq!(
            fmt_with("puts \"v:$a\"\n", &config),
            "puts \"v:${a}\"\n",
            "{dialect}"
        );

        let grammar = config.lexer_config();
        let bytes = source.as_bytes();
        let at = source.find('$').unwrap();
        let reference = scan_var_ref(bytes, at, grammar).unwrap().unwrap();
        assert_eq!(reference.name, b"a");
        assert_eq!(reference.index, Some(b"$i".as_slice()));
        assert_eq!(reference.next, at + "$a($i)".len());
        let braced = scan_var_ref(b"${a($i)}", 0, grammar).unwrap().unwrap();
        assert_eq!(braced.name, b"a($i)");
        assert!(braced.index.is_none());

        let foreign = bytes.to_vec();
        assert_eq!(reference.name_range_in(bytes), Some(at + 1..at + 2));
        assert!(reference.name_range_in(&foreign).is_none());
        assert!(scan_var_ref(b"${a($i)", 0, grammar).is_err());
    }
}
