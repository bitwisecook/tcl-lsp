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

//! Effective registry semantics over installed surfaces.

use std::{collections::BTreeSet, sync::Arc};
use tcl_registry::{
    CommandSpec, Traits,
    registry::{CommandRegistry, EffectiveCommandSemantics},
};

#[test]
fn authored_source_model_roster_keeps_context_separate_from_native_release_evidence() {
    super::install_surfaces();
    // naming.source.logical-procedure-definition-model
    // docs/design/analysis/name-resolution-proofs/logical-procedure-definition-model.md
    let driver =
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
    let older =
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry();
    let older = older.with_command_store(driver.commands().snapshot().shared_registry());
    for (context, lmap) in [(&*driver, true), (&older, false)] {
        let model = context.commands().authored_source_semantics_in_context(
            context.context(),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        );
        assert!(model.binding_names().contains("::proc"));
        assert_eq!(model.binding_names().contains("::lmap"), lmap);
        assert!(!model.binding_names().contains("::tcltest::test"));
        assert!(!model.binding_names().contains("::tcl::string::equal"));
    }
    let mut required = driver.context().clone();
    required.require_package("tcltest", None);
    let required_model = driver.commands().authored_source_semantics_in_context(
        &required,
        tcl_dialect::model::InvocationRealm::RuleLoader,
    );
    assert!(required_model.binding_names().contains("::tcltest::test"));
    let native = driver.commands().effective_semantics_for_dialect(
        tcl_native_model::InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
            tcl_dialect::model::Release::JIM_0_79,
        )),
    );
    assert!(
        native.binding_names().is_empty(),
        "a source model cannot fill an unaudited Native roster"
    );
}

#[test]
fn jim_stock_admission_compares_exact_descriptor_components() {
    use tcl_dialect::model::{BuildProfileId, DialectPoint, Release};
    use tcl_native_model::InvocationDialect;

    super::install_surfaces();
    let dialect = InvocationDialect::of_point(DialectPoint::canonical(Release::JIM_0_84));
    for name in [
        "namespace::",
        "::::namespace",
        "json:::decode",
        "::json::::decode",
        "::missing-jim-command",
        "errorinfo",
        ":::",
        "::",
        ":",
        "",
    ] {
        assert_eq!(
            CommandRegistry::native_stock_registration_admission(dialect, name),
            Some(false),
            "{name}"
        );
    }
    let mut registry = CommandRegistry::build_default();
    for name in ["namespace::", "::::namespace", "json:::decode"] {
        registry.insert(CommandSpec {
            name,
            ..CommandSpec::DEFAULT
        });
    }
    let model = registry.effective_semantics_for_dialect(dialect);
    for name in ["namespace::", "::::namespace", "json:::decode"] {
        assert!(model.command(name).is_none(), "{name}");
    }
    assert!(model.command("namespace").is_some());
    let stock_registry = CommandRegistry::from_surfaces(&[]);
    let stock = stock_registry.effective_semantics_for_dialect(dialect);
    let names = stock.binding_names();
    assert_eq!(names.len(), 149);
    for name in [
        "::*",
        "::errorInfo",
        "::glob.explode",
        "::json::decode",
        "::namespace",
    ] {
        assert!(names.contains(name), "{name}");
    }
    for rooted in names {
        assert!(model.binding_names().contains(rooted), "{rooted}");
        let bare = rooted.strip_prefix("::").unwrap();
        for name in [rooted.as_str(), bare] {
            assert_eq!(
                CommandRegistry::native_stock_registration_admission(dialect, name),
                Some(true),
                "{name}"
            );
        }
    }
    for point in [
        DialectPoint::canonical(Release::JIM_0_79),
        DialectPoint::new(Release::JIM_0_84, BuildProfileId::JimFull),
        DialectPoint::new(Release::JIM_0_84, BuildProfileId::JimMinimal),
        DialectPoint::new(Release::JIM_0_84, BuildProfileId::Unknown),
    ] {
        let unaudited = InvocationDialect::of_point(point);
        assert_eq!(
            CommandRegistry::native_stock_registration_admission(unaudited, "namespace"),
            None,
            "{point:?}"
        );
        assert!(
            stock_registry
                .effective_semantics_for_dialect(unaudited)
                .binding_names()
                .is_empty(),
            "{point:?}"
        );
    }
}

#[test]
fn fresh_dialect_bindings_follow_availability_and_package_provenance() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    for release in tcl_dialect::TclVersion::ALL {
        let semantics = registry.effective_semantics_for_dialect(
            tcl_native_model::InvocationDialect::for_version(release),
        );
        assert!(semantics.binding_names().contains("::set"));
        assert_eq!(
            semantics.binding_names().contains("::dict"),
            release >= tcl_dialect::TclVersion::V8_5
        );
        assert!(!semantics.binding_names().contains("::tcltest::test"));
    }
    let modern =
        registry.effective_semantics_for_dialect(tcl_native_model::InvocationDialect::of_point(
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
        ));
    assert!(modern.binding_names().contains("::alias"));
    assert!(!modern.binding_names().contains("::trace"));
    let older =
        registry.effective_semantics_for_dialect(tcl_native_model::InvocationDialect::of_point(
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
        ));
    assert!(
        older.binding_names().is_empty(),
        "an unmeasured build cannot inherit current Jim presence"
    );
}

#[test]
fn receiver_vocabulary_does_not_allocate_global_dispatchers() {
    super::install_surfaces();
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = owner.commands();
    let dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
    let semantics = registry.effective_semantics_for_dialect(dialect);
    assert!(!semantics.binding_names().contains("::my"));
    assert!(!semantics.binding_names().contains("::self"));
    assert!(semantics.binding_names().contains("::oo::Helpers::self"));
}

fn assert_effective_semantics_match_uncached_queries(registry: &CommandRegistry) {
    let index = registry.effective_semantics();
    let mut expected_bindings: BTreeSet<String> = registry
        .command_names()
        .map(tcl_registry::rooted_command_descriptor_label)
        .collect();
    // Authored private implementation slots are bindings even when they
    // have no public command catalogue row.
    if let Some(grammar) = registry.default_construction_grammar("oo::class") {
        for member in grammar.members {
            for receiver in [
                tcl_registry::definer::DefinitionReceiver::Instance,
                tcl_registry::definer::DefinitionReceiver::Class,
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
            .and_then(tcl_registry::native_tcloo_bootstrap::NativeClassFactoryRecipe::support)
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
        .map(tcl_registry::rooted_command_descriptor_label)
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
fn effective_semantics_cache_matches_default_and_exact_release_queries() {
    super::install_surfaces();
    assert_effective_semantics_match_uncached_queries(&CommandRegistry::build_default());
    for dialect in ["tcl8.4", "tcl9.0"] {
        assert_effective_semantics_match_uncached_queries(
            tcl_registry::model::ingress::static_context_for(dialect).commands(),
        );
    }
}

#[test]
fn effective_semantics_cache_is_reused_and_invalidated_by_overlay() {
    super::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    let before = registry.effective_semantics();
    assert!(Arc::ptr_eq(&before, &registry.effective_semantics()));

    // `insert` is the same authored-overlay seam used by the SpecTcl
    // installer after it has specialised a pack command.
    let mut overlay = registry.get("puts").expect("puts spec").clone();
    overlay.traits |= Traits::UNRESOLVED_COMMAND_HANDLER | Traits::CATCHABLE_THROW;
    registry.insert(overlay);

    let after = registry.effective_semantics();
    assert!(!Arc::ptr_eq(&before, &after));
    assert!(after.unresolved_command_handlers().contains("::puts"));
    assert!(
        after
            .command("puts")
            .is_some_and(|facts| facts.has_traits(Traits::CATCHABLE_THROW))
    );
    assert_effective_semantics_match_uncached_queries(&registry);
}
