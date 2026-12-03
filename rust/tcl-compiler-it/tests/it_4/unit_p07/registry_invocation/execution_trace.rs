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

//! Moved from `tcl-compiler/src/registry_invocation/execution_trace.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use

use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::compilation_unit::CompilationUnit;
fn native_unit(
    source: &str,
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> crate::unit_support::native_entry::RetainedNativeUnit {
    native_unit_with_setup(source, context, |_| {})
}

fn native_unit_with_setup(
    source: &str,
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
    setup: impl FnOnce(&mut tcl_vm::Vm),
) -> crate::unit_support::native_entry::RetainedNativeUnit {
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let (owner, captured) =
        crate::unit_support::native_entry::captured_native_entry_with_owner_using(profile, setup);
    native_unit_from_entry(source, context, owner, captured)
}

fn native_unit_from_entry(
    source: &str,
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
    owner: tcl_vm::Vm,
    captured: tcl_runtime_api::NativeCompilationEntry,
) -> crate::unit_support::native_entry::RetainedNativeUnit {
    native_profile_unit_from_entry(
        source,
        context,
        owner,
        captured,
        tcl_dialect::DialectProfile::find("tcl9.0").unwrap(),
    )
}

fn native_profile_unit_from_entry(
    source: &str,
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
    owner: tcl_vm::Vm,
    captured: tcl_runtime_api::NativeCompilationEntry,
    profile: &'static tcl_dialect::DialectProfile,
) -> crate::unit_support::native_entry::RetainedNativeUnit {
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
            config: tcl_lexer::LexerConfig::for_dialect(profile.name),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(&context),
    );
    let retained = crate::unit_support::native_entry::RetainedNativeUnit::new(unit, owner);
    drop(entry);
    drop(context);
    retained
}

fn tokens_at(
    unit: &CompilationUnit,
    offset: usize,
) -> &tcl_compiler::command_binding::ir::CommandTokens {
    let offset = u32::try_from(offset).unwrap();
    let function = unit.function_unit_at(offset);
    function
        .cfg
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .filter_map(|statement| {
            tcl_compiler::command_binding::ir::CommandBindingSites::unanimous_statement_source_tokens(
                &function.cfg.command_binding_sites,
                statement,
            )
        })
        .find(|tokens| {
            tokens
                .argv
                .first()
                .is_some_and(|span| span.start() == offset)
        })
        .expect("actual complete source vector at its original head")
}

fn invoke_setup(vm: &mut tcl_vm::Vm, command: &str, words: &[&str]) {
    let values = words
        .iter()
        .map(|word| tcl_vm::Value::new_native_string_bytes(word.as_bytes()))
        .collect::<Vec<_>>();
    assert_eq!(
        vm.try_invoke_command(command, &values).unwrap().code,
        tcl_runtime_api::Code::Ok
    );
}

#[test]
fn original_opaque_trace_target_keeps_the_hazard_dynamic() {
    crate::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    let source = "proc :target args {}; trace add execution :target enter list";
    let unit = native_unit(source, std::sync::Arc::clone(&context));
    assert!(unit.ir_module.has_dynamic_trace);
}

#[test]
fn original_native_token_observers_follow_add_remove_and_rename() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    for (source, command, observed) in [
        (
            "proc cb args {}; trace add execution string enter cb; llength {a b}",
            "llength {a b}",
            false,
        ),
        (
            "proc cb args {}; trace add execution llength enter cb; llength {a b}",
            "llength {a b}",
            true,
        ),
        (
            "proc cb args {}; trace add execution llength enter cb; trace remove execution llength enter cb; llength {a b}",
            "llength {a b}",
            false,
        ),
        (
            "proc cb args {}; trace add execution llength enter cb; rename llength kept; kept {a b}",
            "kept {a b}",
            true,
        ),
        (
            "proc cb args {}; trace add execution llength enter cb; rename llength kept; trace remove execution kept enter cb; kept {a b}",
            "kept {a b}",
            false,
        ),
    ] {
        let unit = native_unit(source, std::sync::Arc::clone(&context));
        let offset = source.rfind(command).unwrap();
        let binding = tokens_at(&unit, offset).source_binding().unwrap();
        assert_eq!(!binding.unobserved_native_dispatch(), observed, "{source}");
    }
}

#[test]
fn captured_native_trace_flag_is_reached_before_empty_module_inventory() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    for (stage, name, observed) in [
        (0, "llength", false),
        (1, "llength", true),
        (2, "llength", false),
        (3, "kept", true),
    ] {
        let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
        let (owner, captured) =
            crate::unit_support::native_entry::captured_native_entry_with_owner_using(
                profile,
                |vm| {
                    let original = vm.registered_command_token_bytes(b"llength").unwrap();
                    if stage != 0 {
                        invoke_setup(
                            vm,
                            "trace",
                            &["add", "execution", "llength", "enter", "list"],
                        );
                    }
                    if stage == 2 {
                        invoke_setup(
                            vm,
                            "trace",
                            &["remove", "execution", "llength", "enter", "list"],
                        );
                    }
                    if stage == 3 {
                        invoke_setup(vm, "rename", &["llength", "kept"]);
                        assert_eq!(
                            vm.registered_command_token_bytes(b"kept")
                                .unwrap()
                                .generation(),
                            original.generation()
                        );
                    }
                },
            );
        let row = captured
            .commands
            .iter()
            .find(|row| {
                row.slot.namespace.is_root() && row.slot.simple.as_bytes() == name.as_bytes()
            })
            .unwrap();
        assert_eq!(row.has_execution_trace, observed);
        let original_token = row.token;
        let original_interpreter = captured.interpreter;
        let source = format!("{name} {{a b}}");
        let unit =
            native_unit_from_entry(&source, std::sync::Arc::clone(&context), owner, captured);
        assert!(unit.ir_module.traced_commands.is_empty());
        let tokens = tokens_at(&unit, 0);
        if let Some(target) = tokens.source_binding().unwrap().proved_target() {
            let runtime = target.identity.as_ref().unwrap().runtime.unwrap();
            assert_eq!(runtime.token, original_token);
            assert_eq!(runtime.interpreter, original_interpreter);
        }
    }
}
