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

//! Moved from `tcl-compiler/src/command_binding/command_presence.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;

#[test]
fn fixed_function_advice_requires_the_original_closed_native_table() {
    crate::install_surfaces();
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.4");
    let registry = owner.commands();
    let profile = registry.profile().expect("actual Tcl 8.4 fixture");
    for (function, expected) in [
        ("sin", SourceCommandSlotPresence::present()),
        ("min", SourceCommandSlotPresence::absent()),
        ("custom", SourceCommandSlotPresence::absent()),
    ] {
        let source = format!("expr {{{function}(1)}}");
        let site = u32::try_from(source.find(function).unwrap()).unwrap();
        for unknown_entry in [false, true] {
            let bindings = SourceCommandBindings::analyse_with_options(
                &source,
                tcl_lexer::LexerConfig::from_grammar(profile.grammar),
                owner.commands(),
                tcl_compiler::command_binding::SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        profile,
                    )),
                    native_compilation:
                        tcl_compiler::environment_ingress::authoring_native_compilation(),
                    unknown_entry,
                    ..Default::default()
                },
            );
            assert_eq!(
                bindings.diagnostic_math_function_presence_at(registry, function, site),
                if unknown_entry {
                    SourceCommandSlotPresence::unavailable()
                } else {
                    expected.clone()
                }
            );
            let script = tcl_names::origin::ExecutedScriptSource::contiguous(
                std::sync::Arc::clone(bindings.source_origin().unwrap()),
                &source,
                0,
            )
            .unwrap();
            assert!(
                bindings
                    .implicit_math_invocations_for_script(&script)
                    .iter()
                    .all(|call| call.fixed_prerequisite().is_none())
            );
        }
    }
}

fn logical_source_input() -> tcl_compiler::analyser::ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::projected_from_point(
        "logical-slot-source-advice",
        &[],
        "Explicit Logical source advice",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
    )
    .intern();
    tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
    )
}

#[test]
fn logical_source_slot_advice_requires_authentic_complete_ingress() {
    crate::install_surfaces();
    // naming.consumer.original-workspace-diagnostic-refinement
    // docs/design/analysis/name-resolution-proofs/original-workspace-diagnostic-refinement.md
    let input = logical_source_input();
    let context = input.context_registry();
    let dialect = tcl_native_model::InvocationDialect::of_profile(input.unit_profile());
    let options = tcl_compiler::command_binding::SourceAnalysisOptions {
        logical_source_input: Some(&input),
        invocation_dialect: Some(dialect),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let source = "missing";
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        input.lexer_config(),
        context.commands(),
        options,
    );
    let genuine = bindings.invocation_at_source("", 0);
    assert_eq!(genuine.logical_source_name_advice_input(), Some(&input));
    assert_eq!(
        genuine.selected_slot_diagnostic_presence(),
        SourceCommandSlotPresence::absent()
    );
    for options in [
        tcl_compiler::command_binding::SourceAnalysisOptions {
            logical_source_input: None,
            ..options
        },
        tcl_compiler::command_binding::SourceAnalysisOptions {
            execution_name_policy: Some(tcl_syntax::naming::ExecutionNamePolicy::NativeRecipe(
                tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6),
            )),
            ..options
        },
    ] {
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            input.lexer_config(),
            context.commands(),
            options,
        );
        assert!(
            bindings
                .invocation_at_source("", 0)
                .logical_source_name_advice_input()
                .is_none()
        );
    }
    let mut foreign = input.lexer_config();
    foreign.strict_quoting = !foreign.strict_quoting;
    let bindings =
        SourceCommandBindings::analyse_with_options(source, foreign, context.commands(), options);
    assert!(
        bindings
            .invocation_at_source("", 0)
            .logical_source_name_advice_input()
            .is_none()
    );
}

#[test]
fn logical_source_slot_advice_keeps_unknown_and_hosted_contexts_outside_absence() {
    crate::install_surfaces();
    // naming.consumer.original-workspace-diagnostic-refinement
    // docs/design/analysis/name-resolution-proofs/original-workspace-diagnostic-refinement.md
    let input = logical_source_input();
    let context = input.context_registry();
    let options = tcl_compiler::command_binding::SourceAnalysisOptions {
        logical_source_input: Some(&input),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
            input.unit_profile(),
        )),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let source = "missing";
    let unknown = SourceCommandBindings::analyse_with_options(
        source,
        input.lexer_config(),
        context.commands(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            unknown_entry: true,
            ..options
        },
    );
    assert_eq!(
        unknown
            .invocation_at_source("", 0)
            .selected_slot_diagnostic_presence(),
        SourceCommandSlotPresence::unavailable()
    );
    let hosted = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry(),
        input.lexer_config(),
    );
    let hosted_context = hosted.context_registry();
    let hosted_options = tcl_compiler::command_binding::SourceAnalysisOptions {
        logical_source_input: Some(&hosted),
        ..options
    };
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        hosted.lexer_config(),
        hosted_context.commands(),
        hosted_options,
    );
    let binding = bindings.invocation_at_source("", 0);
    assert!(binding.logical_source_name_advice_input().is_none());
    assert_eq!(
        binding.selected_slot_diagnostic_presence(),
        SourceCommandSlotPresence::unavailable()
    );
}

#[test]
fn math_slot_advice_uses_the_reached_post_operand_world() {
    crate::install_surfaces();
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = owner.commands();
    let profile = registry.profile().unwrap();
    for (source, function, expected) in [
        (
            "expr {missing()}",
            "missing",
            SourceCommandSlotPresence::absent(),
        ),
        (
            "proc ::tcl::mathfunc::f {} {return 1}; expr {f()}",
            "f",
            SourceCommandSlotPresence::present(),
        ),
        (
            "rename ::tcl::mathfunc::sin {}; expr {sin(1)}",
            "sin",
            SourceCommandSlotPresence::absent(),
        ),
        (
            "proc unknown args {return HANDLED}; expr {missing()}",
            "missing",
            SourceCommandSlotPresence::unavailable(),
        ),
    ] {
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
            registry,
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind(&format!("{function}(")).unwrap()).unwrap();
        assert_eq!(
            bindings.diagnostic_math_function_presence_at(registry, function, offset),
            expected,
            "{source}",
        );
    }
}
