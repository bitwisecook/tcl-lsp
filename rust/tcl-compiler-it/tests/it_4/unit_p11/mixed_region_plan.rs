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

//! Moved from `tcl-compiler/src/mixed_region_plan.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::backend_registry::guard_domains_for_intrinsic;
use tcl_compiler::executable_ir::ExecutableFunction;
use tcl_compiler::executable_ir::ExecutableFunctionId;
use tcl_compiler::executable_ir::ExecutableInstruction;
use tcl_compiler::executable_ir::build_linear_executable_ir;
use tcl_compiler::lowering::lower_to_ir;
use tcl_compiler::mixed_region_plan::*;
use tcl_registry::CommandRegistry;
use tcl_registry::IntrinsicId;
use tcl_registry::SemanticOperationId;
use tcl_registry::model::semantic::SemanticContext;
use tcl_runtime_api::guard::GuardIdentity;
use tcl_source::words::NodeId;

fn executable(source: &str, id: usize) -> ExecutableFunction {
    let registry = CommandRegistry::build_default();
    let module = lower_to_ir(source, registry.facts());
    build_linear_executable_ir(
        registry.facts(),
        Some(SemanticContext::for_environment("tcl9.0")),
        ExecutableFunctionId::new(id),
        &module.top_level,
    )
    .expect("fixture must fit executable IR")
}

#[test]
fn builds_multiple_invocation_lowered_and_structured_regions() {
    crate::install_surfaces();
    let function = executable(
        "puts one\nset value 2\nif {$enabled} {puts enabled}\nputs two",
        80,
    );
    let plan = MixedRegionPlan::build(&function).expect("mixed plan");
    let regions: Vec<_> = plan.regions().collect();

    // The `if` is a structured region whose body statement is a region of
    // its own, nested under the region's node.
    assert_eq!(regions.len(), 5);
    assert_eq!(regions[0].0.path(), &[0]);
    assert!(matches!(regions[0].1, RegionPlan::Invocation(_)));
    assert_eq!(regions[1].0.path(), &[1]);
    assert!(matches!(regions[1].1, RegionPlan::Lowered(_)));
    assert_eq!(regions[2].0.path(), &[2]);
    assert!(matches!(regions[2].1, RegionPlan::Structured(_)));
    assert_eq!(regions[3].0.path(), &[2, 0, 0]);
    assert!(matches!(regions[3].1, RegionPlan::Invocation(_)));
    assert_eq!(regions[4].0.path(), &[3]);
    assert!(matches!(regions[4].1, RegionPlan::Invocation(_)));

    for (_, region) in [regions[0], regions[4]] {
        let RegionPlan::Invocation(invocation) = region else {
            unreachable!();
        };
        assert_eq!(
            invocation.selection(),
            &InvocationSelection::GenericPrebuiltArgv
        );
        assert_eq!(invocation.slow_path().completion(), invocation.completion());
        assert!(invocation.candidates().iter().all(|candidate| matches!(
            candidate.decision(),
            GuardedCandidateDecision::Declined(_)
        )));
    }
    plan.validate_against(&function).expect("valid mixed plan");
}

#[test]
fn unresolved_invocation_declines_both_guarded_candidates() {
    crate::install_surfaces();
    let function = executable("$command argument", 81);
    let plan = MixedRegionPlan::build(&function).expect("generic plan");
    let RegionPlan::Invocation(invocation) = plan
        .region(&NodeId::from_path(vec![0]))
        .expect("invocation region")
    else {
        panic!("expected invocation");
    };

    assert!(invocation.candidates().iter().all(|candidate| {
        candidate.decision()
            == &GuardedCandidateDecision::Declined(GuardedCandidateDecline::InvocationUnresolved)
    }));
}

#[test]
fn build_rejects_duplicate_node_keys_across_regions() {
    crate::install_surfaces();
    let mut function = executable("puts one\nputs two", 84);
    let duplicate = NodeId::from_path(vec![0]);
    let second = function
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instructions)
        .filter_map(|instruction| match instruction {
            ExecutableInstruction::Invoke(invoke) => Some(invoke),
            _ => None,
        })
        .nth(1)
        .expect("second invocation");
    second.node = duplicate.clone();

    assert_eq!(
        MixedRegionPlan::build(&function),
        Err(MixedPlanBuildError::DuplicateRegionNode(duplicate))
    );
}

#[test]
fn evaluated_wrapper_declines_whole_mixed_plan_before_phase_selection() {
    crate::install_surfaces();
    let function = tcl_compiler::execution_region::evaluated_region_test_fixture();
    assert_eq!(
        MixedRegionPlan::build(&function),
        Err(MixedPlanBuildError::UnsupportedEvaluatedRegion)
    );
}

/// The guarded plan through its public entry: semantic analysis mints the
/// analysis provenance that guarded selection needs.
fn guarded_plans(source: &str, environment: &str) -> (MixedRegionPlan, MixedRegionPlan) {
    use tcl_compiler::semantic_analysis::SemanticAnalysisBundle;
    use tcl_compiler::semantic_optimisation::{
        SemanticOptimisationConfig, SemanticOptimisationPassId,
    };
    let registry = CommandRegistry::build_default();
    let module = lower_to_ir(source, registry.facts());
    let bundle = SemanticAnalysisBundle::build(
        registry.facts(),
        Some(SemanticContext::for_environment(environment)),
        &module.top_level,
        tcl_compiler::dispatch_proof::DispatchEntryAssumption::PristineRegistryWorld,
    );
    let off = bundle
        .mixed_plan_with_optimisations(SemanticOptimisationConfig::default())
        .plan()
        .expect("baseline plan")
        .clone();
    let on = bundle
        .mixed_plan_with_optimisations(
            SemanticOptimisationConfig::new()
                .with_enabled(SemanticOptimisationPassId::GuardedIntrinsic),
        )
        .plan()
        .expect("guarded plan")
        .clone();
    (off, on)
}

#[test]
fn guarded_boxed_intrinsic_retains_identity_domains_and_exact_slow_path() {
    crate::install_surfaces();
    let (baseline, plan) = guarded_plans("string length value", "tcl9.0");
    let node = NodeId::from_path(vec![0]);
    let RegionPlan::Invocation(off) = baseline.region(&node).expect("invocation") else {
        panic!("expected invocation");
    };
    assert_eq!(off.selection(), &InvocationSelection::GenericPrebuiltArgv);
    assert!(matches!(
        off.candidates()[1].decision(),
        GuardedCandidateDecision::Declined(GuardedCandidateDecline::PassDisabled)
    ));
    let RegionPlan::Invocation(on) = plan.region(&node).expect("invocation") else {
        panic!("expected invocation");
    };
    let InvocationSelection::GuardedIntrinsic(evidence) = on.selection() else {
        panic!("expected guarded intrinsic");
    };
    assert_eq!(
        evidence.guarded_plan().guard().expected_identity(),
        GuardIdentity::registry_intrinsic_with_semantics(
            IntrinsicId::StringLength.stable_id(),
            IntrinsicId::StringLength.guard_semantics_key(tcl_dialect::TclVersion::V9_0),
        )
    );
    assert_eq!(evidence.runtime_version(), tcl_dialect::TclVersion::V9_0);
    assert_eq!(
        evidence.guarded_plan().guard().domains(),
        guard_domains_for_intrinsic(IntrinsicId::StringLength, evidence.dispatch_dependencies())
    );
    assert_eq!(evidence.guarded_plan().slow(), on.slow_path());
    assert_eq!(
        evidence.guarded_plan().fast(),
        &SemanticOperationId::Intrinsic(IntrinsicId::StringLength)
    );
}
