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

use tcl_registry::source_operation::{
    AuthoredSourceOperationContinuation, SourceOperationObligation,
};
use tcl_registry::{InvocationWord, InvocationWords};
fn select(arguments: &[InvocationWord<'_>]) -> Option<AuthoredSourceOperationContinuation> {
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let dialect = tcl_native_model::InvocationDialect::of_profile(context.commands().profile()?);
    tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
        context.commands().facts(),
        Some(context.context()),
        InvocationWords::structured(InvocationWord::Literal("trace"), arguments)
            .with_dialect(dialect),
        tcl_dialect::model::InvocationRealm::RuleLoader,
    )
    .resolved()?
    .authored_source_operation_continuation(dialect)
}
#[test]
fn source_result_coverage_retains_raw_writes_residual_reads_and_unmet_premises() {
    use InvocationWord::{Dynamic, Expanded, Literal};
    crate::install_surfaces();
    let operation = select(&[
        Literal("add"),
        Literal("variable"),
        Literal("other"),
        Literal("write"),
        Literal("callback"),
    ])
    .unwrap();
    assert!(
        operation
            .effects()
            .accesses()
            .iter()
            .any(|access| access.mode != tcl_registry::EffectAccessMode::Read)
    );
    assert!(
        operation
            .residual()
            .accesses()
            .iter()
            .all(|access| access.mode == tcl_registry::EffectAccessMode::Read)
    );
    assert_ne!(operation.residual().accesses().len(), 0);
    assert_eq!(operation.obligations().len(), 3);
    assert!(
        operation
            .obligations()
            .contains(&SourceOperationObligation::ObserverApplicability)
    );
    assert_eq!(
        operation.words(),
        ["trace", "add", "variable", "other", "write", "callback"]
    );
    for arguments in [
        vec![
            Literal("add"),
            Literal("variable"),
            Dynamic,
            Literal("write"),
            Literal("callback"),
        ],
        vec![
            Literal("add"),
            Literal("variable"),
            Literal("other"),
            Literal("bogus"),
            Literal("callback"),
        ],
        vec![
            Literal("add"),
            Literal("variable"),
            Literal("other"),
            Expanded,
            Literal("callback"),
        ],
        vec![
            Literal("add"),
            Literal("execution"),
            Literal("other"),
            Literal("enter"),
            Literal("callback"),
        ],
        vec![
            Literal("add"),
            Literal("variable"),
            Literal("other"),
            Literal("write"),
        ],
    ] {
        assert!(select(&arguments).is_none());
    }
}

#[test]
fn source_coverage_never_drops_extra_effects_or_borrows_a_missing_hook() {
    use InvocationWord::Literal;
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let dialect =
        tcl_native_model::InvocationDialect::of_profile(context.commands().profile().unwrap());
    let arguments = [
        Literal("add"),
        Literal("variable"),
        Literal("other"),
        Literal("write"),
        Literal("callback"),
    ];
    let mut selected =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            InvocationWords::structured(Literal("trace"), &arguments).with_dialect(dialect),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .unwrap();
    assert!(
        selected
            .authored_source_operation_continuation(dialect)
            .is_some()
    );
    assert_eq!(
        selected.semantics.body_kind,
        tcl_registry::BodyKind::Structural
    );
    let deferred = selected.semantics.body_execution;
    for body_execution in [
        None,
        Some(tcl_registry::body_execution::BodyExecutionSpec::CallerFrameSequence),
        Some(tcl_registry::body_execution::BodyExecutionSpec::DeferredGlobalScript),
    ] {
        selected.semantics.body_execution = body_execution;
        assert!(
            selected
                .authored_source_operation_continuation(dialect)
                .is_none(),
            "structural bodies require an authored deferred contract"
        );
    }
    selected.semantics.body_execution = deferred;
    let original = selected
        .semantics
        .world_effects
        .subcommand
        .stated()
        .unwrap();
    selected.semantics.world_effects.subcommand =
        tcl_registry::knowledge::Knowledge::Partial(tcl_registry::WorldEffectDescriptor {
            source_resolver: None,
            ..original
        });
    assert!(
        selected
            .authored_source_operation_continuation(dialect)
            .is_none()
    );
    selected.semantics.world_effects.subcommand =
        tcl_registry::knowledge::Knowledge::Partial(tcl_registry::WorldEffectDescriptor {
            static_footprint: tcl_registry::StaticEffectFootprint {
                accesses: &[tcl_registry::StaticEffectAccess::VARIABLE_STORE_WILDCARD],
                callback: tcl_registry::CallbackEffect::NONE,
            },
            ..original
        });
    assert!(
        selected
            .authored_source_operation_continuation(dialect)
            .is_none(),
        "an extra static write is not covered by the resolver's result contract"
    );
    selected.semantics.world_effects.subcommand =
        tcl_registry::knowledge::Knowledge::Partial(original);
    selected.semantics.state_transitions.subcommand =
        Some(tcl_registry::StateTransitionDescriptor::EMPTY);
    assert!(
        selected
            .authored_source_operation_continuation(dialect)
            .is_none(),
        "the actual selected transition chain must reproduce the audited result facts"
    );
}
