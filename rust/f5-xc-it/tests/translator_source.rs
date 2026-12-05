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

//! The translator's original-source ownership, through `translate_irule`,
//! `translate_irule_with_registry` and `translate_irule_for_document`: which
//! commands and getters it recognises, and how a registry the caller supplies
//! changes the answer.

use std::sync::Arc;

use f5_xc::model::{XCOriginPool, XCRoute};
use f5_xc::{translate_irule, translate_irule_for_document, translate_irule_with_registry};
use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;

/// Installs the shipped command surfaces; every test calls it before its
/// first registry read.
fn install_surfaces() {
    tcl_catalogue::install().expect("the shipped surface set installs");
}

fn irules_registry() -> &'static CommandRegistry {
    tcl_registry::model::ingress::static_context_for_profile(tcl_dialect::DialectProfile::irules())
        .commands()
}

/// An iRules document's retained unit and analysis under `registry`, as an
/// editor holds them.
#[allow(clippy::arc_with_non_send_sync)] // the analyser's unit override takes an `Arc`
fn document(source: &str, registry: &CommandRegistry) -> (Arc<CompilationUnit>, AnalysisResult) {
    let environment = tcl_registry::model::resolve_environment("f5-irules");
    let config = tcl_lexer::LexerConfig::from_grammar(environment.grammar());
    let availability = Arc::new(
        environment
            .default_context_registry()
            .with_command_store(registry.snapshot().shared_registry()),
    );
    let input = ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        availability,
        config,
    );
    let mut analyser = Analyser::new().with_resolved_input(input);
    let input = analyser
        .prepare_analysis_input("f5-irules")
        .expect("explicit registry context is available");
    let unit = Arc::new(CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: registry.facts(),
            defer_top_level: false,
            config,
            dialect: Some(environment.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    ));
    analyser.set_cu_override(Arc::clone(&unit));
    let analysis = analyser.analyse(source, "f5-irules");
    (unit, analysis)
}

/// The shipped iRules registry with `name`'s `xc_translatable` flag replaced.
fn with_flag(name: &'static str, flag: Option<bool>) -> CommandRegistry {
    let mut registry = irules_registry().project_for_profile(tcl_dialect::DialectProfile::irules());
    registry.insert(tcl_registry::CommandSpec {
        name,
        xc_translatable: flag,
        ..irules_registry().get(name).unwrap().clone()
    });
    registry
}

#[test]
fn translated_actions_use_original_source_owners_and_decline_shadowed_heads() {
    install_surfaces();
    let available = translate_irule("when HTTP_REQUEST {pool real_pool}");
    assert!(
        available
            .origin_pools
            .iter()
            .any(|pool| pool.name == "real_pool")
    );
    let shadowed = translate_irule("proc pool args {return}; when HTTP_REQUEST {pool fake_pool}");
    assert!(
        !shadowed
            .origin_pools
            .iter()
            .any(|pool| pool.name == "fake_pool")
    );
    let dynamic = translate_irule("when HTTP_REQUEST {pool $selected_pool}");
    assert_eq!(dynamic.origin_pools, [] as [XCOriginPool; 0]);
    let quoted = translate_irule("when HTTP_REQUEST {{pool} {literal pool}}");
    assert!(
        quoted
            .origin_pools
            .iter()
            .any(|pool| pool.name == "literal pool")
    );
}

#[test]
fn a_supplied_registry_decides_whether_a_command_translates() {
    install_surfaces();
    let source = "when HTTP_REQUEST {pool retained_custom_pool}";
    let shipped = translate_irule_with_registry(source, irules_registry().facts());
    assert_eq!(shipped.origin_pools.len(), 1, "shipped pool translates");

    let untranslatable = with_flag("pool", Some(false));
    let result = translate_irule_with_registry(source, untranslatable.facts());
    assert_eq!(result.origin_pools, [] as [XCOriginPool; 0]);
    assert_eq!(result.routes, [] as [XCRoute; 0]);
    assert!(!result.items.is_empty(), "the declined command is reported");

    // A flag of `None` or `Some(true)` on the supplied spec is the spec's own
    // answer too: the shipped default does not leak through.
    for flag in [None, Some(true)] {
        let custom = with_flag("pool", flag);
        let result = translate_irule_with_registry(source, custom.facts());
        assert_eq!(result.origin_pools, [] as [XCOriginPool; 0], "{flag:?}");
        assert_eq!(result.routes, [] as [XCRoute; 0], "{flag:?}");
    }
}

#[test]
fn a_supplied_registry_decides_whether_a_getter_makes_a_route_match() {
    install_surfaces();
    let source = r#"when HTTP_REQUEST {if {[HTTP::path] eq "/a"} {pool p}}"#;
    let shipped = translate_irule_with_registry(source, irules_registry().facts());
    assert_eq!(shipped.routes.len(), 1);
    assert_eq!(shipped.origin_pools.len(), 1);
    for flag in [None, Some(true), Some(false)] {
        let custom = with_flag("HTTP::path", flag);
        let result = translate_irule_with_registry(source, custom.facts());
        assert!(result.routes.is_empty(), "custom getter flag {flag:?}");
        assert_ne!(result.items.len(), 0);
    }
}

#[test]
fn document_translation_walks_the_documents_retained_registry() {
    install_surfaces();
    let source = "when HTTP_REQUEST {pool retained_custom_pool}";
    let standalone = translate_irule(source);
    assert_eq!(standalone.origin_pools.len(), 1, "shipped pool translates");

    let registry = with_flag("pool", Some(false));
    let (unit, analysis) = document(source, &registry);
    let document_result = translate_irule_for_document(source, &unit, &analysis)
        .expect("an iRules document analysis of this exact source");
    let supplied = translate_irule_with_registry(source, registry.facts());
    assert!(
        document_result.origin_pools.is_empty(),
        "the document's own spec"
    );
    assert_eq!(document_result.items, supplied.items);
    assert_eq!(document_result.coverage_pct, supplied.coverage_pct);

    let (shipped_unit, shipped_analysis) = document(source, irules_registry());
    let shipped = translate_irule_for_document(source, &shipped_unit, &shipped_analysis)
        .expect("shipped iRules document");
    assert_eq!(shipped.items, standalone.items);
    assert_eq!(shipped.origin_pools.len(), 1);
}

#[test]
fn document_translation_refuses_other_source_or_a_non_irules_input() {
    install_surfaces();
    let source = "when HTTP_REQUEST {pool p}";
    let (unit, analysis) = document(source, irules_registry());
    let edited = "when HTTP_REQUEST {pool q}";
    assert!(translate_irule_for_document(edited, &unit, &analysis).is_none());
    let (edited_unit, _) = document(edited, irules_registry());
    assert!(translate_irule_for_document(source, &edited_unit, &analysis).is_none());
    assert!(translate_irule_for_document(edited, &edited_unit, &analysis).is_none());

    let tcl = Analyser::new().analyse(source, "tcl8.6");
    assert!(translate_irule_for_document(source, &unit, &tcl).is_none());
}

#[test]
fn getters_keep_their_complete_source_extent_across_non_ascii_text() {
    install_surfaces();
    for getter in ["[HTTP::path]", "[string tolower [HTTP::path]]"] {
        let source =
            format!("# \u{3bb}\nwhen HTTP_REQUEST {{if {{{getter} eq \"/a\"}} {{pool route}}}}");
        let result = translate_irule(&source);
        assert_eq!(result.routes.len(), 1, "{getter}");
        assert_eq!(result.routes[0].path_match.as_ref().unwrap().value, "/a");
    }
    // A getter the translator has no route for stays unrouted, however its
    // word is quoted.
    let header = translate_irule(
        "# \u{3bb}\nwhen HTTP_REQUEST {if {[HTTP::header \"X-\u{3bb}\"] eq \"/a\"} {pool route}}",
    );
    assert!(header.routes.iter().all(|route| route.path_match.is_none()));
}

#[test]
fn replaced_getters_and_literal_switch_brackets_issue_no_getter_route() {
    install_surfaces();
    let replaced = translate_irule(
        r#"proc HTTP::path {} {return /fake}; when HTTP_REQUEST {if {[HTTP::path] eq "/a"} {pool route}}"#,
    );
    assert_eq!(replaced.routes, [] as [XCRoute; 0]);
    let literal =
        translate_irule(r#"when HTTP_REQUEST {switch {[HTTP::path]} {"/a" {pool route}}}"#);
    assert!(
        literal
            .routes
            .iter()
            .all(|route| route.path_match.is_none())
    );
    let nested = translate_irule(
        r#"when HTTP_REQUEST {if {[string tolower [HTTP::path]] eq "/a"} {pool route}}"#,
    );
    assert!(nested.routes.iter().any(|route| {
        route
            .path_match
            .as_ref()
            .is_some_and(|path| path.value == "/a")
    }));
}

#[test]
fn a_getter_from_another_dialect_registry_issues_no_route() {
    install_surfaces();
    let source = r#"when HTTP_REQUEST {if {[HTTP::path] eq "/a"} {pool route}}"#;
    let foreign = tcl_registry::model::resolve_environment("tcl8.6").default_context_registry();
    let result = translate_irule_with_registry(source, foreign.commands().facts());
    assert!(
        result.routes.iter().all(|route| route.path_match.is_none()),
        "{result:?}"
    );
}
