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

//! Original substitution purity, separate from evaluation and edit permission.

use super::{EffectCtx, PurityCtx};
use crate::ir::CommandTokens;

pub(super) fn substitutions_are_pure(effect: EffectCtx<'_>) -> bool {
    let purity = effect.purity;
    let (Some(registry), Some(metadata), Some(tokens)) =
        (purity.registry, purity.metadata, effect.source_tokens)
    else {
        return false;
    };
    if !metadata.matches_registry(registry) {
        return false;
    }
    let Some(binding) = tokens.source_binding.as_ref() else {
        return false;
    };
    let Some(config) = binding.original_lexer_config_for_tokens(tokens) else {
        return false;
    };
    if config.normalized() != purity.config.normalized() {
        return false;
    }
    // Expression operands can contain protected substitutions beyond the
    // lexical word walk. Purity needs the complete selected source inventory.
    let Some(calls) = crate::word_subst::checked_original_lifted_calls_with_metadata_context(
        tokens, config, registry, metadata,
    ) else {
        return false;
    };
    !calls.is_empty()
        && calls.iter().all(|call| {
            let Some(nested) = call.tokens.as_ref() else {
                return false;
            };
            match crate::registry_invocation::original_substitution_purity_with_metadata_context(
                registry, metadata, nested,
            ) {
                Some(pure) => pure,
                None => logical_procedure_is_pure(nested, purity),
            }
        })
}

fn logical_procedure_is_pure(tokens: &CommandTokens, purity: PurityCtx<'_>) -> bool {
    let (Some(metadata), Some(module), Some(registry)) =
        (purity.metadata, purity.module, purity.registry)
    else {
        return false;
    };
    if tokens
        .source_binding
        .as_ref()
        .and_then(|binding| binding.original_invocation_source_purpose(tokens, metadata, registry))
        != Some(crate::command_binding::OriginalInvocationSourcePurpose::Logical)
    {
        return false;
    }
    let Some(calls) = crate::registry_invocation::original_logical_procedure_calls_for_module(
        tokens, module, registry,
    ) else {
        return false;
    };
    !calls.is_empty()
        && calls.iter().all(|call| {
            let name = &call.procedure().qualified_name;
            // The source module keeps the first declaration when a later
            // declaration replaces it. A name-keyed summary cannot select
            // which declaration it describes across that lifecycle barrier.
            !module.redefined_procedures.contains(name)
                && purity.interproc_pure.contains(&call.id())
        })
}

#[cfg(test)]
mod tests {
    use crate::interprocedural::test_body_identity::fixture_id;

    use super::*;

    use std::collections::HashSet;

    #[test]
    fn actual_jim_procedure_purity_does_not_borrow_logical_summary() {
        // naming.optimisation.original-source-purpose
        // docs/design/analysis/name-resolution-proofs/optimisation-original-source-purpose.md
        let source = "proc pure {x} {return $x}; pure VALUE";
        // Actual software Vm entry; no external Jim/provider execution.
        let profile = tcl_dialect::DialectProfile::find("jimtcl").unwrap();
        let context =
            tcl_registry::model::ingress::resolve_environment("jimtcl").default_context_registry();
        let registry = context.commands();
        let (_owner, captured) =
            crate::environment_ingress::captured_native_entry_with_owner(profile);
        assert!(captured.command_name_policy().is_none());
        let entry = crate::command_binding::SourceAnalysisEntry {
            native_entry: Some(std::sync::Arc::new(captured)),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: crate::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        };
        let native = crate::compilation_unit::CompilationUnit::build_with_context_registry(
            source,
            crate::compilation_unit::UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config: tcl_lexer::LexerConfig::for_dialect(profile.name),
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            Some(&entry),
            std::sync::Arc::clone(&context),
        );
        let metadata = crate::registry_invocation::InvocationMetadataContext::for_module(
            registry.facts(),
            &native.ir_module,
        )
        .unwrap();
        assert!(metadata.permits_logical_source_names());
        assert_eq!(
            native
                .ir_module
                .original_invocation_source_purpose(registry.facts(), metadata),
            Some(crate::command_binding::OriginalInvocationSourcePurpose::Execution)
        );
        let pure = HashSet::from([fixture_id(&native.ir_module.procedures, "::pure")]);
        let statement = native.ir_module.top_level.statements.last().unwrap();
        let tokens = native
            .ir_module
            .top_level
            .retained_source_tokens_for_statement(statement)
            .unwrap();
        let purity = PurityCtx {
            registry: Some(registry.facts()),
            metadata: Some(metadata),
            module: Some(&native.ir_module),
            interproc_pure: &pure,
            config: native.top_level.source_lexer_config(),
        };
        assert!(!logical_procedure_is_pure(tokens, purity));
        // Same assistance input, independently retained Logical source driver.
        let input = metadata.source_analysis_input().unwrap();
        let logical_entry =
            crate::command_binding::SourceAnalysisEntry::for_logical_source(input).unwrap();
        let logical = crate::compilation_unit::CompilationUnit::build_with_context_registry(
            source,
            crate::compilation_unit::UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: None,
            },
            Some(&logical_entry),
            std::sync::Arc::clone(&context),
        );
        let metadata = crate::registry_invocation::InvocationMetadataContext::for_module(
            registry.facts(),
            &logical.ir_module,
        )
        .unwrap();
        let pure = HashSet::from([fixture_id(&logical.ir_module.procedures, "::pure")]);
        let statement = logical.ir_module.top_level.statements.last().unwrap();
        let tokens = logical
            .ir_module
            .top_level
            .retained_source_tokens_for_statement(statement)
            .unwrap();
        let purity = PurityCtx {
            registry: Some(registry.facts()),
            metadata: Some(metadata),
            module: Some(&logical.ir_module),
            interproc_pure: &pure,
            config: logical.top_level.source_lexer_config(),
        };
        assert!(logical_procedure_is_pure(tokens, purity));
    }
}
