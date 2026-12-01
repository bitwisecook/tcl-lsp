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
use std::collections::BTreeMap;
#[allow(unused_imports)]
use std::collections::HashSet;
use tcl_codegen::codegen::wasm::*;
use tcl_codegen::codegen::wasm::{WasmCodegenPlan, compile_wasm};
#[allow(unused_imports)]
use tcl_compiler::analyses::{ConstValue, LatticeValue};
#[allow(unused_imports)]
use tcl_compiler::common_aot_plan::{
    ClosedProgramCoverageDecision, ClosedProgramCoverageEvidence, ClosedProgramStatementEvidence,
    CommonAotEnvironment, CommonAotProofPlan, DirectActualValue, DirectCallSiteId,
    DirectProcBodyDecision, DirectProcDecision, DirectProcEvidence, MaterialisableSlotDecision,
    NativeDecline, NativeDeclineReason, NativePremise, SemanticCallArgument, SemanticCallDecision,
    SsaValueIdentity,
};
#[allow(unused_imports)]
use tcl_compiler::compilation_unit::CompilationUnit;
#[allow(unused_imports)]
use tcl_compiler::intervals::Interval;
#[allow(unused_imports)]
use tcl_compiler::native_integer_proof::{
    NativeAddDecision, NativeAddExecution, NativeAddResult, NativeIntegerPolicy,
    NativeIntegerProof, prove_native_integer_adds_for_body,
};
#[allow(unused_imports)]
use tcl_compiler::semantic_optimisation::{SemanticOptimisationConfig, SemanticOptimisationPassId};
#[allow(unused_imports)]
use tcl_compiler::types::TypeShape;
#[allow(unused_imports)]
use tcl_registry::hooks::LoweringHookId;
#[allow(unused_imports)]
use tcl_registry::value_transfer::NumericValue;
#[allow(unused_imports)]
use tcl_registry::{CommandRegistry, IntrinsicId, SemanticOperationId};

const SEALED: &str =
    "proc add {b c} {return [expr {$b + $c}]}\nset d 2\nset e 4\nputs [add $d $e]\n";

fn options(passes: &[SemanticOptimisationPassId]) -> WasmCompileOptions {
    passes.iter().fold(
        WasmCompileOptions::hosted().for_sealed_program(),
        |options, pass| options.with_semantic_optimisation(*pass),
    )
}

fn plan_of(source: &str, options: WasmCompileOptions) -> WasmCodegenPlan {
    let registry = CommandRegistry::build_default();
    let unit = CompilationUnit::build_for_dialect(source, &registry, false, "tcl9.0");
    compile_wasm(&unit, &registry, options).plan
}

/// One line per rejected premise: the premise (and its pass), the reason,
/// and how many call sites it was rejected at.
fn summary(plan: &WasmCodegenPlan) -> Vec<String> {
    plan.native_declines()
        .iter()
        .map(|decline| {
            let premise = match decline.premise {
                NativePremise::Pass(pass) => format!("pass {}", pass.as_str()),
                other => other.as_str().to_owned(),
            };
            let sites = match decline.sites.len() {
                0 => String::new(),
                count => format!(" x{count}"),
            };
            format!("{premise}: {}{sites}", decline.reason.as_str())
        })
        .collect()
}

/// The passes the native `i64` addition consumes, in the order it records them.
const REQUIRED_PASSES: [SemanticOptimisationPassId; 5] = [
    SemanticOptimisationPassId::DirectProc,
    SemanticOptimisationPassId::MaterialisableSlot,
    SemanticOptimisationPassId::FrameElision,
    SemanticOptimisationPassId::NativeInteger,
    SemanticOptimisationPassId::SemanticOperationSpecialisation,
];

#[test]
fn an_addition_nobody_asked_for_records_the_options_premises_alone() {
    crate::install_surfaces();
    let plan = plan_of(SEALED, WasmCompileOptions::hosted());
    assert_eq!(
        summary(&plan),
        [
            "sealed-program: hosted-environment",
            "pass direct-proc: pass-disabled",
            "pass materialisable-slot: pass-disabled",
            "pass frame-elision: pass-disabled",
            "pass native-integer: pass-disabled",
            "pass semantic-operation-specialisation: pass-disabled",
        ]
    );
    assert!(plan.native_declines().iter().all(|d| d.sites.is_empty()));
}

#[test]
fn a_hosted_compile_names_the_environment_the_passes_and_what_they_take_down() {
    crate::install_surfaces();
    let requested = [
        SemanticOptimisationPassId::MaterialisableSlot,
        SemanticOptimisationPassId::FrameElision,
        SemanticOptimisationPassId::SemanticOperationSpecialisation,
    ];
    let plan = plan_of(
        SEALED,
        WasmCompileOptions::hosted().with_semantic_optimisations({
            let mut config = SemanticOptimisationConfig::new();
            for pass in requested {
                config.enable(pass);
            }
            config
        }),
    );
    assert_eq!(
        summary(&plan),
        [
            "sealed-program: hosted-environment",
            "pass direct-proc: pass-disabled",
            "pass native-integer: pass-disabled",
            "closed-program: hosted-environment",
            "direct-call: pass-disabled x1",
        ]
    );
}

#[test]
fn a_program_without_a_procedure_call_names_the_missing_call() {
    crate::install_surfaces();
    let plan = plan_of("puts before\n", options(&REQUIRED_PASSES));
    assert_eq!(
        summary(&plan),
        [
            "closed-program: uncovered-statement",
            "direct-call: no-direct-call",
        ]
    );
}
