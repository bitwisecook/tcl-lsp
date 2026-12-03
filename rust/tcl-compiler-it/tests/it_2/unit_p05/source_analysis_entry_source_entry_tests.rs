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

use std::sync::Arc;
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

#[test]
fn owned_source_entry_retains_metadata_without_naming_or_native_entry_donation() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = context.commands().profile().unwrap();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::clone(&context),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let entry = SourceAnalysisEntry::for_supplied_source(
        context.commands().facts(),
        &input,
        input.lexer_config(),
        Some(profile),
    );
    assert_eq!(entry.metadata_context.source_analysis_input(), Some(&input));
    assert!(entry.native_entry.is_none());
    assert!(entry.execution_name_policy.is_none());
    assert!(entry.logical_source_input.is_none());
    // No supplied entry: the document runs in a fresh tclsh, not after
    // unknown history (user decision 2026-10-19T14:20Z).
    assert!(!entry.unknown_entry);
    assert_eq!(
        entry.options().execution_name_policy(),
        Some(tcl_syntax::naming::ExecutionNamePolicy::NativeRecipe(
            tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6)
        ))
    );
}

#[test]
fn owned_hosted_entry_keeps_source_policy_and_unknown_runtime_history() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    for environment in ["f5-irules", "f5-iapps"] {
        let environment = tcl_registry::model::ingress::resolve_environment(environment);
        let profile = environment.unit_profile();
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            environment.default_context_registry(),
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        );
        let entry = SourceAnalysisEntry::for_hosted_source(&input).unwrap();
        assert_eq!(entry.vendor_source_input.as_ref(), Some(&input));
        assert!(entry.unknown_entry);
        assert!(entry.logical_source_input.is_none());
        assert!(entry.native_entry.is_none());
        assert!(entry.hosted_execution_context.is_none());
        assert!(entry.options().execution_name_policy().is_none());
        assert_eq!(
            entry.native_compilation,
            tcl_registry::native_compilation::NativeCompilationContext::default()
        );
    }
    let environment = tcl_registry::model::ingress::resolve_environment("tcl8.6");
    let profile = environment.unit_profile();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        environment.default_context_registry(),
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    );
    assert!(SourceAnalysisEntry::for_hosted_source(&input).is_none());
    assert!(SourceAnalysisOptions::for_hosted_source(&input).is_none());
}
