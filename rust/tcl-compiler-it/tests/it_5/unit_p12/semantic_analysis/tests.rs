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

//! Moved from `tcl-compiler/src/semantic_analysis.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_analysis::dispatch_proof::DispatchEntryAssumption;
use tcl_analysis::semantic_analysis::*;
use tcl_binding::registry_invocation::InvocationMetadataContext;
use tcl_lowering::lowering::lower_to_ir;
use tcl_model::semantic_optimisation::SemanticOptimisationConfig;
use tcl_model::semantic_optimisation::SemanticOptimisationPassId;
use tcl_native_plan::mixed_region_plan::InvocationSelection;
use tcl_native_plan::mixed_region_plan::MixedPlans;
use tcl_native_plan::mixed_region_plan::RegionPlan;
use tcl_registry::CommandRegistry;
use tcl_registry::model::semantic::SemanticContext;
use tcl_source::words::NodeId;

#[test]
fn supplied_semantic_bundle_retains_owner_and_keeps_missing_context_unavailable() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    use std::sync::Arc;
    crate::install_surfaces();
    let generation = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let actual = Arc::new(generation.with_command_store(Arc::clone(generation.commands())));
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::clone(&actual),
        tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
    );
    let module = lower_to_ir("puts VALUE", actual.commands().facts());
    let context = InvocationMetadataContext::for_analysis_input(actual.commands().facts(), &input);
    let bundle = SemanticAnalysisBundle::build_for_interactive_analysis_with_metadata_context(
        actual.commands().facts(),
        context,
        &module.top_level,
        DispatchEntryAssumption::UnknownWorld,
    );
    assert!(bundle.context().is_none());
    assert!(bundle.matches_registry(actual.commands().facts()));
    assert!(std::ptr::eq(
        bundle.metadata_context().unwrap(),
        actual.context()
    ));
    assert!(matches!(
        bundle.executable(),
        ExecutableAnalysisAvailability::WorldStateNotRequired { .. }
    ));
    assert_eq!(
        bundle.dispatch_entry_assumption(),
        DispatchEntryAssumption::UnknownWorld
    );
    drop(input);
    assert!(std::ptr::eq(
        bundle.metadata_context().unwrap(),
        actual.context()
    ));
    let foreign = tcl_registry::model::ingress::static_context_for("tcl9.1");
    for context in [None, Some(InvocationMetadataContext::from(foreign))] {
        let bundle = SemanticAnalysisBundle::build_for_interactive_analysis_with_metadata_context(
            actual.commands().facts(),
            context,
            &module.top_level,
            DispatchEntryAssumption::PristineRegistryWorld,
        );
        assert_eq!(
            bundle.executable(),
            &ExecutableAnalysisAvailability::ContextUnavailable
        );
        assert!(bundle.metadata_context().is_none());
        assert!(!bundle.matches_registry(actual.commands().facts()));
        assert!(bundle.executable().invocations().next().is_none());
    }
}

#[test]
fn absent_source_keeps_valid_supplied_metadata_without_invocation_facts() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let actual =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&actual),
        tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
    );
    let context = InvocationMetadataContext::for_analysis_input(actual.commands().facts(), &input);
    let bundle = SemanticAnalysisBundle::unavailable_with_metadata_context(
        actual.commands().facts(),
        context,
    );
    assert!(matches!(
        bundle.executable(),
        ExecutableAnalysisAvailability::SourceUnavailable
    ));
    assert!(std::ptr::eq(
        bundle.metadata_context().unwrap(),
        actual.context()
    ));
    assert!(bundle.context().is_none());
    assert!(bundle.matches_registry(actual.commands().facts()));
    assert_eq!(
        bundle.dispatch_entry_assumption(),
        DispatchEntryAssumption::UnknownWorld
    );
    assert!(bundle.executable().invocations().next().is_none());
    assert!(bundle.executable().world_state_ssa().is_none());
    let foreign = tcl_registry::model::ingress::static_context_for("tcl9.1");
    for context in [None, Some(foreign.into())] {
        let bundle = SemanticAnalysisBundle::unavailable_with_metadata_context(
            actual.commands().facts(),
            context,
        );
        assert!(matches!(
            bundle.executable(),
            ExecutableAnalysisAvailability::ContextUnavailable
        ));
        assert!(bundle.metadata_context().is_none());
        assert!(!bundle.matches_registry(actual.commands().facts()));
    }
}

#[test]
fn evaluated_wrapper_metadata_is_not_an_ordinary_invocation() {
    crate::install_surfaces();
    let availability = ExecutableAnalysisAvailability::WorldStateNotRequired {
        function: tcl_analysis::executable_ir::evaluated_region_test_fixture(),
    };
    assert_eq!(availability.evaluated_regions().count(), 1);
    assert!(availability.invocations().all(|invoke| invoke.original_words.first().is_none_or(|word| !matches!(word, tcl_source::words::WordExpr::Literal { text, .. } if text == "tcltest::test"))));
    assert!(
        availability
            .effect_inputs()
            .any(|effect| effect == InvocationEffectInput::ConservativeUnknown)
    );
}

#[test]
fn guarded_intrinsics_keep_explicit_standalone_and_supplied_protocols() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Metadata-selection control; no Native command or execution receipt is issued.
    use std::sync::Arc;
    crate::install_surfaces();
    let registry = Arc::new(CommandRegistry::build_default());
    let module = lower_to_ir("string length value", registry.facts());
    let node = NodeId::from_path(vec![0]);
    let config = SemanticOptimisationConfig::new()
        .with_enabled(SemanticOptimisationPassId::GuardedIntrinsic);
    for (name, version) in [
        ("tcl8.6", tcl_dialect::TclVersion::V8_6),
        ("tcl9.0", tcl_dialect::TclVersion::V9_0),
    ] {
        let explicit = SemanticContext::for_environment(name);
        let standalone = SemanticAnalysisBundle::build(
            registry.facts(),
            Some(explicit),
            &module.top_level,
            DispatchEntryAssumption::PristineRegistryWorld,
        );
        assert_eq!(standalone.context(), Some(explicit));
        assert!(std::ptr::eq(
            standalone.metadata_context().unwrap(),
            explicit.context(),
        ));
        let actual = tcl_registry::model::ingress::static_context_for(name)
            .with_command_store(Arc::clone(&registry));
        let supplied = SemanticAnalysisBundle::build_with_metadata_context(
            registry.facts(),
            Some(InvocationMetadataContext::from(&actual)),
            &module.top_level,
            DispatchEntryAssumption::PristineRegistryWorld,
        );
        assert!(supplied.context().is_none());
        assert_eq!(supplied.metadata_context(), Some(actual.context()));
        for bundle in [standalone, supplied] {
            let plan = bundle.mixed_plan_with_optimisations(config);
            let RegionPlan::Invocation(region) = plan.plan().unwrap().region(&node).unwrap() else {
                panic!("original invocation");
            };
            let InvocationSelection::GuardedIntrinsic(evidence) = region.selection() else {
                panic!("selected guarded intrinsic");
            };
            assert_eq!(evidence.runtime_version(), version);
        }
    }
    let missing = SemanticAnalysisBundle::build_with_metadata_context(
        registry.facts(),
        None,
        &module.top_level,
        DispatchEntryAssumption::PristineRegistryWorld,
    );
    assert!(missing.context().is_none());
    assert!(missing.metadata_context().is_none());
    assert!(
        missing
            .mixed_plan_with_optimisations(config)
            .plan()
            .is_none()
    );
}

#[test]
fn guarded_intrinsic_selection_requires_explicit_enablement() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let module = lower_to_ir("string length value", registry.facts());
    let bundle = SemanticAnalysisBundle::build(
        registry.facts(),
        Some(SemanticContext::for_environment("tcl9.0")),
        &module.top_level,
        DispatchEntryAssumption::PristineRegistryWorld,
    );
    let node = NodeId::from_path(vec![0]);

    let off = bundle.mixed_plan_with_optimisations(SemanticOptimisationConfig::default());
    let RegionPlan::Invocation(off) = off.plan().unwrap().region(&node).unwrap() else {
        panic!("expected invocation");
    };
    assert_eq!(off.selection(), &InvocationSelection::GenericPrebuiltArgv);

    let on = bundle.mixed_plan_with_optimisations(
        SemanticOptimisationConfig::new()
            .with_enabled(SemanticOptimisationPassId::GuardedIntrinsic),
    );
    let RegionPlan::Invocation(on) = on.plan().unwrap().region(&node).unwrap() else {
        panic!("expected invocation");
    };
    assert!(matches!(
        on.selection(),
        InvocationSelection::GuardedIntrinsic(_)
    ));
    let InvocationSelection::GuardedIntrinsic(tcl9) = on.selection() else {
        unreachable!();
    };
    assert_eq!(tcl9.runtime_version(), tcl_dialect::TclVersion::V9_0);

    let tcl8_bundle = SemanticAnalysisBundle::build(
        registry.facts(),
        Some(SemanticContext::for_environment("tcl8.6")),
        &module.top_level,
        DispatchEntryAssumption::PristineRegistryWorld,
    );
    let tcl8 = tcl8_bundle.mixed_plan_with_optimisations(
        SemanticOptimisationConfig::new()
            .with_enabled(SemanticOptimisationPassId::GuardedIntrinsic),
    );
    let RegionPlan::Invocation(tcl8) = tcl8.plan().unwrap().region(&node).unwrap() else {
        panic!("expected invocation");
    };
    let InvocationSelection::GuardedIntrinsic(tcl8) = tcl8.selection() else {
        panic!("expected guarded intrinsic");
    };
    assert_eq!(tcl8.runtime_version(), tcl_dialect::TclVersion::V8_6);
    assert_ne!(
        tcl8.guarded_plan().guard().expected_identity(),
        tcl9.guarded_plan().guard().expected_identity(),
    );
}
