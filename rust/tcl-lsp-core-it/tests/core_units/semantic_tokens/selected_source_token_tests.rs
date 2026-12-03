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
use tcl_compiler::analyser::AnalysisResult;
use tcl_lsp_core::semantic_tokens::full_with_cu_and_analysis;

#[test]
fn original_semantic_tokens_withdraw_stale_grammar_foreign_and_missing_source_owner() {
    super::super::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let source = "set x 1
puts $x";
    let mut analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl");
    let registry = CommandRegistry::build_default();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let tokens = |source: &str, analysis: &AnalysisResult| {
        full_with_cu_and_analysis(source, profile, registry.facts(), None, Some(analysis))
    };
    assert_ne!(tokens(source, &analysis).data, [] as [u32; 0]);
    assert_eq!(
        tokens(
            "set y 1
puts $y",
            &analysis
        )
        .data,
        [] as [u32; 0]
    );
    let config = analysis.body_lexer_config.unwrap();
    analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
    assert_eq!(tokens(source, &analysis).data, [] as [u32; 0]);
    analysis.body_lexer_config = Some(config);
    analysis.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::resolve_environment("tcl8.4").default_context_registry(),
        config,
    ));
    assert_eq!(tokens(source, &analysis).data, [] as [u32; 0]);
    analysis.resolved_input = None;
    assert_eq!(tokens(source, &analysis).data, [] as [u32; 0]);
}
