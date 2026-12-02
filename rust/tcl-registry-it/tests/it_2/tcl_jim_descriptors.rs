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

use tcl_dialect::model::{Family, SpecProvider, SurfaceQuery};

fn jim_spec(name: &str) -> &'static tcl_registry::CommandSpec {
    tcl_registry::installed()
        .surfaces()
        .iter()
        .flat_map(|surface| surface.specs())
        .copied()
        .find(|spec| {
            spec.name == name
                && spec.surface.is_some_and(|rows| {
                    rows.iter()
                        .any(|row| row.provider == SpecProvider::Core(Family::Jim))
                })
        })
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
        .resolve_spec(context.commands(), "namespace")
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
