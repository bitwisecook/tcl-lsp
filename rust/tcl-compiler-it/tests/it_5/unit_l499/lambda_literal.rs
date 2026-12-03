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

//! Moved from `tcl-compiler/src/lambda_literal.rs` (item 499): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn original_lambda_geometry_uses_its_parent_selected_list_grammar() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    let source = tcl_lexer::SourceImage::document("apply {{} {puts x}tail}");
    for (profile, expected) in [("tcl8.6", None), ("jim0.84", Some("puts x"))] {
        let profile = tcl_registry::model::ingress::resolve_environment(profile).analyser_profile();
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        let plan = tcl_lexer::native_script_words_in(
            source.clone(),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let lambda = &plan.commands[0].words[1];
        let body = tcl_compiler::lambda_literal::split_original_lambda_literal(lambda)
            .and_then(|elements| elements.braced_body())
            .and_then(|span| source.try_text().ok()?.get(span.as_range()));
        assert_eq!(body, expected);
    }
}
#[test]
fn original_lambda_decoding_retains_parent_native_units_without_cooked_geometry() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim0.84"] {
        let profile = tcl_registry::model::ingress::resolve_environment(name).analyser_profile();
        let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        let image = tcl_lexer::SourceImage::document("apply {{} puts\\ hi ::N}");
        let plan = tcl_lexer::native_script_words_in(
            image.clone(),
            tcl_lexer::Span::new(0, u32::try_from(image.len()).unwrap()),
            config,
        )
        .unwrap();
        let word = &plan.commands[0].words[1];
        let recipe = dialect.authored_name_policy().unwrap();
        let key = tcl_names::word::SignatureSourceNameKey::from_original_native_word(
            word,
            tcl_syntax::word_rules::WordValueRules::from_config(&config),
            recipe,
        )
        .unwrap();
        let input =
            tcl_compiler::signature_scan::scope::SignatureSourceNameInput::OriginalWord(key);
        let decoded =
            tcl_compiler::lambda_literal::split_original_lambda_literal_decoded(word, &input)
                .unwrap();
        assert_eq!(decoded.params, "");
        assert_eq!(decoded.body.as_deref(), Some("puts hi"));
        assert_eq!(decoded.namespace.as_deref(), Some("::N"));
        assert!(
            tcl_compiler::lambda_literal::split_original_lambda_literal(word)
                .unwrap()
                .braced_body()
                .is_none()
        );
        let foreign = &plan.commands[0].words[0];
        assert!(
            tcl_compiler::lambda_literal::split_original_lambda_literal_decoded(foreign, &input)
                .is_none()
        );
        let astral = tcl_lexer::SourceImage::document("apply {{} {puts 😀}}");
        let plan = tcl_lexer::native_script_words_in(
            astral.clone(),
            tcl_lexer::Span::new(0, u32::try_from(astral.len()).unwrap()),
            config,
        )
        .unwrap();
        let word = &plan.commands[0].words[1];
        let key = tcl_names::word::SignatureSourceNameKey::from_original_native_word(
            word,
            tcl_syntax::word_rules::WordValueRules::from_config(&config),
            recipe,
        )
        .unwrap();
        let input =
            tcl_compiler::signature_scan::scope::SignatureSourceNameInput::OriginalWord(key);
        let decoded =
            tcl_compiler::lambda_literal::split_original_lambda_literal_decoded(word, &input);
        if dialect
            .tcl_version
            .is_some_and(|version| version < tcl_dialect::TclVersion::V9_0)
        {
            assert!(
                decoded.is_none(),
                "{name}: native surrogate units have no UTF-8 view"
            );
        } else {
            assert_eq!(decoded.unwrap().body.as_deref(), Some("puts 😀"), "{name}");
        }
    }
}
