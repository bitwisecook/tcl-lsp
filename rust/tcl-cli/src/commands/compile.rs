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

//! Low-level compilation verbs: `dis` (bytecode disassembly) and `compwasm`
//! (WebAssembly emit).
//!
//! Both verbs resolve their inputs the same way the rest of the CLI does, then drive the
//! compiler pipeline directly:
//!
//! - `dis` lowers to the bytecode IR, builds the codegen CFG (the
//!   `faithful_exceptions`-off shape — see `tcl-explorer`'s `asm` view for why),
//!   emits the `ModuleAsm`, and renders it with `format_module_asm`.
//! - `compwasm` drives the canonical analysis-aware WASM pipeline and can also
//!   write the generated module's WAT form.
//!
//! `--optimise` runs the source-to-source optimiser first, exactly as the
//! `compile_script(optimise=...)` path does (`apply_optimisations` over
//! the `optimise` rewrites), then compiles the rewritten source.

use tcl_cli_support::{
    OutputTarget, combine_sources, combined_effective_dialect, registry_for_dialect,
    write_binary_output, write_text_output,
};
use tcl_codegen::codegen::codegen_module;
use tcl_codegen::codegen::format::format_module_asm_named;
use tcl_codegen::codegen::wasm::{WasmCompileOptions, compile_wasm};
use tcl_compiler::cfg_builder::build_cfg_codegen_with_registry;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::lowering::lower_to_ir_for_bytecode_with_dialect;
use tcl_compiler::optimiser::{apply_optimisations, optimise_with_dialect};
use tcl_registry::CommandRegistry;

use crate::cli::InputArgs;

/// Apply the source-to-source optimiser when `optimise` is set, mirroring the
/// `compile_script(optimise=...)` entry: collect the rewrites, apply
/// them, and compile the rewritten text. Returns the (possibly unchanged)
/// source.
fn maybe_optimise(
    source: &str,
    registry: &CommandRegistry,
    dialect: &str,
    optimise_on: bool,
) -> String {
    if optimise_on {
        let profile = tcl_cli_support::environment::profile_for_dialect(dialect);
        apply_optimisations(
            source,
            &optimise_with_dialect(source, registry.facts(), Some(profile)),
        )
    } else {
        source.to_owned()
    }
}

/// Lower the CLI's complete combined document with its actual file grammar.
fn lower_disassembly_document(
    source: &str,
    registry: &CommandRegistry,
    dialect: &'static tcl_dialect::DialectProfile,
) -> tcl_compiler::command_binding::ir::Module {
    lower_to_ir_for_bytecode_with_dialect(
        source,
        registry.facts(),
        tcl_lexer::LexerConfig::for_file_grammar(dialect.grammar),
        Some(dialect),
    )
}

/// `tcl dis` — compile source and emit human-readable bytecode disassembly.
pub fn run_dis(input: &InputArgs, optimise_on: bool) -> anyhow::Result<u8> {
    let documents = input.read_documents()?;
    for document in &documents {
        document.require_faithful_source()?;
    }
    let dialect = combined_effective_dialect(&documents, input.dialect_profile()?);
    let registry = registry_for_dialect(dialect.name);
    let source = maybe_optimise(
        &combine_sources(&documents),
        &registry,
        dialect.name,
        optimise_on,
    );

    let ir = lower_disassembly_document(&source, &registry, dialect);
    let cfg = build_cfg_codegen_with_registry(&ir, false, registry.facts());
    let mut module = codegen_module(&cfg, &ir, registry.facts())?;
    tcl_explorer::live_entry::recompile_through_live_entry(&ir, &mut module);
    let wide_names = dialect
        .runtime_version()
        .is_some_and(tcl_dialect::TclVersion::emits_wide_instructions_only);
    let disassembly = format_module_asm_named(&module, wide_names);

    let target = OutputTarget::from_arg(input.output.as_deref());
    write_text_output(&target, &disassembly)?;
    Ok(0)
}

/// `tcl compwasm` — compile source through the canonical analysis-aware WASM
/// pipeline. Unsupported specialisations retain exact source-span runtime
/// fallback inside the generated module.
///
/// `optimisations` is the `--codegen-passes` selection. It defaults to empty:
/// an unflagged `tcl compwasm` emits the generic lowering, with every
/// semantic/AOT pass off.
pub fn run_compwasm(
    input: &InputArgs,
    wat_output: Option<&std::path::Path>,
    optimisations: tcl_explorer::SemanticOptimisationConfig,
) -> anyhow::Result<u8> {
    let documents = input.read_documents()?;
    for document in &documents {
        document.require_faithful_source()?;
    }
    let dialect = combined_effective_dialect(&documents, input.dialect_profile()?);
    let registry = registry_for_dialect(dialect.name);
    let source = combine_sources(&documents);

    let unit = CompilationUnit::build_for_dialect(&source, registry.facts(), false, dialect.name);
    let options = WasmCompileOptions::hosted().with_semantic_optimisations(optimisations);
    let mut wasm = compile_wasm(&unit, registry.facts(), options);
    let bytes = wasm.to_bytes();

    // Unlike the other verbs, `compwasm` defaults to a file, not stdout: a bare
    // `tcl compwasm script.tcl` must not dump raw WASM bytes to the terminal, so
    // it writes `out.wasm`; an explicit `-o -` still selects stdout.
    let target = match input.output.as_deref() {
        None => OutputTarget::File(std::path::PathBuf::from("out.wasm")),
        Some(path) => OutputTarget::from_arg(Some(path)),
    };
    write_binary_output(&target, &bytes)?;
    if let Some(wat_path) = wat_output {
        let wat_target = OutputTarget::from_arg(Some(wat_path));
        write_text_output(&wat_target, &wasm.to_wat())?;
    }

    let where_to = match &target {
        OutputTarget::Stdout => "stdout".to_owned(),
        OutputTarget::File(path) => path.display().to_string(),
    };
    tcl_cli_support::errln!("wrote wasm binary ({} bytes) to {where_to}", bytes.len());
    if let Some(reason) = wasm.plan.semantic_decline() {
        tcl_cli_support::errln!(
            "codegen plan: {} ({}: {})",
            wasm.plan.as_str(),
            reason.as_str(),
            reason.detail_kind()
        );
    } else {
        tcl_cli_support::errln!("codegen plan: {}", wasm.plan.as_str());
    }
    Ok(0)
}

#[cfg(test)]
mod original_disassembly_document_tests {
    use super::*;
    use tcl_compiler::command_binding::ir_facts::ModuleBinding;

    #[test]
    fn document_adapter_keeps_root_and_non_root_bom_roles_for_actual_dialects() {
        crate::install_surfaces();
        // naming.source.original-configured-script-completeness
        // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
        // Original command geometry does not grant a Native implementation.
        let source = "\u{feff}probe root\n\u{feff}probe later\n";
        for name in [
            "tcl8.4",
            "tcl8.5",
            "tcl8.6",
            "tcl9.0",
            "tcl9.1",
            "jim",
            "f5-irules",
            "f5-iapps",
            "f5-tmsh",
        ] {
            let environment = tcl_registry::model::ingress::resolve_known_environment(name)
                .expect("actual known provider ingress");
            let profile = environment.analyser_profile();
            let registry = environment.default_context_registry();
            let module = lower_disassembly_document(source, registry.commands(), profile);
            assert_eq!(
                module.source,
                tcl_lexer::SourceImage::document(source),
                "{name}"
            );
            assert_eq!(
                module.lexer_config,
                tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
                "{name}"
            );
            assert_eq!(module.dialect_profile, Some(profile), "{name}");
            let statements = &module.top_level.statements;
            assert_eq!(statements.len(), 2, "{name}: {statements:?}");
            let first = statements[0].tokens().expect("original root command");
            assert_eq!(
                first.argv_texts[0],
                if profile.grammar.script_skips_leading_bom {
                    "probe"
                } else {
                    "\u{feff}probe"
                },
                "{name}"
            );
            assert_eq!(
                &source[first.argv[0].as_range()],
                first.argv_texts[0],
                "{name}"
            );
            let later = statements[1].tokens().expect("original later command");
            assert_eq!(later.argv_texts[0], "\u{feff}probe", "{name}");
            assert_eq!(&source[later.argv[0].as_range()], "\u{feff}probe", "{name}");
            assert!(module.source_entry().native_entry.is_none(), "{name}");
        }
    }

    #[test]
    fn document_adapter_keeps_the_actual_custom_grammar_over_the_profile_label() {
        crate::install_surfaces();
        // naming.source.original-configured-script-completeness
        // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
        let environment = tcl_registry::model::ingress::resolve_known_environment("tcl9.1")
            .expect("actual C Tcl provider ingress");
        let mut custom = environment.analyser_profile().clone();
        custom.grammar.irules_brace_separator = true;
        custom.grammar.braced_var = tcl_dialect::BracedVarStyle::FirstClose;
        custom.grammar.array_index = tcl_dialect::ArrayIndexSyntax::Tcl8;
        let custom = custom.intern();
        let registry = environment.default_context_registry();
        let source = "\u{feff}probe {left}right\n\u{feff}probe tail";
        let module = lower_disassembly_document(source, registry.commands(), custom);
        assert_eq!(
            module.lexer_config,
            tcl_lexer::LexerConfig::for_file_grammar(custom.grammar)
        );
        assert_eq!(module.dialect_profile, Some(custom));
        let first = module.top_level.statements[0]
            .tokens()
            .expect("original split words");
        assert_eq!(first.argv_texts, ["probe", "left", "right"]);
        assert_eq!(&source[first.argv[2].as_range()], "right");
        let later = module.top_level.statements[1]
            .tokens()
            .expect("non-root mark retained");
        assert_eq!(later.argv_texts[0], "\u{feff}probe");
        assert!(module.source_entry().native_entry.is_none());
    }
}
