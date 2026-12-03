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
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::registry_invocation::*;

#[test]
fn authored_declaration_coverage_keeps_completed_static_original_name() {
    crate::install_surfaces();
    for (source, expected) in [
        (r"proc p\uD800 {} {return VALUE}", true),
        ("proc helper {} {return VALUE}", true),
        ("proc $name {} {return VALUE}", false),
        ("proc [unknown] {} {return VALUE}", false),
        ("proc {*}$names {} {return VALUE}", false),
    ] {
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.4");
        let input = analysis.resolved_input.as_ref().unwrap();
        let registry = input.borrowed_context_registry().commands();
        let config = input.lexer_config();
        let context = InvocationMetadataContext::for_source_input(
            registry.facts(),
            input,
            config,
            Some(input.unit_profile()),
        )
        .unwrap();
        let command =
            tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
                .remove(0);
        let mut tokens =
            CommandTokens::from_segmented(&tcl_lexer::SourceMap::new(source), config, &command);
        analysis
            .retained_command_realm()
            .unwrap()
            .stamp_original_tokens(&mut tokens);
        assert_eq!(
            original_authored_procedure_declaration_for_source_coverage(
                registry.facts(),
                context,
                &tokens
            )
            .is_some(),
            expected,
            "{source}"
        );
        if expected {
            let mut changed = tokens.clone();
            changed.argv_texts[1] = "other".to_owned();
            assert!(
                original_authored_procedure_declaration_for_source_coverage(
                    registry.facts(),
                    context,
                    &changed
                )
                .is_none()
            );
        }
    }
}

fn module(source: &str) -> tcl_compiler::command_binding::ir::Module {
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
        source,
        context.commands().facts(),
        false,
        context.commands().profile().unwrap(),
    )
    .ir_module
}

fn switch_tokens(module: &tcl_compiler::command_binding::ir::Module) -> CommandTokens {
    let mut pending = module
        .procedures
        .values()
        .map(|p| &p.body)
        .collect::<Vec<_>>();
    while let Some(script) = pending.pop() {
        for statement in &script.statements {
            if let Some(tokens) = script.retained_source_tokens_for_statement(statement)
                && tokens
                    .argv_texts
                    .first()
                    .is_some_and(|head| head == "switch")
            {
                return tokens.clone();
            }
            pending.extend(statement.child_scripts());
        }
    }
    panic!("actual retained switch command");
}

#[test]
fn authored_simulation_case_structure_retains_source_purpose_without_native_frame() {
    crate::install_surfaces();
    let source = "proc f {x} {while 1 {switch -glob $x {a* {break} default {break}}}; puts $y}";
    let module = module(source);
    let tokens = switch_tokens(&module);
    let registry = module.resolved_registry();
    let context = InvocationMetadataContext::for_module(registry, &module).unwrap();
    let binding = tokens.source_binding().unwrap();
    assert_eq!(
        binding.original_source_advice_purpose(&tokens, context, registry),
        Some(tcl_compiler::command_binding::OriginalInvocationSourcePurpose::AuthoredSimulation)
    );
    assert!(module.source_entry().native_entry.is_none());
    assert_eq!(
        binding.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Generic
    );
    assert!(admitted_native_compiler_invocation(registry, None, &tokens).is_none());
    assert!(
        normal_representation_invocation_with_metadata_context(registry, Some(context), &tokens)
            .is_none()
    );
}
