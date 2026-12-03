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

//! Moved from `tcl-compiler/src/signature_scan/formal_parameters.rs` (item 499): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::signature_scan::formal_parameters::*;
use tcl_names::word::SignatureSourceNameKey;

#[test]
// Implementation contract: naming.variable.original-readonly-formal-topology
// docs/design/analysis/name-resolution-proofs/original-readonly-formal-topology.md
fn original_readonly_worker_formal_fields_keep_exact_child_inputs_and_extents() {
    crate::install_surfaces();
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let point = tcl_dialect::model::DialectPoint::of_dialect_name(Some(name)).unwrap();
        let dialect = tcl_native_model::InvocationDialect::of_point(point);
        let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
        for source in [
            r"method pick {n\uD800 {optional DEFAULT}} {}",
            r#"method pick "n\uD800 {optional DEFAULT}" {}"#,
        ] {
            let image = tcl_lexer::SourceImage::document(source);
            let words = tcl_lexer::native_script_words_in(
                image.clone(),
                tcl_lexer::Span::new(0, u32::try_from(image.len()).unwrap()),
                config,
            )
            .unwrap();
            let input = SignatureSourceNameKey::from_original_native_word(
                &words.commands[0].words[2],
                tcl_syntax::word_rules::WordValueRules::from_config(&config),
                dialect.authored_name_policy().unwrap(),
            )
            .unwrap();
            let formals =
                SignatureSourceFormalParameters::from_original_input(&input, dialect).unwrap();
            let first = formals.name_field(0).unwrap();
            let second = formals.name_field(1).unwrap();
            let default = formals.default_field(1).unwrap();
            assert_eq!(first.original_input().bytes(), b"n\xed\xa0\x80");
            assert_eq!(second.original_input().bytes(), b"optional");
            assert_eq!(default.original_input().bytes(), b"DEFAULT");
            assert!(first.original_input().original_word_key().is_none());
            assert!(formals.default_field(0).is_none());
            if source.as_bytes()[12] == b'{' {
                assert_eq!(&source[first.source_span().unwrap().as_range()], r"n\uD800");
                assert_eq!(
                    &source[second.source_span().unwrap().as_range()],
                    "optional"
                );
                assert_eq!(
                    &source[default.source_span().unwrap().as_range()],
                    "DEFAULT"
                );
            } else {
                assert!(first.source_span().is_none());
                assert!(second.source_span().is_none());
                assert!(default.source_span().is_none());
            }
            let counterfactual =
                tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_1);
            if dialect != counterfactual {
                assert!(
                    SignatureSourceFormalParameters::from_original_input(&input, counterfactual)
                        .is_none(),
                    "{name}: {source}"
                );
            }
        }
    }
}
