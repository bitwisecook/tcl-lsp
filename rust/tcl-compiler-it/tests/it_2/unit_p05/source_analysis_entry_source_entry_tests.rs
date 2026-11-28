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

//! Moved from `tcl-compiler/src/command_binding/source_analysis_entry.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::*;

#[test]
fn owned_logical_entry_preserves_actual_input_and_refuses_native_axes() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry();
    let config = tcl_lexer::LexerConfig {
        escapes: tcl_dialect::EscapeSyntax::Tcl84,
        ..tcl_lexer::LexerConfig::from_grammar(profile.grammar)
    };
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let entry = SourceAnalysisEntry::for_logical_source(&input).unwrap();
    assert_eq!(entry.logical_source_input.as_ref(), Some(&input));
    assert!(entry.native_entry.is_none());
    assert!(entry.hosted_execution_context.is_none());
    assert!(entry.execution_name_policy.is_none());
    assert_eq!(
        entry.invocation_dialect,
        SourceAnalysisOptions::for_logical_source(&input)
            .unwrap()
            .invocation_dialect
    );
    for native in ["tcl8.4", "tcl8.6", "tcl9.1", "jim", "f5-irules", "f5-iapps"] {
        let environment = tcl_registry::model::ingress::resolve_environment(native);
        let native_profile = environment.unit_profile();
        let native_input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            native_profile,
            native_profile,
            environment.default_context_registry(),
            tcl_lexer::LexerConfig::from_grammar(native_profile.grammar),
        );
        assert!(
            SourceAnalysisEntry::for_logical_source(&native_input).is_none(),
            "{native}"
        );
        let mixed = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            native_profile,
            std::sync::Arc::clone(&context),
            config,
        );
        assert!(
            SourceAnalysisEntry::for_logical_source(&mixed).is_none(),
            "{native}"
        );
    }
}
