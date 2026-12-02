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

//! Effective semantics: the cache and its invalidation, binding rosters and stock admission.

use super::*;

#[test]
fn snapshot_and_ingress_share_the_lazy_semantic_index() {
    let registry = CommandRegistry::from_surfaces(&[]);
    let snapshot = registry.snapshot();
    assert!(Arc::ptr_eq(
        &registry.effective_semantics(),
        &snapshot.registry().effective_semantics(),
    ));
}

#[test]
fn binding_rosters_preserve_exact_custom_descriptor_components() {
    crate::install(&[]).expect("empty surface set installs");
    let mut registry = CommandRegistry::from_surfaces(&[]);
    let rows = [
        ("NAME_BINDING::", "::NAME_BINDING::"),
        ("NAME_BINDING:::member", "::NAME_BINDING:::member"),
        ("::NAME_BINDING::::member", "::NAME_BINDING::::member"),
        ("::::NAME_BINDING", "::::NAME_BINDING"),
        (":NAME_BINDING", ":::NAME_BINDING"),
    ];
    for (name, _) in rows {
        registry.insert(CommandSpec {
            name,
            traits: Traits::UNRESOLVED_COMMAND_HANDLER,
            ..CommandSpec::DEFAULT
        });
    }
    let union = registry.effective_semantics();
    let context = crate::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let source = registry.authored_source_semantics_in_context(
        context.context(),
        tcl_dialect::model::InvocationRealm::RuleLoader,
    );
    let mut models = vec![union, source];
    models.extend(tcl_dialect::TclVersion::ALL.into_iter().map(|version| {
        registry.effective_semantics_for_dialect(tcl_native_model::InvocationDialect::for_version(
            version,
        ))
    }));
    for model in models {
        for (label, rooted) in rows {
            assert!(model.command(label).is_some(), "{label}");
            assert!(model.binding_names().contains(rooted), "{label}");
            assert!(
                model.unresolved_command_handlers().contains(rooted),
                "{label}"
            );
        }
        for folded in ["::NAME_BINDING", "::NAME_BINDING::member"] {
            assert!(!model.binding_names().contains(folded), "{folded}");
            assert!(
                !model.unresolved_command_handlers().contains(folded),
                "{folded}"
            );
        }
    }
}

fn assert_effective_semantics_match_uncached_queries(registry: &CommandRegistry) {
    let index = registry.effective_semantics();
    let mut expected_bindings: BTreeSet<String> = registry
        .command_names()
        .map(crate::rooted_command_descriptor_label)
        .collect();
    // Authored private implementation slots are bindings even when they
    // have no public command catalogue row.
    if let Some(grammar) = registry.default_construction_grammar("oo::class") {
        for member in grammar.members {
            for receiver in [
                crate::definer::DefinitionReceiver::Instance,
                crate::definer::DefinitionReceiver::Class,
            ] {
                if let Some(lookup) = grammar.definition_member_lookup_for_receiver(
                    member,
                    receiver,
                    registry.own_surface_query(),
                ) {
                    expected_bindings.insert(lookup.implementation);
                }
            }
        }
    }
    if let Some(profile) = registry.profile() {
        expected_bindings.extend(
            registry
                .stock_native_implementation_slots(tcl_native_model::InvocationDialect::of_profile(
                    profile,
                ))
                .into_iter()
                .map(|lookup| lookup.slot.to_owned()),
        );
    }
    if let Some(profile) = registry.profile()
        && let Some(support) = registry
            .native_class_factory_recipe(
                "oo::configurable",
                tcl_native_model::InvocationDialect::of_profile(profile),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            )
            .and_then(crate::native_tcloo_bootstrap::NativeClassFactoryRecipe::support)
    {
        expected_bindings.extend(
            support
                .binding_names()
                .iter()
                .map(|name| (*name).to_owned()),
        );
    }
    let expected_handlers: BTreeSet<String> = registry
        .commands_with_trait(Traits::UNRESOLVED_COMMAND_HANDLER)
        .into_iter()
        .map(crate::rooted_command_descriptor_label)
        .collect();
    assert_eq!(index.binding_names(), &expected_bindings);
    assert_eq!(index.unresolved_command_handlers(), &expected_handlers);

    for name in registry.command_names() {
        let expected = match registry.own_surface_query() {
            Some(query) => registry.get_for_surface(name, Some(query)),
            None => registry.get(name),
        };
        let actual = index.command(name);
        assert_eq!(
            actual.map(EffectiveCommandSemantics::traits),
            expected.map(|spec| spec.traits)
        );
        assert_eq!(
            actual.and_then(EffectiveCommandSemantics::lowering_hook),
            expected.and_then(|spec| spec.lowering_hook),
            "lowering hook mismatch for {name}"
        );
    }
}

#[test]
fn effective_semantics_cache_is_invalidated_by_profile_stamp() {
    let mut registry = CommandRegistry::from_surfaces(&[]);
    let before = registry.effective_semantics();
    let profile = tcl_dialect::DialectProfile::find("tcl8.4").expect("tcl8.4 profile");
    registry.set_profile(profile);

    let after = registry.effective_semantics();
    assert!(!Arc::ptr_eq(&before, &after));
    assert_eq!(after.command("throw"), None);
    assert_effective_semantics_match_uncached_queries(&registry);
}
