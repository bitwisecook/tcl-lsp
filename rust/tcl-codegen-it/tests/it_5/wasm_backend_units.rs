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

#[allow(unused_imports)]
use std::collections::{HashMap, HashSet};
#[allow(unused_imports)]
use tcl_compiler::compilation_unit::CompilationUnit;
#[allow(unused_imports)]
use tcl_compiler::ir::Procedure;
#[allow(unused_imports)]
use tcl_compiler::mixed_region_plan::GuardedSelectionEvidence;
#[allow(unused_imports)]
use tcl_compiler::native_lowering::NativeTierReport;
#[allow(unused_imports)]
use tcl_registry::CommandRegistry;
#[allow(unused_imports)]
use tcl_runtime_api::codegen_abi::{
    CodegenAbiImportId, WASM32_CODEGEN_DATA_START, WASM32_COMPLETION_SIZE, WASM32_POINTER_BYTES,
};
#[allow(unused_imports)]
use tcl_syntax::expr::{BinOp, ExprNode};

use tcl_codegen::codegen::wasm::*;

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
            registry: context.commands(),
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

/// Plan the top-level statements of `source` under the full analysed tier.

/// The hosted module `source` compiles to for `release`, as WAT.
fn wat_of(release: &str, source: &str) -> String {
    let registry = CommandRegistry::build_default().project_for_profile(
        tcl_registry::model::ingress::resolve_environment(release).analyser_profile(),
    );
    let unit = CompilationUnit::build_for(source, &registry, false);
    tcl_codegen::codegen::wasm::compile_wasm(&unit, &registry, WasmCompileOptions::hosted())
        .into_module()
        .to_wat()
}

/// How many `call`s reach the source-evaluation import `tcl_eval_code`.
fn eval_fallbacks(wat: &str) -> usize {
    let imports = wat
        .lines()
        .filter(|line| line.contains("(func $imp_"))
        .collect::<Vec<_>>();
    let Some(index) = imports
        .iter()
        .position(|line| line.contains("\"tcl_eval_code\""))
    else {
        return 0;
    };
    let target = format!("call {index}");
    wat.lines().filter(|line| line.trim() == target).count()
}

#[test]
fn redefined_original_procedure_versions_have_distinct_physical_exports() {
    crate::install_surfaces();
    for source in [
        include_str!("../../../../samples/wasm/t3-procs/35_native_dispatch_matrix.tcl"),
        include_str!("../../../../samples/wasm/t7-dynamic/71_exec_traces_rename.tcl"),
    ] {
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
        let unit = native_source_unit(
            std::sync::Arc::clone(&context),
            source,
            tcl_lexer::LexerConfig::for_dialect("tcl9.0"),
            tcl_dialect::DialectProfile::find("tcl9.0").unwrap(),
        );
        for options in [
                WasmCompileOptions::standalone(true),
                WasmCompileOptions::standalone(true).with_semantic_optimisation(
                    tcl_compiler::semantic_optimisation::SemanticOptimisationPassId::LegacyAnalysisSpecialisation),
                WasmCompileOptions::standalone(true).native_tier(),
            ] {
                let mut module = tcl_codegen::codegen::wasm::compile_wasm(
                    &unit, context.commands(), options,
                ).module;
                let exports = module.functions.iter().filter(|function| function.exported)
                    .map(|function| function.name.as_str()).collect::<Vec<_>>();
                assert_eq!(exports.len(), exports.iter().copied().collect::<HashSet<_>>().len());
                let versions = module.source_function_ids.values().filter(|owner|
                    matches!(owner, tcl_compiler::native_lowering::NativeFunctionId::Procedure(_))).count();
                assert!(versions >= 2, "actual retained original procedure versions");
                assert!(exports.contains(&"::top"));
                assert!(exports.iter().any(|name| name.starts_with("__tcl_wasm_body_")),
                    "actual redefinition requires physical body hygiene");
                assert_ne!(module.to_bytes(), [] as [u8; 0]);
                assert_ne!(module.to_wat(), "");
            }
    }
}

#[test]
fn a_substituted_definition_body_is_left_to_the_runtimes_own_proc() {
    crate::install_surfaces();
    // Observed in the emitted module: the inner `proc` with a substituted body word is dispatched through its compiled argv, not re-evaluated as source.
    let wat = wat_of(
        "tcl8.6",
        "proc make {} { set body {return hello} ; proc p {x} $body }\n",
    );
    assert_eq!(eval_fallbacks(&wat), 0, "{wat}");
}

#[test]
fn a_written_out_definition_body_keeps_original_generic_argv() {
    crate::install_surfaces();
    // Observed in the emitted module: the written-out inner definition is dispatched through its compiled argv.
    let wat = wat_of("tcl8.6", "proc make {} { proc p {x} {return $x} }\n");
    assert_eq!(eval_fallbacks(&wat), 0, "{wat}");
}

#[test]
fn a_top_level_written_out_definition_retains_original_name_operand() {
    crate::install_surfaces();
    // Observed in the emitted module: the top-level definition, odd name and all, is dispatched through its compiled argv.
    let wat = wat_of("tcl8.6", "proc :audit {x} {return $x}\n");
    assert_eq!(eval_fallbacks(&wat), 0, "{wat}");
}

#[test]
fn unprovable_words_record_their_typed_decline() {
    crate::install_surfaces();
    // A word the emitter cannot prove (expansion, a backslash escape, a
    // dynamic array index) leaves its command to source evaluation.
    for source in [
        "string length {*}$args\n",
        "string length a\\tb\n",
        "string length $a($i)\n",
    ] {
        let wat = wat_of("tcl8.6", source);
        assert!(eval_fallbacks(&wat) >= 1, "{source}: {wat}");
    }
}
