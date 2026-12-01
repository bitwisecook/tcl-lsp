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

use crate::body_identity::fixture_id;
#[allow(unused_imports)]
use std::collections::HashSet;
#[allow(unused_imports)]
use std::ops::{Deref, DerefMut};
#[allow(unused_imports)]
use tcl_compiler::backend_registry::{
    BackendDeclineReason, BackendPlanKind, BackendRegistry, BackendSelection, BackendSelector,
    SelectionFacts, SelectionInput, SelectionRegion, SelectorDecision, SelectorPriority,
    SelectorRequest,
};
#[allow(unused_imports)]
use tcl_compiler::common_aot_plan::{CommonAotEnvironment, NativeDecline};
#[allow(unused_imports)]
use tcl_compiler::compilation_unit::CompilationUnit;
#[allow(unused_imports)]
use tcl_compiler::executable_ir::{
    ExecutableFunction, ExecutableInstruction, InvocationResolution, SourceCompatibilityDecline,
};
#[allow(unused_imports)]
use tcl_compiler::mixed_region_plan::{GuardedSelectionEvidence, InvocationSelection, RegionPlan};
#[allow(unused_imports)]
use tcl_compiler::native_lowering::NativeTierReport;
#[allow(unused_imports)]
use tcl_compiler::semantic_analysis::{
    ExecutableAnalysisAvailability, MixedRegionPlanAvailability,
};
#[allow(unused_imports)]
use tcl_compiler::semantic_optimisation::{SemanticOptimisationConfig, SemanticOptimisationPassId};
#[allow(unused_imports)]
use tcl_compiler::target_contract::{
    LegalisationRequirements, TargetCapabilities, TargetContract, TargetFamily,
};
#[allow(unused_imports)]
use tcl_registry::{CommandRegistry, SemanticOperationId};

use tcl_codegen::codegen::wasm::WasmOp;
use tcl_codegen::codegen::wasm::*;
use tcl_runtime_api::codegen_abi::CodegenAbiImportId;

fn unit(source: &str, registry: &CommandRegistry) -> CompilationUnit {
    CompilationUnit::build_for_dialect(source, registry, false, "tcl8.6")
}

/// The unsigned LEB128 value a `call` operand encodes (the WebAssembly
/// binary format's integer encoding).
fn leb128_unsigned(bytes: &[u8]) -> u64 {
    let mut value = 0;
    for (shift, byte) in bytes.iter().enumerate() {
        value |= u64::from(byte & 0x7F) << (7 * shift);
        if byte & 0x80 == 0 {
            break;
        }
    }
    value
}

/// Count the `call` sites reaching one runtime import.
fn calls_to(module: &WasmModule, import: CodegenAbiImportId) -> usize {
    let Some(index) = module
        .imports
        .iter()
        .position(|candidate| candidate.name == import.descriptor().name)
    else {
        return 0;
    };
    module
        .functions
        .iter()
        .flat_map(|function| &function.body)
        .filter(|instruction| {
            instruction.op == WasmOp::Call && leb128_unsigned(&instruction.operands) == index as u64
        })
        .count()
}

fn native_i64_options() -> WasmCompileOptions {
    [
        SemanticOptimisationPassId::DirectProc,
        SemanticOptimisationPassId::MaterialisableSlot,
        SemanticOptimisationPassId::FrameElision,
        SemanticOptimisationPassId::NativeInteger,
        SemanticOptimisationPassId::SemanticOperationSpecialisation,
    ]
    .into_iter()
    .fold(
        WasmCompileOptions::hosted().for_sealed_program(),
        WasmCompileOptions::with_semantic_optimisation,
    )
}

const SEALED_NATIVE_ADD: &str =
    "proc add {b c} {return [expr {$b + $c}]}\nset d 2\nset e 4\nputs [add $d $e]\n";

#[test]
fn compiler_admission_evaluates_one_original_chunk_before_any_stores_or_exports() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.4").unwrap());
    let source = "set flag 0; set before 1; if {$flag} {set}; proc uncalled {} {set}";
    let profile = tcl_dialect::DialectProfile::find("tcl8.4").unwrap();
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
            mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
            frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
            loop_depth: 0,
            catch_depth: Some(0),
        },
        ..Default::default()
    };
    let unit = CompilationUnit::build_with_source_entry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: &registry,
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        &entry,
    );
    let output = compile_wasm(&unit, &registry, WasmCompileOptions::hosted().native_tier());
    assert!(matches!(
        output.plan.semantic_decline(),
        Some(WasmSemanticDecline::NativeCompilationAdmissionRequired)
    ));
    assert!(output.native.enabled);
    assert_eq!(calls_to(&output.module, CodegenAbiImportId::EvalCode), 1);
    assert_eq!(calls_to(&output.module, CodegenAbiImportId::VarSet), 0);
    assert_eq!(
        calls_to(&output.module, CodegenAbiImportId::ProcDefineNative),
        0
    );
    assert_eq!(
        calls_to(&output.module, CodegenAbiImportId::ProcDefineOriginalArgv),
        0
    );
    assert_eq!(output.module.functions.len(), 1);
    assert_eq!(output.module.functions[0].kind, "host-compilation-entry");
    assert!(
        output
            .module
            .data_segments
            .iter()
            .any(|segment| segment.data.as_slice() == source.as_bytes())
    );
    assert!(
        !output.module.functions[0]
            .body
            .iter()
            .any(|instruction| instruction.op == WasmOp::TableSet)
    );
}

#[test]
fn missing_original_compilation_source_is_a_typed_host_refusal() {
    crate::install_surfaces();
    use std::sync::Arc;
    use tcl_compiler::native_compilation_admission::NativeCompilationAdmission;
    let registry = CommandRegistry::build_default();
    let mut unit = unit("set before 1", &registry);
    unit.ir_module.top_level.native_compilation_admission =
        Some(Arc::new(NativeCompilationAdmission {
            source: None,
            failure: None,
            provider_required: true,
        }));
    let output = compile_wasm(&unit, &registry, WasmCompileOptions::hosted().native_tier());
    assert!(matches!(
        output.plan.semantic_decline(),
        Some(WasmSemanticDecline::NativeCompilationSourceUnavailable)
    ));
    assert_eq!(calls_to(&output.module, CodegenAbiImportId::EvalCode), 0);
    assert_eq!(calls_to(&output.module, CodegenAbiImportId::VarSet), 0);
    assert_eq!(
        calls_to(&output.module, CodegenAbiImportId::ProcDefineOriginalArgv),
        0
    );
    assert!(
        output.module.functions[0]
            .body
            .iter()
            .any(|instruction| instruction.op == WasmOp::Unreachable)
    );
}

#[test]
fn a_bad_uncalled_procedure_remains_lazy_source_instead_of_a_native_export() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = "proc bad {required} {set before 1; set}; set result OK";
    let unit = CompilationUnit::build_for_dialect(source, &registry, false, "tcl8.4");
    assert!(
        !tcl_compiler::native_compilation_admission::script_requires_admission(
            &unit.ir_module.top_level
        )
    );
    assert!(
        tcl_compiler::native_compilation_admission::script_requires_admission(
            &unit
                .ir_module
                .procedures
                .get(&fixture_id(&unit.ir_module.procedures, "::bad"))
                .expect("authored fixture body")
                .body
        )
    );
    let output = compile_wasm(&unit, &registry, WasmCompileOptions::hosted().native_tier());
    assert!(
        !output
            .module
            .functions
            .iter()
            .any(|function| function.name == "::bad")
    );
    // A definition without a compiled table entry keeps the original source
    // body. Its host entry retains independent pre-formal admission.
    assert!(
        calls_to(&output.module, CodegenAbiImportId::EvalCode)
            + calls_to(&output.module, CodegenAbiImportId::ProcRegister)
            + calls_to(&output.module, CodegenAbiImportId::ProcDefineNative)
            + calls_to(&output.module, CodegenAbiImportId::ProcDefineOriginalArgv)
            > 0
    );
    assert!(
        output
            .module
            .data_segments
            .iter()
            .any(|segment| segment.data.as_slice() == b"set before 1; set")
    );
}

#[test]
fn the_native_tier_records_a_declined_function_and_keeps_the_legacy_walk() {
    crate::install_surfaces();
    use tcl_compiler::native_lowering::{FunctionDecline, FunctionStatus};
    let registry = CommandRegistry::build_default();
    let unit = CompilationUnit::build_for_dialect(
        "foreach x {a b} {puts $x}\n",
        &registry,
        false,
        "tcl9.0",
    );
    let output = compile_wasm(&unit, &registry, WasmCompileOptions::hosted().native_tier());
    assert_eq!(
        output.native.function("::top").map(|report| &report.status),
        Some(&FunctionStatus::Declined(
            FunctionDecline::UnloweredInstruction("operand-expression")
        ))
    );
    assert!(calls_to(&output.module, CodegenAbiImportId::EvalCode) >= 1);
}

#[test]
fn the_native_tier_is_off_by_default() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let unit = unit("set a 1\nputs $a\n", &registry);
    let output = compile_wasm(&unit, &registry, WasmCompileOptions::hosted());
    assert!(!output.native.enabled);
    assert!(output.native.functions.is_empty());
    let tiered = compile_wasm(&unit, &registry, WasmCompileOptions::hosted().native_tier());
    assert!(tiered.native.enabled);
}

#[test]
fn hosted_literal_invocation_selects_executable_generic_argv_plan() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut output = compile_wasm(
        &unit("string length hello", &registry),
        &registry,
        WasmCompileOptions::hosted(),
    );

    assert!(matches!(output.plan, WasmCodegenPlan::GenericInvoke { .. }));
    let wat = output.to_wat();
    assert!(wat.contains("tcl_invoke_argv"), "{wat}");
    assert!(!wat.contains("tcl_eval"), "{wat}");
    assert!(
        output
            .data_segments
            .iter()
            .all(|segment| segment.offset >= RESERVED_DATA_BASE)
    );
}

#[test]
fn guarded_intrinsic_enablement_emits_runtime_guarded_argv_path() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = unit("string length hello", &registry);
    let mut off = compile_wasm(&source, &registry, WasmCompileOptions::hosted());
    let mut on = compile_wasm(
        &source,
        &registry,
        WasmCompileOptions::hosted()
            .with_semantic_optimisation(SemanticOptimisationPassId::GuardedIntrinsic),
    );

    let off_regions = off.plan.region_plan().plan().expect("off region plan");
    let on_regions = on.plan.region_plan().plan().expect("on region plan");
    let node = tcl_source::words::NodeId::from_path(vec![0]);
    assert_eq!(
        off_regions.region(&node).unwrap().selected_kind(),
        tcl_compiler::mixed_region_plan::RegionSelectionKind::GenericPrebuiltArgv
    );
    assert_eq!(
        on_regions.region(&node).unwrap().selected_kind(),
        tcl_compiler::mixed_region_plan::RegionSelectionKind::GuardedIntrinsic
    );
    let off_wat = off.to_wat();
    let on_wat = on.to_wat();
    assert!(off_wat.contains("tcl_invoke_argv"), "{off_wat}");
    assert!(!off_wat.contains("tcl_codegen_guard_"), "{off_wat}");
    assert!(!off_wat.contains("tcl_intrinsic_invoke_argv"), "{off_wat}");
    assert!(!off_wat.contains("tcl_value_new_wide_int"), "{off_wat}");
    for import in [
        "tcl_codegen_guard_prepare",
        "tcl_codegen_guard_check",
        "tcl_codegen_guard_release",
        "tcl_intrinsic_invoke_argv",
    ] {
        assert!(on_wat.contains(import), "missing {import}: {on_wat}");
    }
    assert!(on_wat.contains("i64.eqz"), "{on_wat}");
    assert!(on_wat.contains("tcl_invoke_argv"), "{on_wat}");
}

#[test]
fn native_i64_add_requires_every_opt_in_and_a_sealed_environment() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let unit = CompilationUnit::build_for_dialect(SEALED_NATIVE_ADD, &registry, false, "tcl9.0");
    for pass in [
        SemanticOptimisationPassId::DirectProc,
        SemanticOptimisationPassId::MaterialisableSlot,
        SemanticOptimisationPassId::FrameElision,
        SemanticOptimisationPassId::NativeInteger,
        SemanticOptimisationPassId::SemanticOperationSpecialisation,
    ] {
        let mut config = native_i64_options().semantic_optimisations();
        config.disable(pass);
        let mut output = compile_wasm(
            &unit,
            &registry,
            WasmCompileOptions::hosted()
                .for_sealed_program()
                .with_semantic_optimisations(config),
        );
        assert!(
            matches!(output.plan, WasmCodegenPlan::General { .. }),
            "{pass:?}"
        );
        assert!(!output.to_wat().contains("tcl_value_new_wide_int"));
    }
    // Rebuild the exact enabled configuration under the default hosted
    // premise; a target alone cannot authorise native-only state.
    let hosted_options = [
        SemanticOptimisationPassId::DirectProc,
        SemanticOptimisationPassId::MaterialisableSlot,
        SemanticOptimisationPassId::FrameElision,
        SemanticOptimisationPassId::NativeInteger,
        SemanticOptimisationPassId::SemanticOperationSpecialisation,
    ]
    .into_iter()
    .fold(WasmCompileOptions::hosted(), |options, pass| {
        options.with_semantic_optimisation(pass)
    });
    let mut hosted = compile_wasm(&unit, &registry, hosted_options);
    assert!(matches!(hosted.plan, WasmCodegenPlan::General { .. }));
    assert!(!hosted.to_wat().contains("tcl_value_new_wide_int"));

    let mut eval_only = compile_wasm(
        &unit,
        &registry,
        native_i64_options().for_eval_only_test_host(),
    );
    assert!(matches!(eval_only.plan, WasmCodegenPlan::General { .. }));
    let eval_only_wat = eval_only.to_wat();
    assert!(!eval_only_wat.contains("tcl_value_new_wide_int"));
    assert!(!eval_only_wat.contains("tcl_codegen_puts"));
}

#[test]
fn native_i64_add_declines_when_an_extra_top_level_statement_survives() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let unit = CompilationUnit::build_for_dialect(
        "puts before\nproc add {b c} {return [expr {$b + $c}]}\nset d 2\nset e 4\nputs [add $d $e]\n",
        &registry,
        false,
        "tcl9.0",
    );
    let mut output = compile_wasm(&unit, &registry, native_i64_options());
    assert!(matches!(output.plan, WasmCodegenPlan::General { .. }));
    let wat = output.to_wat();
    assert!(!wat.contains("tcl_value_new_wide_int"), "{wat}");
    assert!(wat.contains("tcl_eval_code"), "{wat}");
}

#[test]
fn sealed_native_i64_add_preserves_standalone_bootstrap_decline() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let unit = unit(SEALED_NATIVE_ADD, &registry);
    let options = [
        SemanticOptimisationPassId::DirectProc,
        SemanticOptimisationPassId::MaterialisableSlot,
        SemanticOptimisationPassId::FrameElision,
        SemanticOptimisationPassId::NativeInteger,
        SemanticOptimisationPassId::SemanticOperationSpecialisation,
    ]
    .into_iter()
    .fold(
        WasmCompileOptions::standalone(false).for_sealed_program(),
        WasmCompileOptions::with_semantic_optimisation,
    );
    let output = compile_wasm(&unit, &registry, options);
    assert!(matches!(output.plan, WasmCodegenPlan::General { .. }));
    assert!(
        output
            .functions
            .iter()
            .any(|function| function.name == "_start")
    );
}

#[test]
fn broad_source_records_typed_semantic_decline_on_general_plan() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut output = compile_wasm(
        &unit("string length $value", &registry),
        &registry,
        WasmCompileOptions::hosted(),
    );

    let WasmCodegenPlan::General {
        semantic_decline:
            WasmSemanticDecline::BackendSelection(BackendDeclineReason::NoViablePlan {
                attempts, ..
            }),
        ..
    } = &output.plan
    else {
        panic!("expected typed backend decline, got {:?}", output.plan);
    };
    assert_ne!(attempts.as_slice(), []);
    assert!(output.to_wat().contains("tcl_eval_code"));
}

#[test]
fn general_wasm_plan_retains_mixed_region_evidence_without_selecting_it() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut output = compile_wasm(
        &unit(
            "puts one\nset value 2\nif {$enabled} {puts enabled}\nputs two",
            &registry,
        ),
        &registry,
        WasmCompileOptions::hosted(),
    );

    assert!(matches!(output.plan, WasmCodegenPlan::General { .. }));
    let MixedRegionPlanAvailability::Available(regions) = output.plan.region_plan() else {
        panic!("mixed region evidence must survive WASM selection decline");
    };
    let selected: Vec<_> = regions
        .regions()
        .map(|(node, region)| (node.path(), region.selected_kind().as_str()))
        .collect();
    assert_eq!(
        selected,
        vec![
            (&[0][..], "generic-prebuilt-argv"),
            (&[1][..], "lowered"),
            // The `if` is projected into executable edges, so it plans as a
            // structured region and the invocation in its body is a region
            // of its own nested under it.
            (&[2][..], "structured"),
            (&[2, 0, 0][..], "generic-prebuilt-argv"),
            (&[3][..], "generic-prebuilt-argv"),
        ]
    );
    assert!(output.to_wat().contains("tcl_eval_code"));
}

#[test]
fn unavailable_executable_ir_retains_typed_region_plan_availability() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let output = compile_wasm(
        &unit("", &registry),
        &registry,
        WasmCompileOptions::hosted(),
    );

    assert!(matches!(
        output.plan.region_plan(),
        MixedRegionPlanAvailability::ExecutableUnavailable
    ));
    assert!(matches!(
        output.plan.semantic_decline(),
        Some(WasmSemanticDecline::ExecutableUnavailable(
            WasmExecutableAvailabilityDecline::Source(SourceCompatibilityDecline::EmptyScript)
        ))
    ));
}

#[test]
fn standalone_records_packaging_decline_on_the_same_emitter() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let output = compile_wasm(
        &unit("puts hello", &registry),
        &registry,
        WasmCompileOptions::standalone(true),
    );

    assert!(matches!(
        output.plan,
        WasmCodegenPlan::General {
            semantic_decline: WasmSemanticDecline::Packaging(
                WasmPackagingConstraint::StandaloneBootstrap
            ),
            ..
        }
    ));
    assert!(
        output
            .functions
            .iter()
            .any(|function| function.name == "_start")
    );
}

#[test]
fn invalid_semantic_layout_declines_before_the_single_emitter_runs() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut output = compile_wasm(
        &unit("string length hello", &registry),
        &registry,
        WasmCompileOptions::hosted().with_data_base(0),
    );

    assert!(matches!(
        output.plan,
        WasmCodegenPlan::General {
            semantic_decline: WasmSemanticDecline::PlanLayout(
                WasmExecutableInvokeDecline::InvalidDataBase
            ),
            ..
        }
    ));
    assert!(output.to_wat().contains("tcl_eval_code"));
}
