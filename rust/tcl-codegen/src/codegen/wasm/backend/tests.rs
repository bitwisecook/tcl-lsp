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
use crate::codegen::wasm::backend::function_facts::function_facts;
use crate::codegen::wasm::backend::imports::add_codegen_import;
use crate::codegen::wasm::backend::imports::add_general_imports;
use crate::codegen::wasm::native_emit;
use tcl_compiler::command_binding::analyse_command_binding;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::compilation_unit::FunctionUnit;
use tcl_compiler::registry_invocation::RegistryInvocationResolution;
use tcl_compiler::registry_invocation::resolve_command_tokens_with_metadata_context;
use tcl_lexer::Span;
use tcl_registry::facts::FactView;
#[test]
fn condition_argv_and_native_emitters_share_actual_abi_import_indices() {
    let mut module = WasmModule::new();
    let general = add_general_imports(&mut module, true);
    let argv = general.aot.unwrap().argv;
    assert_eq!(general.condition.frame_alloc, argv.frame_alloc);
    assert_eq!(general.condition.frame_free, argv.frame_free);
    assert_eq!(general.condition.string_owned, argv.string_owned);
    assert_eq!(general.condition.object_release, argv.object_release);
    let _ = native_emit::add_native_imports(&mut module, &mut add_codegen_import);
    let identities = module
        .imports
        .iter()
        .map(|import| (&import.module, &import.name, import.type_idx))
        .collect::<HashSet<_>>();
    assert_eq!(identities.len(), module.imports.len());
    assert_eq!(
        add_codegen_import(&mut module, CodegenAbiImportId::CallFrameAlloc),
        general.condition.frame_alloc
    );
    assert_eq!(
        add_codegen_import(&mut module, CodegenAbiImportId::CallFrameFree),
        argv.frame_free
    );
    let alloc = usize::try_from(argv.frame_alloc).unwrap();
    assert_eq!(
        module.imports[alloc].name,
        CodegenAbiImportId::CallFrameAlloc.descriptor().name
    );
}

fn top_level_facts(source: &str) -> FunctionFacts {
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let unit = retained_source_unit(
        std::sync::Arc::clone(&context),
        source,
        tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
    );
    function_facts(
        &unit.top_level,
        &unit.ir_module,
        context.commands().facts(),
        &unit.command_mutations,
        true,
    )
}

fn retained_source_unit(
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
    source: &str,
    config: tcl_lexer::LexerConfig,
) -> crate::test_support::RetainedNativeUnit {
    native_source_unit(
        context,
        source,
        config,
        tcl_dialect::DialectProfile::find("tcl8.6").unwrap(),
    )
}

fn native_source_unit(
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
    source: &str,
    config: tcl_lexer::LexerConfig,
    profile: &'static tcl_dialect::DialectProfile,
) -> crate::test_support::RetainedNativeUnit {
    let result = native_source_unit_borrowed(&context, source, config, profile);
    drop(context);
    result
}

fn native_source_unit_borrowed(
    context: &std::sync::Arc<tcl_registry::model::ContextRegistry>,
    source: &str,
    config: tcl_lexer::LexerConfig,
    profile: &'static tcl_dialect::DialectProfile,
) -> crate::test_support::RetainedNativeUnit {
    let (owner, captured) = crate::test_support::captured_native_entry_with_owner(profile);
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        native_entry: Some(std::sync::Arc::new(captured)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let unit = CompilationUnit::build_with_context_registry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(context),
    );
    crate::test_support::RetainedNativeUnit::new(unit, owner)
}

fn assignment_facts(
    function: &FunctionUnit,
    unit: &CompilationUnit,
    registry: FactView<'_>,
) -> FunctionFacts {
    function_facts(
        function,
        &unit.ir_module,
        registry,
        &unit.command_mutations,
        true,
    )
}

fn original_assignment_diagnostics(
    function: &FunctionUnit,
    unit: &CompilationUnit,
    registry: FactView<'_>,
) -> String {
    let metadata = function.invocation_metadata_context_for_module(registry, &unit.ir_module);
    let initial = procedure_shadow_obligations(&unit.ir_module, registry, true)
        .expect("top level has no prior procedure shadow obligations");
    let bindings = analyse_command_binding(&function.cfg, registry, &initial);
    let mut rows = vec![format!("metadata available: {}", metadata.is_some())];
    for (&block, body) in &function.cfg.blocks {
        for (index, statement) in body.statements.iter().enumerate() {
            if !matches!(
                statement,
                Statement::AssignConst { .. } | Statement::AssignValue { .. }
            ) {
                continue;
            }
            let tokens = tcl_compiler::command_binding::ir::CommandBindingSites::unanimous_statement_source_tokens(
                &function.cfg.command_binding_sites,
                statement,
            );
            rows.push(format!(
                "{block:?}/{index} {statement:?} original carrier: {}",
                tokens.is_some()
            ));
            if let Some(tokens) = tokens {
                let target = tokens.source_binding().and_then(|binding| {
                    binding
                        .proved_execution_target()
                        .map(|target| (&target.command, target.kind, target.registry_backed))
                });
                let handler = tokens.source_binding().and_then(|binding| {
                    binding
                        .proved_handler_target()
                        .map(|target| (&target.command, target.kind, target.registry_backed))
                });
                let literal =
                    original_assignment_literal(function, &unit.ir_module, registry, statement);
                let resolution = resolve_command_tokens_with_metadata_context(
                    registry, metadata, tokens,
                )
                .map(|resolved| match resolved {
                    RegistryInvocationResolution::Resolved(facts) => {
                        format!("{:?}: {}", facts.operation, facts.canonical_command)
                    }
                    other @ RegistryInvocationResolution::Unresolved(_) => {
                        format!("{other:?}")
                    }
                });
                rows.push(format!(
                        "words={:?}, aligned={}, target={target:?}, handler={handler:?}, literal={literal:?}, resolution={resolution:?}, flow={:?}, effective={:?}",
                        tokens.argv_texts,
                        tokens.words_align_with_argv_text(),
                        bindings.binding_at(block, index, tokens.argv_texts.first().map_or("", String::as_str)),
                        tcl_compiler::registry_invocation::effective_command_words(tokens),
                    ));
            }
        }
    }
    rows.join("\n")
}

fn only_decline(facts: &FunctionFacts) -> WasmLeafInvokeDecline {
    let mut declines = facts.leaf_declines.values().copied().collect::<Vec<_>>();
    assert_eq!(declines.len(), 1, "expected exactly one declined statement");
    declines.pop().expect("one decline")
}

/// The `proc` statement inside `unit`, with the tokens the front end kept.
fn proc_statement_tokens(
    unit: &FunctionUnit,
) -> Vec<(Span, &tcl_compiler::command_binding::ir::CommandTokens)> {
    let mut found = Vec::new();
    for block in unit.cfg.reverse_postorder() {
        let Some(cfg_block) = unit.cfg.blocks.get(&block) else {
            continue;
        };
        for statement in &cfg_block.statements {
            if let Statement::Call {
                span,
                command,
                tokens: Some(tokens),
                ..
            } = statement
                && command == "proc"
            {
                found.push((*span, tokens));
            }
        }
    }
    found
}

#[test]
fn host_script_admission_boxes_the_complete_original_byte_image() {
    use std::sync::Arc;
    use tcl_names::origin::{ExecutedScriptSource, SourceOriginId};
    let original = tcl_lexer::SourceImage::native(b"set raw \xff\0tail".as_slice());
    let origin = Arc::new(SourceOriginId::authored_image(original.clone()));
    let chunk = ExecutedScriptSource::contiguous_image(origin, original.clone(), 0).unwrap();
    let (module, _) = codegen_runtime_chunk(Some(&chunk), 64, false, false);
    assert_eq!(module.data_segments.len(), 1);
    assert_eq!(module.data_segments[0].offset, 64);
    assert_eq!(module.data_segments[0].data, original.bytes());
}
