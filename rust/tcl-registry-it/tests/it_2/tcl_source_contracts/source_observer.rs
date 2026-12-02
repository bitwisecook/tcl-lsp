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

use tcl_native_model::InvocationDialect;
use tcl_registry::source_observer::{
    ConditionalSourceObserverEnvelope, ConditionalSourceObserverObligation,
};
use tcl_registry::{InvocationWord, InvocationWords};

fn envelope(
    head: &str,
    arguments: &[InvocationWord<'_>],
) -> Option<ConditionalSourceObserverEnvelope> {
    let dialect = InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let resolution =
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            InvocationWords::structured(InvocationWord::Literal(head), arguments)
                .with_dialect(dialect),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        );
    resolution
        .resolved()?
        .conditional_source_observer_envelope(dialect)
}

#[test]
fn implicit_channel_source_envelope_keeps_actual_unknown_effects_and_all_callback_conditions() {
    crate::install_surfaces();
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = InvocationDialect::for_version(version);
        let context =
            tcl_registry::model::ingress::static_context_for(version.dialect_profile_name());
        let arguments = [InvocationWord::Dynamic];
        let resolution =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                InvocationWords::structured(InvocationWord::Literal("puts"), &arguments)
                    .with_dialect(dialect),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let selected = resolution.resolved().unwrap();
        let before = selected.facts();
        let envelope = selected
            .conditional_source_observer_envelope(dialect)
            .unwrap();
        assert!(before.effects.callback().kinds.is_unknown());
        assert!(before.effects.requires_world_barrier());
        assert_eq!(envelope.ordinary_effects(), &before.effects);
        assert!(envelope.source_effects().callback().kinds.is_unknown());
        assert!(envelope.source_effects().requires_world_barrier());
        assert_eq!(selected.facts(), before);
        assert_eq!(
            envelope.obligations(),
            [
                ConditionalSourceObserverObligation::SelectedOperationApplicability,
                ConditionalSourceObserverObligation::NormalContinuation,
                ConditionalSourceObserverObligation::UnresolvedChannelCallbacks,
                ConditionalSourceObserverObligation::LookupWorldAfterCallbacks,
            ]
        );
        let foreign_dialect = if version == tcl_dialect::TclVersion::V8_6 {
            InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0)
        } else {
            InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6)
        };
        assert!(
            selected
                .conditional_source_observer_envelope(foreign_dialect)
                .is_none()
        );
    }
}

#[test]
fn implicit_channel_source_envelope_refuses_other_handlers_channels_options_and_expansions() {
    crate::install_surfaces();
    assert!(envelope("puts", &[InvocationWord::Dynamic]).is_some());
    for arguments in [
        vec![],
        vec![InvocationWord::Expanded],
        vec![InvocationWord::Dynamic, InvocationWord::Dynamic],
        vec![InvocationWord::Literal("stdout"), InvocationWord::Dynamic],
        vec![
            InvocationWord::Literal("-nonewline"),
            InvocationWord::Dynamic,
        ],
    ] {
        assert!(envelope("puts", &arguments).is_none());
    }
    for head in ["unknown", "eval", "uplevel", "mystery", "list"] {
        assert!(envelope(head, &[InvocationWord::Dynamic]).is_none());
    }
    let dialect = InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "unclassified_channel_handler",
        arity: tcl_registry::Arity::exact(1),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let arguments = [InvocationWord::Dynamic];
    let resolution = registry.resolve_structured_invocation(
        InvocationWords::structured(
            InvocationWord::Literal("unclassified_channel_handler"),
            &arguments,
        )
        .with_dialect(dialect),
        dialect.authoring_query(),
    );
    assert!(
        resolution
            .resolved()
            .unwrap()
            .conditional_source_observer_envelope(dialect)
            .is_none(),
        "an unclassified handler supplies no authored channel-write operation"
    );
}

#[test]
fn implicit_channel_source_envelope_refuses_changed_source_operation_without_a_metadata_donor() {
    crate::install_surfaces();
    let dialect = InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let arguments = [InvocationWord::Dynamic];
    let selected = context.commands().resolve_structured_invocation(
        InvocationWords::structured(InvocationWord::Literal("puts"), &arguments)
            .with_dialect(dialect),
        dialect.authoring_query(),
    );
    let mut changed = selected
        .resolved()
        .unwrap()
        .authored_source_descriptors()
        .command
        .clone();
    changed.semantic_operation = None;
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(changed);
    let resolution = registry.resolve_structured_invocation(
        InvocationWords::structured(InvocationWord::Literal("puts"), &arguments)
            .with_dialect(dialect),
        dialect.authoring_query(),
    );
    let selected = resolution.resolved().unwrap();
    assert!(
        selected
            .authored_source_descriptors()
            .command
            .semantic_operation
            .is_none()
    );
    assert!(
        selected
            .conditional_source_observer_envelope(dialect)
            .is_none()
    );
    assert!(selected.facts().effects.callback().kinds.is_unknown());
}
