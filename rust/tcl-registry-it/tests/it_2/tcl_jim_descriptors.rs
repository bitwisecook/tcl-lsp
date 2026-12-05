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

use tcl_dialect::model::{Family, SurfaceQuery};
use tcl_registry::CommandRegistry;

fn jim_spec(name: &str) -> &'static tcl_registry::CommandSpec {
    let installed = tcl_registry::installed();
    ["jim-rust-pre", "jim-rust"]
        .into_iter()
        .flat_map(|id| installed.specs_of(id).iter().copied())
        .find(|spec| spec.name == name)
        .expect("installed Jim descriptor")
}

#[test]
fn jim_scripted_ensemble_metadata_requires_exact_words_and_separate_helper_binding() {
    super::install_surfaces();
    // naming.namespace.jim-original-scripted-ensemble-publication-with-rooted-result
    // docs/design/analysis/name-resolution-proofs/namespace-jim-original-scripted-ensemble-publication-with-rooted-result.md
    // naming.namespace.jim-original-scripted-helper-availability-and-forwarding
    // docs/design/analysis/name-resolution-proofs/namespace-jim-original-scripted-helper-availability-and-forwarding.md
    // The original returned helper body rejects unsupported operations.
    // These are source-schema assertions, not current helper/Normal proofs.
    let spec = jim_spec("namespace");
    let ensemble = spec.subcommand("ensemble").expect("Jim helper schema");
    let query = Some(SurfaceQuery::core(Family::Jim, "0.84"));
    assert!(ensemble.surface.is_none());
    let context = tcl_registry::model::ingress::static_context_for("jim");
    let current = context
        .context()
        .resolve_spec(context.commands().facts(), "namespace")
        .expect("Jim namespace source card");
    assert!(
        context
            .context()
            .available_subcommands(current)
            .iter()
            .any(|sub| sub.name == "ensemble")
    );
    assert_eq!(
        ensemble
            .available_sub_subcommands(query, None)
            .iter()
            .map(|sub| sub.name)
            .collect::<Vec<_>>(),
        ["create"]
    );
    for invalid in ["cre", "configure", "exists"] {
        assert!(
            ensemble
                .resolve_sub_subcommand_for_dialect(invalid, query)
                .is_none()
        );
    }
    assert_eq!(
        ensemble
            .resolve_sub_subcommand_for_dialect("create", query)
            .map(|sub| sub.name),
        Some("create")
    );
    assert_eq!(
        ensemble
            .options
            .iter()
            .map(|option| option.name)
            .collect::<Vec<_>>(),
        ["-automap"]
    );
    for (word, expected) in [
        ("-automap", Some("-automap")),
        ("-auto", None),
        ("-map", None),
    ] {
        assert_eq!(
            ensemble
                .resolve_option_word(word, query, None, None)
                .unique(),
            expected
        );
    }
    let dialect = tcl_native_model::InvocationDialect::of_profile(
        tcl_registry::model::ingress::resolve_environment("jim").unit_profile(),
    );
    let operands = [
        tcl_registry::InvocationWord::Literal("ensemble"),
        tcl_registry::InvocationWord::Literal("create"),
    ];
    let words = tcl_registry::InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("namespace"),
        &operands,
    )
    .with_dialect(dialect);
    let facts = context
        .commands()
        .resolve_structured_invocation(words, dialect.authoring_query())
        .resolved()
        .unwrap()
        .facts();
    assert!(facts.native_compilation.is_none());
    assert!(!ensemble.prefix_matching.accepts_prefixes());
    assert!(!ensemble.arg_values_accept_prefix);
    assert!(ensemble.native_compilation.is_none());
    assert!(ensemble.successful_handler.is_none());
    assert!(ensemble.analyser_hook.is_none());
    assert!(ensemble.state_transitions.stated().is_none());
    assert!(ensemble.world_effects.is_unknown());
}

#[test]
fn jim_package_registration_has_no_native_compiler_hook() {
    super::install_surfaces();
    let jim = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    assert_eq!(
        jim_spec("package")
            .native_compilation
            .unwrap()
            .compiler_hook_presence(jim),
        Some(false)
    );
}

#[test]
fn package_transition_grammar_is_contextual_and_queries_do_not_mutate() {
    use tcl_native_model::InvocationDialect;
    use tcl_registry::model::binding::PackageTransition;
    use tcl_registry::{InvocationWords, StateTransition, TransitionSubject};
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    for release in tcl_dialect::TclVersion::ALL {
        let require = registry
            .resolve_structured_invocation(
                InvocationWords::literals("package", &["require", "p", "1", "2"])
                    .with_dialect(InvocationDialect::for_version(release)),
                Some(SurfaceQuery::core(Family::Tcl, release.version_string())),
            )
            .resolved()
            .expect("package require resolves")
            .facts();
        let loads = require
            .state_transitions
            .declared()
            .expect("declared package transitions")
            .facts()
            .iter()
            .map(|fact| &fact.transition)
            .any(|transition| {
                matches!(
                    transition,
                    StateTransition::Package(PackageTransition::Require { .. })
                )
            });
        assert_eq!(loads, release >= tcl_dialect::TclVersion::V8_5);
    }
    for words in [
        &["provide", "p"][..],
        &["ifneeded", "p", "1"][..],
        &["unknown"][..],
    ] {
        let facts = registry
            .resolve_invocation("package", words, None)
            .expect("query resolves")
            .facts();
        assert_eq!(
            facts
                .state_transitions
                .declared()
                .expect("declared package transitions")
                .facts()
                .len(),
            0
        );
    }
    let facts = registry
        .resolve_invocation("package", &["ifneeded", "p", "1", "set ::loaded 1"], None)
        .expect("registration resolves")
        .facts();
    assert!(facts.state_transitions.declared().expect("declared package transitions").facts().iter().map(|fact| &fact.transition).any(|transition| matches!(transition, StateTransition::Package(PackageTransition::Ifneeded { script: Some(TransitionSubject::LocatedLiteral { value: script, .. }), .. }) if script == "set ::loaded 1")));
    let jim = Box::leak(Box::new(tcl_dialect::DialectProfile::projected_from_point(
        "jim",
        &[],
        "Jim",
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    )));
    let registry = registry.project_for_profile(jim);
    assert!(
        registry
            .get("package")
            .expect("Jim package")
            .subcommand("ifneeded")
            .is_none()
    );
    assert!(
        registry
            .get("package")
            .expect("Jim package")
            .subcommand("require")
            .expect("require")
            .arity
            .accepts(2)
    );
}

#[test]
fn jim_package_inventory_keeps_hidden_list_and_excludes_ifneeded() {
    super::install_surfaces();
    // naming.package.jim-source-operation-table
    // docs/design/analysis/name-resolution-proofs/package-jim-source-operation-table.md
    // naming.package.jim-hidden-list
    // docs/design/analysis/name-resolution-proofs/package-jim-hidden-list.md
    // naming.package.ifneeded-native-entry-frame
    // docs/design/analysis/name-resolution-proofs/package-ifneeded-native-entry-frame.md
    // Authored catalogue coverage; this does not execute the native provider.
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    let registry = CommandRegistry::build_default();
    let package = registry
        .get_for_surface("package", dialect.authoring_query())
        .expect("genuine Jim package catalogue");
    let names = package
        .subcommands
        .iter()
        .map(|operation| operation.name)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        names,
        std::collections::BTreeSet::from(["forget", "provide", "require", "list", "names"])
    );
    assert!(package.subcommand("ifneeded").is_none());
    for name in ["list", "names"] {
        let operation = package.subcommand(name).expect("supported operation");
        assert!(operation.arity.accepts(0));
        assert!(!operation.arity.accepts(1));
        assert_eq!(operation.return_type, Some(tcl_registry::TclType::List));
        assert_eq!(operation.arg_roles.len(), 0);
        assert!(operation.body_execution.is_none());
    }
}
