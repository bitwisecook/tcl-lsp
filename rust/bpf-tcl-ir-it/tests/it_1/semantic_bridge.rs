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

use bpf_tcl_ir::semantic_bridge::{
    EbpfExecutableShapeDecline, EbpfInvocationDeclineReason, EbpfRegionDecline,
    EbpfRegionEligibility, EbpfSemanticBridge,
};
use tcl_compiler::semantic_analysis::SemanticAnalysisBundle;
use tcl_lowering::lowering::lower_to_ir;
use tcl_registry::CommandRegistry;
use tcl_registry::model::ingress::static_context_for;
use tcl_registry::model::semantic::SemanticContext;

fn bpf_registry() -> &'static CommandRegistry {
    static_context_for("bpf").commands()
}

fn bundle_for(source: &str, registry: &CommandRegistry) -> SemanticAnalysisBundle {
    let module = lower_to_ir(source, registry.facts());
    SemanticAnalysisBundle::build(
        registry.facts(),
        Some(SemanticContext::for_environment("bpf")),
        &module.top_level,
        tcl_compiler::dispatch_proof::DispatchEntryAssumption::PristineRegistryWorld,
    )
}

#[test]
fn selected_bpf_descriptor_cannot_borrow_a_written_root_fallback() {
    crate::install_surfaces();
    let registry = bpf_registry();
    let mut separately_selected = registry.get_exact("drop").unwrap().clone();
    separately_selected.name = "::drop";
    let key = separately_selected.descriptor_key();
    assert_eq!(key.label(), "::drop");
    assert!(registry.bpf_op("::drop").is_some());
    assert!(registry.bpf_op_for_descriptor(key).is_none());
    assert!(
        registry
            .bpf_op_for_descriptor(registry.get_exact("drop").unwrap().descriptor_key())
            .is_some()
    );
}

#[test]
fn bpf_descriptor_alone_never_seals_a_generic_tcl_invocation() {
    crate::install_surfaces();
    let registry = bpf_registry();
    let bundle = bundle_for("setint result {1}", registry);
    let EbpfRegionEligibility::Declined(EbpfRegionDecline::Invocations(declines)) =
        EbpfSemanticBridge::new().assess(registry, &bundle)
    else {
        panic!("a BPF descriptor alone must not certify direct eBPF");
    };
    assert_eq!(declines.len(), 1);
    assert_eq!(declines[0].canonical_command.as_deref(), Some("setint"));
    assert!(matches!(
        &declines[0].reason,
        EbpfInvocationDeclineReason::Semantic(_)
    ));
}

#[test]
fn semantic_audit_requires_the_actual_registry_store() {
    crate::install_surfaces();
    let registry = bpf_registry();
    let bundle = bundle_for("setint result {1}", registry);
    let bridge = EbpfSemanticBridge::new();
    let original = bridge.assess(registry, &bundle);
    assert!(bundle.matches_registry(registry.facts()));
    assert!(matches!(
        &original,
        EbpfRegionEligibility::Declined(EbpfRegionDecline::Invocations(_))
    ));

    let mut foreign = registry.project_for_profile(registry.profile().unwrap());
    let mut replacement = registry.get_exact("setint").unwrap().clone();
    replacement.bpf_op = registry.get_exact("drop").unwrap().bpf_op;
    foreign.insert(replacement);
    assert_eq!(foreign.profile(), registry.profile());
    let descriptor = registry.get_exact("setint").unwrap().descriptor_key();
    assert_ne!(
        foreign.bpf_op_for_descriptor(descriptor),
        registry.bpf_op_for_descriptor(descriptor)
    );
    assert!(!bundle.matches_registry(foreign.facts()));
    assert_eq!(
        bridge.assess(&foreign, &bundle),
        EbpfRegionEligibility::Declined(EbpfRegionDecline::RegistryUnavailable)
    );
    assert_eq!(bridge.assess(registry, &bundle), original);
}

#[test]
fn non_bpf_lowered_statement_retains_a_typed_shape_decline() {
    crate::install_surfaces();
    let registry = bpf_registry();
    let bundle = bundle_for("set result 1", registry);
    let EbpfRegionEligibility::Declined(EbpfRegionDecline::ExecutableShape(declines)) =
        EbpfSemanticBridge::new().assess(registry, &bundle)
    else {
        panic!("ordinary lowered Tcl must retain its typed executable-shape decline");
    };
    assert!(matches!(
        declines.as_slice(),
        [
            EbpfExecutableShapeDecline::NonInvocationInstruction { .. },
            EbpfExecutableShapeDecline::NoAuditedInvocations,
        ]
    ));
}
