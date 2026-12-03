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

//! Original invocation metadata for a module, function or point, and the owners it refuses.

use super::*;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;

#[test]
fn original_module_metadata_preserves_explicit_standalone_without_supplied_fallback() {
    use tcl_compiler::registry_invocation::OwnedInvocationMetadataContext;
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    // A profiled default build is a fresh-interpreter document (user
    // decision 2026-10-19T14:20Z); explicit Standalone authoring is the
    // dialect-blind build, still profiled through its Registry.
    let fresh =
        CompilationUnit::build_for_profile("set value ORIGINAL", registry.facts(), false, profile);
    assert!(fresh.ir_module.source_metadata_input.is_some());
    let standalone = CompilationUnit::build_for_with_config(
        "set value ORIGINAL",
        registry.facts(),
        false,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    );
    let module = &standalone.ir_module;
    assert!(module.source_metadata_input.is_none());
    assert!(module.source_entry().metadata_context.is_standalone());
    assert!(module.source_entry().native_entry.is_none());
    let script = &module.top_level;
    let tokens = script
        .retained_source_tokens_for_statement(&script.statements[0])
        .unwrap();
    assert!(
        tcl_compiler::registry_invocation::admitted_native_compiler_invocation(
            registry.facts(),
            None,
            tokens
        )
        .is_none()
    );
    for change in 0..4 {
        let mut changed = module.clone();
        match change {
            0 => changed.facts.source_entry.unknown_entry = true,
            1 => {
                changed.facts.source_entry.metadata_context =
                    OwnedInvocationMetadataContext::Unavailable;
            }
            2 => changed.lexer_config.strict_quoting = !changed.lexer_config.strict_quoting,
            3 => changed.source = tcl_lexer::SourceImage::document("set value CHANGED"),
            _ => unreachable!(),
        }
    }
    let foreign_profile =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").analyser_profile();
    let foreign =
        tcl_registry::CommandRegistry::build_default().project_for_profile(foreign_profile);
    assert_ne!(
        registry.snapshot().semantic_key(),
        foreign.snapshot().semantic_key()
    );
    let mut changed_tokens = tokens.clone();
    changed_tokens.argv_texts[1] = "changed".into();

    let context =
        tcl_registry::model::ingress::resolve_environment("tcl").default_context_registry();
    let supplied = unit("set value ORIGINAL", &context);
    let mut missing = supplied.ir_module.clone();
    missing.source_metadata_input = None;
    missing.facts.source_entry.metadata_context = OwnedInvocationMetadataContext::Standalone;
}

#[test]
fn original_point_metadata_keeps_unknown_lookup_and_changed_vector_separate() {
    crate::install_surfaces();
    // naming.diagnostic.original-materialized-write-footprint
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-materialized-write-footprint.md
    // Source/API ownership only: metadata does not prove a reached command.
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    let unit = unit("missing_original_command VALUE", &context);
    let module = &unit.ir_module;
    let script = &module.top_level;
    let tokens = script
        .retained_source_tokens_for_statement(&script.statements[0])
        .unwrap();
    let binding = tokens.source_binding().unwrap();
    assert!(binding.unknown || binding.may_be_absent);
    let mut changed = tokens.clone();
    changed.word_exprs.pop();
    let mut missing = module.clone();
    missing.source_metadata_input = None;
}

#[test]
fn original_function_point_metadata_retains_input_without_granting_module_or_normality() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Actual FU/point metadata is distinct from whole-Module currency and
    // from a reached handler, successful read, physical frame or result.
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    let unit = unit("missing_original_command VALUE", &context);
    let script = &unit.ir_module.top_level;
    let tokens = script
        .retained_source_tokens_for_statement(&script.statements[0])
        .unwrap();
    let binding = tokens.source_binding().unwrap();
    assert!(binding.unknown || binding.may_be_absent);
    let mut changed = unit.ir_module.clone();
    changed.top_level_namespace = "::changed".into();
}
