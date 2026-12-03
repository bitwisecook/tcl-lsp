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
use super::support::*;
use tcl_compiler::native_byte_compilation::*;
use tcl_native_model::InvocationDialect;
use tcl_registry::CommandRegistry;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationMode;
use tcl_registry::native_compiler_words::NativeCompilerWords;
use tcl_runtime_api::native_compilation::NativeCompilerHookPresence;

#[test]
fn original_generic_selection_precedes_inline_emitter_availability() {
    use tcl_runtime_api::native_compilation::NativeCommandCompiler;
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let context = NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        frame: tcl_registry::native_compilation::NativeCompilationFrame::ProcedureCode,
        ..Default::default()
    };
    for version in tcl_dialect::TclVersion::ALL {
        let mut entry = entry(version);
        let mut target = binding(
            &entry.namespaces[0],
            b"original_worker",
            if version < tcl_dialect::TclVersion::V9_1 {
                NativeCompilerHookPresence::Absent
            } else {
                NativeCompilerHookPresence::Present
            },
        );
        target.compiler = Some(NativeCommandCompiler {
            registry_identity: "uplevel".into(),
            ensemble: None,
        });
        entry.commands.push(target);
        let module = source_module(b"original_worker 1 {error BODY}", &entry);
        let tcl_compiler::command_binding::ir::Statement::NativeCall { words, .. } =
            &module.top_level.statements[0]
        else {
            panic!("original words");
        };
        let selected = native_byte_command_plan(words, &entry, registry.facts(), context);
        if version < tcl_dialect::TclVersion::V9_1 {
            assert!(
                matches!(selected, Ok(NativeByteCommandPlan::Generic)),
                "{version:?}"
            );
        } else {
            let NativeByteCommandPlan::Registered(plan) = selected.unwrap() else {
                panic!("C9.1 original Uplevel compiler recipe");
            };
            assert_eq!(plan.binding, entry.commands[0]);
            assert_eq!(plan.context, context);
            assert_eq!(plan.operand_from, 1);
            assert_eq!(
                plan.dependencies,
                [] as [tcl_runtime_api::native_compilation::NativeCompilationBinding; 0]
            );
            assert!(
                plan.prerequisite.is_none(),
                "ordinary compiler has no delegated worker"
            );
            let original =
                NativeCompilerWords::capture(words, entry.source_string_protocol.unwrap()).unwrap();
            assert_eq!(
                tcl_registry::native_instruction_plan::native_instruction_plan(
                    plan.spec,
                    plan.selection,
                    &original,
                    plan.operand_from,
                    InvocationDialect::for_version(version),
                    context,
                )
                .unwrap(),
                tcl_registry::native_instruction_plan::NativeInstructionPlan::Uplevel(
                    tcl_registry::native_instruction_plan::NativeUplevelInstruction {
                        level_word: Some(1),
                        script_words: 2..3,
                    },
                ),
            );
        }
        if version == tcl_dialect::TclVersion::V9_1 {
            let script_context = NativeCompilationContext {
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
                ..context
            };
            assert!(matches!(
                native_byte_command_plan(words, &entry, registry.facts(), script_context),
                Ok(NativeByteCommandPlan::Generic)
            ));
            entry.commands[0].compiler = None;
            assert!(matches!(
                native_byte_command_plan(words, &entry, registry.facts(), context),
                Err(NativeByteCommandUnavailable::Registration)
            ));
        }
    }
}

#[test]
fn original_dynamic_expanded_head_keeps_generic_timing_and_literal_cpp_obligations() {
    crate::install_surfaces();
    // Native proof naming.command-head.literal-expansion-and-inline-replacement:
    // docs/design/analysis/name-resolution-proofs/command-head-literal-expansion-and-inline-replacement.md
    // Native proof naming.command-head.dynamic-expansion-after-replacement:
    // docs/design/analysis/name-resolution-proofs/command-head-dynamic-expansion-after-replacement.md
    // Native proof naming.command-head.empty-dynamic-expansion-exposes-written-head:
    // docs/design/analysis/name-resolution-proofs/command-head-empty-dynamic-expansion-exposes-written-head.md
    // Native six-engine control: tests/data/native_expanded_head/observations.tsv.
    // Modern C uses invokeExpanded for a dynamic head and storeScalar for
    // the literal parser-projected head, including command replacement.
    let observations = include_str!(
        "../../../../../tcl-compiler/tests/data/native_expanded_head/observations.tsv"
    );
    assert_eq!(observations.lines().count(), 6);
    assert!(
        observations
            .lines()
            .any(|row| row.starts_with("8.4|0|0|1|"))
    );
    assert!(
        observations
            .lines()
            .any(|row| row.starts_with("jim|0|0|0|A|1|"))
    );
    let registry = CommandRegistry::build_default();
    let context = NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        frame: tcl_registry::native_compilation::NativeCompilationFrame::ProcedureCode,
        ..Default::default()
    };
    for version in tcl_dialect::TclVersion::ALL
        .into_iter()
        .filter(|version| *version >= tcl_dialect::TclVersion::V8_5)
    {
        let observation = observations
            .lines()
            .find(|row| row.starts_with(&format!("{}|", version.version_string())))
            .unwrap();
        let fields: Vec<_> = observation.split('|').collect();
        assert_eq!(
            &fields[1..3],
            &["1", "1"],
            "dynamic dispatch and literal inline CPP"
        );
        assert_eq!(
            &fields[9..13],
            &[
                "1",
                "{too many nested evaluations (infinite loop?)}",
                "0",
                "A"
            ]
        );
        let entry = entry(version);
        for source in [b"{*}$command VALUE".as_slice(), b"{*}$command set x A"] {
            let module = source_module(source, &entry);
            let tcl_compiler::command_binding::ir::Statement::NativeCall { words, .. } =
                &module.top_level.statements[0]
            else {
                panic!("original expanded command");
            };
            assert_eq!(
                native_byte_command_plan(words, &entry, registry.facts(), context).unwrap(),
                NativeByteCommandPlan::Generic,
                "{version:?}"
            );
            let mut missing_point = entry.clone();
            missing_point.execution_point = None;
            assert_eq!(
                native_byte_command_plan(words, &missing_point, registry.facts(), context),
                Err(NativeByteCommandUnavailable::Entry)
            );
            let mut unsupported = entry.clone();
            unsupported.execution_point = Some(tcl_dialect::model::DialectPoint::for_tcl_version(
                tcl_dialect::TclVersion::V8_4,
            ));
            unsupported.name_protocol = tcl_syntax::naming::NamePolicyProtocol::for_native_point(
                unsupported.execution_point.unwrap(),
            );
            assert_eq!(
                native_byte_command_plan(words, &unsupported, registry.facts(), context),
                Err(NativeByteCommandUnavailable::Recipe)
            );
        }
        for source in [b"{*}{set x} A".as_slice(), b"{*}{} set x A"] {
            let module = source_module(source, &entry);
            let tcl_compiler::command_binding::ir::Statement::NativeCall { words, .. } =
                &module.top_level.statements[0]
            else {
                panic!("original projected command");
            };
            assert_eq!(
                native_byte_command_plan(words, &entry, registry.facts(), context),
                Err(NativeByteCommandUnavailable::Recipe)
            );
        }
    }
}
