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

//! Registry shapes and advisory assistance: frozen values, unanimous words and declared roles.

use super::*;

#[test]
fn unanimous_advisory_words_keep_all_lookup_residuals() {
    let tokens = last_source_tokens("set target VALUE");
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let original = registry_invocation_assistance(registry, Some(test_context()), &tokens)
        .expect("stock command has advisory candidates");
    let first = original
        .candidates
        .first()
        .expect("stock candidate")
        .clone();
    let mut assistance = RegistryInvocationAssistance {
        candidates: vec![first.clone(), first.clone()],
        unknown_residual: false,
        may_be_absent: false,
    };
    let view = assistance
        .unanimous_command_words()
        .expect("unanimous words");
    assert_eq!(view.command(), first.command);
    assert_eq!(view.effective(), &first.effective);
    // Role agreement is a separate purpose and cannot be borrowed here.
    assistance.candidates[1].roles.clear();
    assistance.candidates[1].roles_complete = false;
    assert!(assistance.unanimous_command_words().is_some());
    for (unknown_residual, may_be_absent) in [(true, false), (false, true), (true, true)] {
        assistance.unknown_residual = unknown_residual;
        assistance.may_be_absent = may_be_absent;
        assert!(assistance.unanimous_command_words().is_none());
    }
    assistance.unknown_residual = false;
    assistance.may_be_absent = false;
    assistance.candidates.clear();
    assert!(assistance.unanimous_command_words().is_none());
    for malformed in [
        EffectiveCommandWords {
            words: Vec::new(),
            ..first.effective.clone()
        },
        EffectiveCommandWords {
            origins: Vec::new(),
            ..first.effective.clone()
        },
        EffectiveCommandWords {
            origins: vec![InvocationWordOrigin::BindingPrefix(0); first.effective.words.len()],
            binding_prefix: Vec::new(),
            ..first.effective.clone()
        },
    ] {
        assistance.candidates.push(RegistryInvocationShape {
            effective: malformed,
            ..first.clone()
        });
        assert!(assistance.unanimous_command_words().is_none());
        assistance.candidates.clear();
    }
}

fn advisory_metadata_tokens(source: &str, registry: &CommandRegistry) -> CommandTokens {
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let bindings = crate::command_binding::SourceCommandBindings::analyse(source, config, registry);
    let command = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config)
        .pop()
        .unwrap();
    CommandTokens::from_segmented(&tcl_lexer::SourceMap::new(source), config, &command)
        .with_source_binding(
            bindings.invocation_at_source("unused-reporting-head", command.span.start()),
        )
}

#[test]
fn advisory_value_metadata_shares_supplied_availability_and_store_refusal() {
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Registry May candidates only; no actual assignment or returned object.
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut registry = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    for name in ["set", "return"] {
        let mut descriptor = registry.get(name).unwrap().clone();
        descriptor.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
        registry.insert(descriptor);
    }
    let generation = baseline.with_command_store(std::sync::Arc::new(registry));
    let older = tcl_registry::model::ingress::static_context_for("tcl8.4")
        .with_command_store(std::sync::Arc::clone(generation.commands()));
    let registry = generation.commands();
    assert!(std::sync::Arc::ptr_eq(older.commands(), registry));
    let mut assignment = advisory_metadata_tokens("set target VALUE", registry);
    let mut returning = advisory_metadata_tokens("return VALUE", registry);
    let current = advisory_value_assignments_in_context(&generation, &assignment);
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].name, "target");
    assert_eq!(current[0].value, assignment.words()[2]);
    assert_eq!(
        advisory_return_values_in_context(&generation, &returning),
        vec![returning.words()[1].clone()]
    );
    assert_eq!(
        advisory_value_assignments_in_context(&older, &assignment),
        [] as [crate::registry_invocation::AdvisoryValueAssignment; 0]
    );
    assert_eq!(
        advisory_return_values_in_context(&older, &returning),
        [] as [tcl_source::words::WordExpr; 0]
    );
    let foreign = tcl_registry::model::ingress::static_context_for("tcl9.1");
    assert_eq!(
        advisory_value_assignments_with_metadata_context(
            registry,
            Some(foreign.into()),
            &assignment
        ),
        [] as [crate::registry_invocation::AdvisoryValueAssignment; 0]
    );
    assert_eq!(
        advisory_return_values_with_metadata_context(registry, Some(foreign.into()), &returning),
        [] as [tcl_source::words::WordExpr; 0]
    );
    assignment.source_binding = None;
    returning.source_binding = None;
    assert_eq!(
        advisory_value_assignments_in_context(&generation, &assignment),
        [] as [crate::registry_invocation::AdvisoryValueAssignment; 0]
    );
    assert_eq!(
        advisory_return_values_in_context(&generation, &returning),
        [] as [tcl_source::words::WordExpr; 0]
    );
}
