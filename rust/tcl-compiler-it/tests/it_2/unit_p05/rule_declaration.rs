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

//! Moved from `tcl-compiler/src/command_binding/rule_declaration.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

fn analyse(source: &str) -> SourceCommandBindings {
    let profile = tcl_registry::model::ingress::resolve_environment("f5-irules").unit_profile();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn frozen_priority_retains_only_the_rule_loader_file_policy_value() {
    crate::install_surfaces();
    let source = "set selected 700; priority $selected; when HTTP_REQUEST {set later YES}";
    let bindings = analyse(source);
    let offset = u32::try_from(source.find("priority").unwrap()).unwrap();
    let candidates = bindings
        .deferred_rule_declaration_candidates(offset)
        .unwrap();
    assert!(candidates.iter().any(|candidate| {
        matches!(
            candidate.declaration,
            tcl_registry::events::IrulesTopLevelDeclaration::Priority { value: 700 }
        ) && !candidate.unknown
            && candidate.body.is_none()
    }));
    assert!(
        bindings
            .invocation_at_source("", offset)
            .proved_execution_target()
            .is_none()
    );
}

#[test]
fn direct_loader_keeps_later_procedure_body_without_installation_proof() {
    crate::install_surfaces();
    let source = "when HTTP_REQUEST {set first YES}; unresolvedOperation; proc helper {value} {return $value}";
    let profile = tcl_registry::model::ingress::resolve_environment("f5-irules").unit_profile();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find("proc helper").unwrap()).unwrap();
    let candidates = bindings
        .deferred_rule_declaration_candidates(offset)
        .unwrap();
    assert!(candidates.iter().any(|candidate| {
        matches!(
            candidate.declaration,
            tcl_registry::events::IrulesTopLevelDeclaration::Procedure { .. }
        ) && candidate
            .body
            .as_ref()
            .is_some_and(|body| body.text.try_text().unwrap() == "return $value")
    }));
    assert!(candidates.iter().all(|candidate| candidate.unknown));
    assert!(
        bindings
            .invocation_at_source("proc", offset)
            .proved_execution_target()
            .is_none()
    );
}

#[test]
fn direct_loader_registration_preserves_the_later_original_procedure_handler() {
    crate::install_surfaces();
    let source = "when HTTP_REQUEST {set first YES}; proc helper {value} {return $value}";
    let profile = tcl_registry::model::ingress::resolve_environment("f5-irules").unit_profile();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find("proc helper").unwrap()).unwrap();
    assert!(
        bindings
            .invocation_at_source("proc", offset)
            .proved_execution_target()
            .is_some()
    );
    assert!(
        bindings
            .deferred_rule_declaration_candidates(offset)
            .unwrap()
            .iter()
            .all(|candidate| !candidate.unknown)
    );
}

/// The rule-loader event bodies the analysis offers for the `when` at
/// `offset`.
fn event_bodies(bindings: &SourceCommandBindings, offset: u32) -> Vec<String> {
    bindings
        .deferred_rule_declaration_candidates(offset)
        .into_iter()
        .flatten()
        .filter_map(|candidate| candidate.body.as_ref())
        .map(|body| body.text.try_text().unwrap().to_owned())
        .collect()
}

#[test]
fn compiler_unknown_keeps_only_the_validated_rule_loader_event_inventory() {
    crate::install_surfaces();
    let source = "when HTTP_REQUEST {set selected YES}";
    let bindings = analyse(source);
    assert_eq!(event_bodies(&bindings, 0), ["set selected YES"]);
    let invocation = bindings.invocation_at_source("when", 0);
    assert!(invocation.proved_execution_target().is_none());
    assert_eq!(
        invocation.native_compilation_admission_selection(),
        tcl_registry::native_compilation::NativeCompilationSelection::Unknown
    );
}

#[test]
fn rule_loader_inventory_declines_unbraced_and_replaced_event_handlers() {
    crate::install_surfaces();
    for source in [
        "when HTTP_REQUEST bare",
        "proc when args {return CUSTOM}; when HTTP_REQUEST {set selected YES}",
    ] {
        let offset = u32::try_from(source.find("when HTTP_REQUEST").unwrap()).unwrap();
        assert!(
            event_bodies(&analyse(source), offset).is_empty(),
            "{source}"
        );
    }
}

#[test]
fn earlier_compiler_residual_does_not_erase_later_possible_event_inventory() {
    crate::install_surfaces();
    let source = "when CLIENT_ACCEPTED {set selected YES}; when HTTP_REQUEST {set later YES}";
    let bindings = analyse(source);
    assert_eq!(event_bodies(&bindings, 0), ["set selected YES"]);
    let offset = u32::try_from(source.find("when HTTP_REQUEST").unwrap()).unwrap();
    let candidates = bindings
        .deferred_rule_declaration_candidates(offset)
        .unwrap();
    assert!(candidates.iter().all(|candidate| candidate.unknown));
    assert!(candidates.iter().any(|candidate| {
        candidate
            .body
            .as_ref()
            .is_some_and(|body| body.text.try_text().unwrap() == "set later YES")
    }));
}
