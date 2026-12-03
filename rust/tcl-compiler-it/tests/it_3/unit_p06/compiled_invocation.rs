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
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::*;
use tcl_names::command::BindingKind;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationFrame;
use tcl_registry::native_compilation::NativeCompilationMode;
use tcl_registry::native_compilation::NativeCompilationSelection;
//
//
//
//

fn analyse(
    source: &str,
    version: tcl_dialect::TclVersion,
    mode: NativeCompilationMode,
) -> SourceCommandBindings {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        tcl_registry::CommandRegistry::build_default().facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: NativeCompilationContext {
                catch_depth: Some(0),
                mode,
                frame: NativeCompilationFrame::ScriptCode,
                loop_depth: 0,
            },
            ..SourceAnalysisOptions::default()
        },
    )
}

#[test]
fn nested_generic_pid_keeps_the_original_list_length_admission() {
    crate::install_surfaces();
    let source = "set result [llength [pid]]";
    let analysis = analyse(
        source,
        tcl_dialect::TclVersion::V9_0,
        NativeCompilationMode::BytecodeObject,
    );
    for (head, offset) in [("set", 0), ("llength", 12), ("pid", 21)] {
        let binding = analysis.invocation_at_source(head, offset);
        assert_ne!(
            binding.native_compilation_admission_selection(),
            NativeCompilationSelection::Unknown,
            "{head}: runtime_unknown={} candidates={} reads_dynamic={}",
            binding.unknown,
            binding.compiled_candidates.len(),
            binding.variable_context.dynamic_bindings
        );
    }
    let segments = tcl_source::segment::segment_commands(source);
    let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        tcl_lexer::LexerConfig::default(),
        &segments[0],
    );
    analysis.stamp_original_tokens(&mut tokens);
    let nested = tokens
        .nested_bindings()
        .iter()
        .find(|(offset, _)| *offset == 12)
        .expect("exact original llength carrier");
    assert!(nested.1.admitted_inline_invocation().is_some());
}

#[test]
fn direct_procedure_slot_proof_keeps_alias_wrappers_distinct() {
    crate::install_surfaces();
    for (source, head, direct) in [
        ("proc p {} {return 1}; p", "p", true),
        (
            "proc p {} {return 1}; set target p; $target",
            "$target",
            true,
        ),
        (
            "proc p {} {return 1}; interp alias {} a {} p; set target a; $target",
            "$target",
            false,
        ),
        (
            "proc p {} {return 1}; interp alias {} a {} p; a",
            "a",
            false,
        ),
        (
            "proc p {} {return 1}; interp alias {} a {} p 7; a",
            "a",
            false,
        ),
    ] {
        let analysis = analyse(
            source,
            tcl_dialect::TclVersion::V9_1,
            NativeCompilationMode::Direct,
        );
        let offset = u32::try_from(source.rfind(head).unwrap()).unwrap();
        let binding = analysis.invocation_at_source(head, offset);
        assert_eq!(
            binding.called_slot_kind(),
            Some(if direct {
                BindingKind::Proc
            } else {
                BindingKind::Alias
            }),
            "{source}"
        );
        assert_eq!(
            binding.direct_procedure_target(head).is_some(),
            direct,
            "{source}"
        );
    }
}

#[test]
fn direct_registry_slot_proof_uses_captured_heads_and_rejects_wrappers() {
    crate::install_surfaces();
    for (source, head, direct) in [
        ("puts hi", "puts", true),
        ("set target puts; $target hi", "$target", true),
        ("namespace eval N {puts hi}", "puts", true),
        ("interp alias {} a {} puts; a hi", "a", false),
        (
            "interp alias {} a {} puts; set target a; $target hi",
            "$target",
            false,
        ),
    ] {
        let analysis = analyse(
            source,
            tcl_dialect::TclVersion::V9_1,
            NativeCompilationMode::Direct,
        );
        let offset = u32::try_from(source.rfind(head).unwrap()).unwrap();
        let binding = analysis.invocation_at_source(head, offset);
        assert_eq!(
            binding.called_slot_kind(),
            Some(if direct {
                BindingKind::Builtin
            } else {
                BindingKind::Alias
            }),
            "{source}"
        );
        assert_eq!(
            binding.direct_registry_target(head).is_some(),
            direct,
            "{source}"
        );
    }
}

#[test]
fn qualified_increment_preserves_the_next_procedure_command() {
    crate::install_surfaces();
    let source = "set ::count 0; proc operand {} {incr ::count; return x}; operand";
    let analysis = analyse(
        source,
        tcl_dialect::TclVersion::V8_5,
        NativeCompilationMode::BytecodeObject,
    );
    let offset = u32::try_from(source.find("return x").unwrap()).unwrap();
    let binding = analysis.invocation_at_source("return", offset);
    assert!(
        binding.proved_execution_target().is_some(),
        "return unknown={} absent={} dynamic_bindings={} dynamic_traces={} compiler={:?}",
        binding.unknown,
        binding.may_be_absent,
        binding.variable_context.dynamic_bindings,
        binding.variable_context.dynamic_traces,
        binding.native_compilation_selection()
    );
}

#[test]
fn string_equal_public_replacement_follows_its_original_compiler_shape() {
    crate::install_surfaces();
    // Implementation contract: naming.compiler.original-compiler-operand-coordinates
    // docs/design/analysis/name-resolution-proofs/compiler-original-operand-coordinates.md
    // The native scalar argv windows independently establish member shape;
    // this source-model control checks the replacement horizon, not a native run.
    for version in tcl_dialect::TclVersion::ALL {
        for member in ["equal", "eq", "\"equal\"", "{equal}", "equal -nocase"] {
            let source =
                format!("string {member} a [proc string {{args}} {{return CUSTOM}};set v a]");
            let analysis = analyse(&source, version, NativeCompilationMode::BytecodeObject);
            let binding = analysis.invocation_at_source("string", 0);
            let generic = if member == "equal -nocase" {
                version < tcl_dialect::TclVersion::V8_6
            } else {
                version == tcl_dialect::TclVersion::V8_4
                    && matches!(member, "\"equal\"" | "{equal}")
            };
            assert_eq!(
                binding.native_compilation_selection() == NativeCompilationSelection::Generic,
                generic,
                "{version:?}: {member}",
            );
            assert_eq!(
                binding
                    .proved_execution_target()
                    .is_some_and(|target| target.registry_backed),
                !generic,
                "{version:?}: {member}",
            );
        }
    }
}

#[test]
fn public_info_replacement_during_argv_preserves_selected_exists_operation() {
    crate::install_surfaces();
    let source = "info exists [proc info {args} {return CUSTOM}]";
    for version in tcl_dialect::TclVersion::ALL {
        let analysis = analyse(source, version, NativeCompilationMode::BytecodeObject);
        let binding = analysis.invocation_at_source("info", 0);
        if version == tcl_dialect::TclVersion::V8_4 {
            assert_eq!(
                binding.compiled_candidates,
                [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
            );
            assert!(
                binding
                    .proved_execution_target()
                    .is_some_and(|target| !target.registry_backed)
            );
        } else {
            let [proof] = binding.compiled_candidates.as_slice() else {
                panic!("expected selected original info exists on {version:?}");
            };
            assert_eq!(
                proof.operation,
                tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::InfoExists)
            );
            assert_eq!(proof.certainty, CompiledExecutionCertainty::Must);
            assert!(
                binding
                    .proved_execution_target()
                    .is_some_and(|target| target.registry_backed)
            );
            assert!(
                binding
                    .proved_target()
                    .is_some_and(|target| !target.registry_backed)
            );
        }
    }
}

#[test]
fn literal_list_operands_retain_the_actual_native_compiler_target() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        for (source, head, inline) in [
            (
                "lrange [proc lrange args {return CUSTOM}; set v {a b}] 0 end",
                "lrange",
                version >= tcl_dialect::TclVersion::V8_6,
            ),
            (
                "lassign [proc lassign args {return CUSTOM}; set v {a b}] x",
                "lassign",
                version >= tcl_dialect::TclVersion::V8_5,
            ),
        ] {
            let analysis = analyse(source, version, NativeCompilationMode::BytecodeObject);
            let binding = analysis.invocation_at_source(head, 0);
            assert_eq!(
                matches!(
                    binding.native_compilation_selection(),
                    NativeCompilationSelection::Inline { .. }
                ),
                inline,
                "{version:?}: {head}"
            );
            assert_eq!(
                binding
                    .proved_execution_target()
                    .is_some_and(|target| target.registry_backed),
                inline,
                "{version:?}: {head}"
            );
        }
    }
}

#[test]
fn escaped_head_compilation_uses_the_native_release_boundary() {
    crate::install_surfaces();
    let source = r"se\x74 x [rename set saved;proc set {args} {return CUSTOM};saved value 7]";
    for version in tcl_dialect::TclVersion::ALL {
        let analysis = analyse(source, version, NativeCompilationMode::BytecodeObject);
        let binding = analysis.invocation_at_source("set", 0);
        if version < tcl_dialect::TclVersion::V8_6 {
            assert_eq!(
                binding.compiled_candidates,
                [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
            );
            assert!(
                binding
                    .proved_execution_target()
                    .is_some_and(|target| !target.registry_backed)
            );
        } else {
            assert!(
                binding
                    .proved_execution_target()
                    .is_some_and(|target| target.registry_backed && target.command == "::set")
            );
            assert!(
                binding
                    .proved_target()
                    .is_some_and(|target| !target.registry_backed)
            );
        }
    }
}

#[test]
fn ensemble_compiler_selection_requires_its_original_private_implementation() {
    crate::install_surfaces();
    let source = "proc ::tcl::info::exists {args} {return PRIVATE}; info exists x";
    let analysis = analyse(
        source,
        tcl_dialect::TclVersion::V8_6,
        NativeCompilationMode::BytecodeObject,
    );
    let offset = u32::try_from(source.rfind("info exists").unwrap()).unwrap();
    let binding = analysis.invocation_at_source("info", offset);
    assert_eq!(
        binding.compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    let lookup = tcl_registry::native_compilation::NativeCompilationSpec {
        grammar: tcl_registry::native_compilation::NativeCompilationGrammar::InfoExists,
        operation: tcl_registry::SemanticOperationId::Intrinsic(
            tcl_registry::IntrinsicId::InfoExists,
        ),
        body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
    }
    .implementation_lookup(tcl_native_model::InvocationDialect::for_version(
        tcl_dialect::TclVersion::V8_6,
    ))
    .unwrap();
    assert!(!binding.proves_native_implementation_lookup(&lookup));
}

#[test]
fn unknown_compiler_keeps_possible_body_inventory_and_may_stores() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let source = "if {[IP::client_addr] eq {x}} {set flag 1}; list final";
    let analysis = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_dialect("f5-irules"),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                registry.profile().unwrap(),
            )),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ScriptCode,
                catch_depth: Some(0),
                loop_depth: 0,
            },
            ..SourceAnalysisOptions::default()
        },
    );
    let body = u32::try_from(source.find("set flag").unwrap()).unwrap();
    let binding = analysis.invocation_at_source("set", body);
    assert!(
        binding
            .proved_handler_target()
            .is_some_and(|target| target.registry_backed)
    );
    assert!(binding.proved_execution_target().is_none());
    let flag = tcl_compiler::var_resolve::canonical_literal_variable_key(
        "flag",
        &binding.variable_context,
        registry.facts(),
    )
    .expect("original setter operand selects its own namespace cell");
    let after = u32::try_from(source.find("list final").unwrap()).unwrap();
    let binding = analysis.invocation_at_source("list", after);
    assert!(binding.proved_handler_target().is_some());
    assert!(!binding.existing_namespace_cells.contains(&flag));
}

#[test]
fn native_selection_precedes_mutations_in_argv() {
    crate::install_surfaces();
    let source = "set x [proc set {args} {return CUSTOM}]; puts finished";
    for version in [
        tcl_dialect::TclVersion::V8_4,
        tcl_dialect::TclVersion::V8_6,
        tcl_dialect::TclVersion::V9_1,
    ] {
        let analysis = analyse(source, version, NativeCompilationMode::BytecodeObject);
        let proof = analysis.invocation_at_source("set", 0);
        assert!(
            proof
                .proved_target()
                .is_some_and(|target| !target.registry_backed),
            "live: {proof:#?}"
        );
        assert!(
            proof
                .proved_execution_target()
                .is_some_and(|target| target.registry_backed),
            "execution: {proof:#?}"
        );
        assert!(!proof.may_use_live_dispatch);
        let later = analysis
            .invocation_at_source("puts", u32::try_from(source.find("puts").unwrap()).unwrap());
        assert!(
            later.namespace_cell_presence.present.contains("::x"),
            "{later:#?}"
        );
    }
}

#[test]
fn direct_entry_uses_late_lookup_after_argv() {
    crate::install_surfaces();
    let source = "set x [proc set {args} {return CUSTOM}]";
    let analysis = analyse(
        source,
        tcl_dialect::TclVersion::V8_6,
        NativeCompilationMode::Direct,
    );
    let proof = analysis.invocation_at_source("set", 0);
    assert_eq!(
        proof.compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    assert!(
        proof
            .proved_execution_target()
            .is_some_and(|target| !target.registry_backed)
    );
}

#[test]
fn legacy_chunk_entry_and_modern_before_argv_guards_differ() {
    crate::install_surfaces();
    let source = "proc set {args} {return CUSTOM}; set x 1";
    let offset = u32::try_from(source.find("set x").unwrap()).unwrap();
    let legacy = analyse(
        source,
        tcl_dialect::TclVersion::V8_4,
        NativeCompilationMode::BytecodeObject,
    )
    .invocation_at_source("set", offset);
    assert!(
        legacy
            .proved_execution_target()
            .is_some_and(|target| target.registry_backed),
        "{legacy:#?}"
    );
    let modern = analyse(
        source,
        tcl_dialect::TclVersion::V8_6,
        NativeCompilationMode::BytecodeObject,
    )
    .invocation_at_source("set", offset);
    assert!(
        modern
            .proved_execution_target()
            .is_some_and(|target| !target.registry_backed),
        "{modern:#?}"
    );
}

#[test]
fn computed_head_does_not_acquire_a_compiler_hook_from_its_value() {
    crate::install_surfaces();
    let source = "set c set; $c x [proc set {args} {return CUSTOM}]";
    let offset = u32::try_from(source.find("$c x").unwrap()).unwrap();
    let proof = analyse(
        source,
        tcl_dialect::TclVersion::V8_6,
        NativeCompilationMode::BytecodeObject,
    )
    .invocation_at_source("$c", offset);
    assert_eq!(
        proof.compiled_candidates,
        [] as [tcl_compiler::command_binding::SourceCompiledInvocationProof; 0]
    );
    assert!(proof.may_use_live_dispatch);
    assert!(
        proof
            .proved_execution_target()
            .is_some_and(|target| !target.registry_backed),
        "{proof:#?}"
    );
}

#[test]
fn procedure_compilation_is_distinct_from_direct_file_entry() {
    crate::install_surfaces();
    let source = "proc p {} {set x [proc set {args} {return CUSTOM}]}; p";
    let offset = u32::try_from(source.find("set x").unwrap()).unwrap();
    let proof = analyse(
        source,
        tcl_dialect::TclVersion::V8_6,
        NativeCompilationMode::Direct,
    )
    .invocation_at_source("set", offset);
    assert!(
        proof
            .proved_execution_target()
            .is_some_and(|target| target.registry_backed),
        "{proof:#?}"
    );
}

#[test]
fn unknown_compiler_protocol_can_retain_handler_identity_without_an_opcode() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let analysis = SourceCommandBindings::analyse_with_options(
        "set x 1",
        tcl_lexer::LexerConfig::for_dialect("f5-irules"),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                registry.profile().expect("selected F5 profile"),
            )),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::BytecodeObject,
                frame: NativeCompilationFrame::ScriptCode,
                catch_depth: Some(0),
                loop_depth: 0,
            },
            ..SourceAnalysisOptions::default()
        },
    );
    let proof = analysis.invocation_at_source("set", 0);
    assert!(proof.compiled_execution_unknown());
    assert!(proof.proved_execution_target().is_none());
}

#[test]
fn original_chunk_compiler_selection_survives_unknown_runtime_occupancy() {
    crate::install_surfaces();
    // Implementation proof: naming.compiler.chunk-selection-runtime-occupancy
    // docs/design/analysis/name-resolution-proofs/chunk-selection-runtime-occupancy.md
    let source = "proc opaque {} {unknown}; opaque; set x VALUE";
    let offset = u32::try_from(source.find("set x").unwrap()).unwrap();
    for version in tcl_dialect::TclVersion::ALL {
        let unknown = analyse(source, version, NativeCompilationMode::Unknown);
        let binding = unknown.invocation_at_source("set", offset);
        assert_eq!(
            binding.native_compilation_admission_selection(),
            NativeCompilationSelection::Unknown
        );
    }
}
