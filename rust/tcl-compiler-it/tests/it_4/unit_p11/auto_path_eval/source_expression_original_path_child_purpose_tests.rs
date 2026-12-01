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

//! Moved from `tcl-compiler/src/auto_path_eval/source_expression.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::auto_path_eval::*;
use tcl_lexer::SourceImage;

#[test]
fn original_path_bracket_keeps_body_bom_and_complete_parent_input() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    // Conditional authored path expression only; no source worker or filesystem grant.
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    for bom in [tcl_lexer::LeadingBom::Skip, tcl_lexer::LeadingBom::Content] {
        let config = tcl_lexer::LexerConfig {
            leading_bom: bom,
            strict_quoting: true,
            braced_var: tcl_lexer::BracedVarStyle::FirstClose,
            ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
        };
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::context_for_profile(profile),
            config,
        );
        for (source, expected) in [
            ("set p [file join ROOT child]", Some("ROOT/child")),
            ("set p [\u{feff}file join ROOT child]", None),
        ] {
            let analysis = tcl_compiler::analyser::Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(source, "presentation-only");
            let plan = tcl_lexer::native_script_words_in(
                SourceImage::document(source),
                tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
                config,
            )
            .unwrap();
            let word = &plan.commands[0].words[2];
            let expression = capture_source_path_expression(source, &analysis, word);
            assert_eq!(
                expression
                    .as_ref()
                    .and_then(|expression| expression.evaluate(None, &|_| None))
                    .as_deref(),
                expected,
                "{bom:?}: {source:?}"
            );
            assert_eq!(word.image().bytes(), source.as_bytes());
            assert_eq!(word.config(), config.normalized());
            assert_eq!(analysis.resolved_input.as_ref(), Some(&input));
            if let Some(expression) = expression {
                assert!(expression.matches_analysis(&analysis));
                let mut changed = analysis.clone();
                changed.body_lexer_config = Some(config.nested());
                if config != config.nested() {
                    assert!(!expression.matches_analysis(&changed));
                }
                changed.resolved_input = None;
                assert!(!expression.matches_analysis(&changed));
                assert!(
                    capture_source_path_expression(&format!("{source} "), &analysis, word)
                        .is_none()
                );
            }
        }
    }
}
