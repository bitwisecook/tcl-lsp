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

use tcl_dialect::BracedVarStyle;
use tcl_lexer::{LexerConfig, SourceImage, Span, native_script_words_in, scan_var_ref};

#[test]
fn braced_var_stripping_follows_the_documents_release() {
    // tclsh 9.0.4 consumes the whole reference; 8.6.16 leaves literal `c}`.
    let source = r#""${a{b}c}""#;
    let unquoted = source.trim_matches('"');
    for (style, may_drop_quotes) in [
        (BracedVarStyle::Tcl9Nesting, true),
        (BracedVarStyle::FirstClose, false),
    ] {
        let config = LexerConfig {
            braced_var: style,
            ..LexerConfig::default()
        };
        let plan = native_script_words_in(
            SourceImage::document(source),
            Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        assert_eq!(
            tcl_syntax::word_rules::lexical_source_word_preserves_components(
                &plan.commands[0].words[0],
                unquoted,
            ),
            may_drop_quotes,
        );
    }
}

#[test]
fn parse_var_ref_reads_braced_names_by_the_documents_release() {
    for (style, next, name) in [
        (BracedVarStyle::Tcl9Nesting, 8, b"a{b}c".as_slice()),
        (BracedVarStyle::FirstClose, 6, b"a{b".as_slice()),
    ] {
        let config = LexerConfig {
            braced_var: style,
            ..LexerConfig::default()
        };
        let reference = scan_var_ref(b"${a{b}c}", 0, config).unwrap().unwrap();
        assert_eq!((reference.next, reference.name), (next, name));
        assert!(reference.index.is_none());
        assert!(scan_var_ref(b"${abc", 0, config).is_err());
    }
}

#[test]
fn string_alias_reference_preserves_original_six_provider_suffix_values() {
    // Controlled original providers:
    // experiments/name-handling/results/minifier-alias-reference/oracles/controlled
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).unit_profile();
        let config = LexerConfig::for_profile(Some(profile));
        for (suffix, needs_braces) in [
            ("::tail", true),
            (":tail", false),
            ("x", true),
            ("(k)", true),
            ("é", dialect == "jim"),
        ] {
            let bare = format!("$a{suffix}");
            let reference = scan_var_ref(bare.as_bytes(), 0, config).unwrap().unwrap();
            let is_scalar_a =
                reference.next == 2 && reference.name == b"a" && reference.index.is_none();
            assert_eq!(is_scalar_a, !needs_braces, "{dialect}: {suffix}");

            let authored =
                tcl_syntax::naming::scalar_source_reference("a", config, needs_braces).unwrap();
            let word = format!("\"{authored}{suffix}\"");
            let plan = native_script_words_in(
                SourceImage::document(&word),
                Span::new(0, u32::try_from(word.len()).unwrap()),
                config,
            )
            .unwrap();
            let value = tcl_syntax::word_rules::original_word_unicode_value_with_variables(
                &plan.commands[0].words[0],
                |arena, part| match part.part {
                    tcl_lexer::ExecutablePart::Variable { name, index: None }
                        if arena.bytes(name)? == b"a" =>
                    {
                        Some(b"ALIAS".to_vec())
                    }
                    _ => None,
                },
            );
            assert_eq!(
                value.as_deref(),
                Some(format!("ALIAS{suffix}").as_bytes()),
                "{dialect}: {suffix}"
            );
        }
    }
}
