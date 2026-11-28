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

use super::*;

fn analyse(
    source: &str,
) -> (
    SourceCommandBindings,
    tcl_lexer::LexerConfig,
    Option<crate::environment_ingress::CapturedNativeEntry>,
) {
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let frame = tcl_names::variable::VariableExecutionFrame::Procedure {
        namespace: "::".to_owned(),
        identity: "inventory-test".to_owned(),
    };
    let entry = Some(crate::environment_ingress::captured_native_entry(profile));
    let bindings = SourceCommandBindings::analyse_in_frame_with_options(
        source,
        &frame,
        config,
        &registry,
        super::super::SourceAnalysisOptions {
            native_entry: entry
                .as_ref()
                .map(crate::environment_ingress::CapturedNativeEntry::as_entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ProcedureCode,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    (bindings, config, entry)
}

#[test]
fn unknown_iterable_retains_the_entered_expression_read_inventory() {
    let source = "proc p {l} {foreach x $l {set y [expr {$x + 1}]}}";
    let (bindings, _, _owner) = analyse(source);
    assert!(
        bindings
            .variable_accesses
            .values()
            .flatten()
            .any(|access| { access.original_spelling == "$x" }),
        "points={:?} accesses={:?}",
        bindings
            .points
            .iter()
            .map(|point| (point.offset, &point.head, point.state.has_opaque_domain()))
            .collect::<Vec<_>>(),
        bindings
            .variable_accesses
            .values()
            .flatten()
            .map(|access| (&access.source, &access.original_spelling))
            .collect::<Vec<_>>()
    );
}

#[test]
fn literal_colon_namespace_retains_its_entered_declaration_points() {
    let source =
        "namespace eval : {proc p {} {namespace export exposed; return [namespace current]}}";
    let (bindings, _, _owner) = analyse(source);
    let offset = u32::try_from(source.find("proc p").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("proc", offset);
    assert_eq!(
        binding.runtime_reachability(),
        SourceRuntimeReachability::Reached
    );
    assert_eq!(binding.lookup_namespace, ":::");
    assert!(binding.proved_handler_target().is_some(), "{binding:#?}");
    assert!(bindings.points.iter().any(|point| {
        point.head.as_deref() == Some("namespace")
            && point.offset == u32::try_from(source.find("namespace export").unwrap()).unwrap()
    }));
}

#[test]
fn literal_colon_procedure_inventory_uses_the_published_slot_without_relookup() {
    let source = "namespace eval : {proc p {} {return [namespace current]}}";
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let fixture = tcl_registry::model::ingress::static_context_for(name);
        let profile = fixture
            .commands()
            .profile()
            .expect("selected native fixture profile");
        let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            &registry,
            super::super::SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let owner_local = matches!(name, "tcl8.6" | "tcl9.0" | "tcl9.1");
        let expected_key = if owner_local { ":::::p" } else { "::p" };
        let expected_namespace = if owner_local { ":::" } else { "::" };
        assert!(
            bindings.deferred.values().any(|body| {
                body.identity == expected_key && body.namespace == expected_namespace
            }),
            "{name}: {:?}",
            bindings
                .deferred
                .values()
                .map(|body| (&body.identity, &body.namespace))
                .collect::<Vec<_>>()
        );
    }
}
