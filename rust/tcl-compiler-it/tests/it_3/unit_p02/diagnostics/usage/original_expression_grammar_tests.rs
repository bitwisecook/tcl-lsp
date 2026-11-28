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

//! Moved from `tcl-compiler/src/analyser/diagnostics/usage/original_expression_grammar_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;
use tcl_core_types::DiagCode;
#[test]
fn original_expression_advice_keeps_whole_input_and_body_comment_bom() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Actual parser input and lexical comment geometry; no expression execution grant.
    let mut prepared = Analyser::new();
    let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
    for supplied in [None, Some(input.clone())] {
        let mut analyser = supplied.map_or_else(Analyser::new, |input| {
            Analyser::new().with_resolved_input(input)
        });
        let source = "\u{feff}expr {$name == \"literal\"}";
        analyser.result = analyser.analyse(source, "tcl9.1");
        assert_eq!(analyser.result.resolved_input.as_ref(), Some(&input));
        let hints = analyser
            .result
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == DiagCode::W110)
            .collect::<Vec<_>>();
        assert_eq!(hints.len(), 1);
        assert_eq!(source.get(hints[0].span.as_range()), Some("=="));
    }
}

#[test]
fn original_string_comparison_advice_uses_retained_variable_grammar() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Source parser and warning/edit geometry only; no runtime equivalence.
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    let source = r#"expr {${a{b}c} == "needle"}"#;
    for (braced_var, expected) in [
        (tcl_dialect::BracedVarStyle::FirstClose, 0),
        (tcl_dialect::BracedVarStyle::Tcl9Nesting, 1),
    ] {
        let config = tcl_lexer::LexerConfig {
            braced_var,
            ..tcl_lexer::LexerConfig::from_grammar(profile.grammar)
        };
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::clone(&context),
            config,
        );
        let result = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, "presentation-only");
        let hints: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == DiagCode::W110)
            .collect();
        assert_eq!(
            hints.len(),
            expected,
            "{braced_var:?}: {:?}",
            result.diagnostics
        );
        if let Some(hint) = hints.first() {
            assert_eq!(source.get(hint.span.as_range()), Some("=="));
            assert_eq!(hint.fixes.len(), 1);
            assert_eq!(hint.fixes[0].new_text, "eq");
        }
    }
}
