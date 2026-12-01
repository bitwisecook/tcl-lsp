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

use crate::body_identity::fixture_id_if_present;

#[allow(unused_imports)]
use self::src_scope::*;
#[allow(unused_imports)]
mod src_scope {
    pub use std::collections::HashSet;
    pub use tcl_compiler::compilation_unit::{CompilationUnit, FunctionUnit};
    pub use tcl_compiler::irules_checks::*;
    pub use tcl_core_types::DiagCode;
    pub use tcl_dialect::model::Family;
    pub use tcl_dialect::model::SurfaceQuery;
    pub use tcl_lexer::Span;
    pub use tcl_registry::CommandRegistry;
    pub use tcl_registry::events::{CollectionReleaseRequirement, PayloadCollectionRequirement};
}
use std::sync::Arc;
use tcl_compiler::compilation_unit::UnitBuildOptions;

fn supplied(
    text: &str,
    custom_definer: bool,
) -> (CompilationUnit, Arc<tcl_registry::model::ContextRegistry>) {
    let environment = tcl_registry::model::resolve_known_environment("f5-irules").unwrap();
    let context = if custom_definer {
        let mut store =
            CommandRegistry::build_default().project_for_profile(environment.analyser_profile());
        let selected = store.get("when").unwrap().clone();
        store.insert(tcl_registry::CommandSpec {
            name: "on",
            ..selected
        });
        Arc::new(
            environment
                .default_context_registry()
                .with_command_store(Arc::new(store)),
        )
    } else {
        environment.default_context_registry()
    };
    let config = tcl_lexer::LexerConfig {
        leading_bom: tcl_lexer::LeadingBom::Skip,
        base_line: 23,
        ..tcl_lexer::LexerConfig::from_grammar(environment.grammar())
    };
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        Arc::clone(&context),
        config,
    );
    let unit = CompilationUnit::build_with_analysis_input(
        text,
        UnitBuildOptions {
            registry: context.commands(),
            defer_top_level: false,
            config,
            dialect: Some(environment.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    (unit, context)
}

fn event_warnings(unit: &CompilationUnit, registry: &CommandRegistry) -> Vec<(DiagCode, String)> {
    let surface = Some(SurfaceQuery::any_release(Family::F5Irules));
    let mut warnings = Vec::new();
    if let Some(advice) = find_conditional_collection_source_pairing_advice(unit, registry, surface)
    {
        if let Some(flow) = advice.conditional_source_flow() {
            warnings.extend(
                flow.findings()
                    .iter()
                    .map(|finding| (finding.code(), finding.message().to_owned())),
            );
        }
        warnings.extend(
            advice
                .pairings()
                .iter()
                .map(|pairing| (pairing.code(), pairing.message().to_owned())),
        );
    }
    warnings.extend(
        find_hoistable_set_warnings(unit, surface)
            .into_iter()
            .chain(find_generic_static_name_warnings(unit, surface, None))
            .map(|warning| (warning.code, warning.message)),
    );
    warnings
}

#[test]
fn source_flow_requires_actual_selected_commands_and_original_children() {
    crate::install_surfaces();
    let surface = Some(SurfaceQuery::any_release(Family::F5Irules));
    for text in [
        "proc drop args {}; when HTTP_REQUEST {drop}",
        "proc HTTP::respond args {}; when HTTP_REQUEST {HTTP::respond 200; HTTP::header insert X yes}",
        "when HTTP_REQUEST {set value {prefix[drop]}; set response {[HTTP::respond 200]}; HTTP::header insert X yes}",
    ] {
        let (unit, _) = supplied(text, false);
        assert!(
            find_unguarded_drop_warnings(&unit, surface).is_empty(),
            "{text}"
        );
        assert!(find_http_flow_warnings(&unit, surface).is_empty(), "{text}");
    }
    for text in [
        "when HTTP_REQUEST {::drop}",
        r#"when HTTP_REQUEST {set value "prefix[drop]"}"#,
        "when HTTP_REQUEST {drop; event disable $target}",
        "when HTTP_REQUEST {drop; event disable all extra}",
    ] {
        let (unit, _) = supplied(text, false);
        assert!(
            find_unguarded_drop_warnings(&unit, surface)
                .iter()
                .any(|warning| warning.code == DiagCode::Irule5002),
            "{text}"
        );
    }
    for text in [
        r#"when HTTP_REQUEST {set value "prefix[HTTP::respond 200]"; HTTP::header insert X yes}"#,
        "when HTTP_REQUEST {set value $a([HTTP::respond 200]); HTTP::header insert X yes}",
    ] {
        let (unit, _) = supplied(text, false);
        assert!(
            find_http_flow_warnings(&unit, surface)
                .iter()
                .any(|warning| warning.code == DiagCode::Irule1201),
            "{text}"
        );
    }
}

#[test]
fn source_flow_evaluates_original_header_and_return_arguments_before_dispatch() {
    crate::install_surfaces();
    let surface = Some(SurfaceQuery::any_release(Family::F5Irules));
    for tail in [
        "return [HTTP::header value X]",
        "if [HTTP::header exists X] {}",
        "while [HTTP::header exists X] {break}",
        "foreach name [HTTP::header names] {}",
        "switch [HTTP::header value X] {yes {}}",
    ] {
        let text = format!("when HTTP_REQUEST {{HTTP::respond 200; {tail}}}");
        let (unit, _) = supplied(&text, false);
        let warnings = find_http_flow_warnings(&unit, surface);
        assert_eq!(
            warnings
                .iter()
                .filter(|warning| warning.code == DiagCode::Irule1201)
                .count(),
            1,
            "{text}: {warnings:?}"
        );
    }

    let (unit, _) = supplied(
        "when HTTP_REQUEST {catch {return [HTTP::respond 200]}; HTTP::header value X}",
        false,
    );
    assert!(
        find_http_flow_warnings(&unit, surface)
            .iter()
            .any(|warning| warning.code == DiagCode::Irule1201)
    );

    for tail in [
        "return {[HTTP::header value X]}",
        "if 0 {HTTP::header value X}",
        "return; HTTP::header value X",
    ] {
        let text = format!("when HTTP_REQUEST {{HTTP::respond 200; {tail}}}");
        let (unit, _) = supplied(&text, false);
        assert!(find_http_flow_warnings(&unit, surface).is_empty(), "{text}");
    }
}

#[test]
fn ordinary_procedure_with_an_event_shaped_name_has_no_event_semantics() {
    crate::install_surfaces();
    // naming.variable.registry-event-frame-identity
    // docs/design/analysis/name-resolution-proofs/variable-registry-event-frame-identity.md
    // Source classification only; this does not execute an iRule or Tcl proc.
    let text = "namespace eval ::when {}; proc ::when::HTTP_REQUEST {} {\n\
            HTTP::respond 200; HTTP::header insert X-Test yes; drop;\n\
            set static::debug 1; set svc foo; HTTP::payload\n}";
    let (unit, context) = supplied(text, false);
    assert!(fixture_id_if_present(&unit.procedures, "::when::HTTP_REQUEST").is_some());
    let surface = Some(SurfaceQuery::any_release(Family::F5Irules));
    assert_eq!(
        event_warnings(&unit, context.commands()),
        [] as [(DiagCode, String); 0]
    );
    assert_eq!(
        find_collect_flow_warnings(&unit, context.commands(), surface),
        [] as [tcl_compiler::irules_checks::IrulesCheckWarning; 0]
    );
}

#[test]
fn selected_custom_event_definer_and_report_names_use_the_original_descriptor() {
    crate::install_surfaces();
    // naming.variable.registry-event-frame-identity
    // docs/design/analysis/name-resolution-proofs/variable-registry-event-frame-identity.md
    // Event-table policy and source descriptor only, without entered event/TMM facts.
    let text = "on ASM_RESPONSE_VIOLATION {HTTP::respond 200; HTTP::header insert X-Test yes}\n\
            on HTTP_REQUEST {}\nwhen HTTP_REQUEST {}";
    let (unit, context) = supplied(text, true);
    let baseline = event_warnings(&unit, context.commands());
    assert!(
        baseline
            .iter()
            .any(|(code, _)| *code == DiagCode::Irule1201)
    );
    let mut labelled = unit.clone();
    for (index, function) in labelled.procedures.values_mut().enumerate() {
        function.name = format!("::ordinary::report{index}");
    }
    assert_eq!(event_warnings(&labelled, context.commands()), baseline);
    for text in [
        "rename on moved; moved HTTP_REQUEST {HTTP::respond 200; HTTP::header insert X-Test yes}",
        "interp alias {} fire {} on; fire HTTP_REQUEST {HTTP::respond 200; HTTP::header insert X-Test yes}",
    ] {
        let (selected, context) = supplied(text, true);
        assert!(
            event_warnings(&selected, context.commands())
                .iter()
                .any(|(code, _)| *code == DiagCode::Irule1201),
            "{text}"
        );
    }
}

#[test]
fn event_projection_withdraws_changed_or_missing_complete_owners() {
    crate::install_surfaces();
    // naming.variable.registry-event-frame-identity
    // docs/design/analysis/name-resolution-proofs/variable-registry-event-frame-identity.md
    let (unit, context) = supplied(
        "when HTTP_REQUEST {drop; HTTP::payload; set static::debug 1}",
        false,
    );
    assert_ne!(
        event_warnings(&unit, context.commands()),
        [] as [(DiagCode, String); 0]
    );
    for axis in 0..10 {
        let mut changed = unit.clone();
        match axis {
            0 => changed.source.push_str("foreign"),
            1 => changed.ir_module.source_metadata_input = None,
            2 => changed.ir_module.retained_source_bindings = None,
            3 => changed.ir_module.lexer_config.leading_bom = tcl_lexer::LeadingBom::Content,
            4 => {
                changed.ir_module.lexer_config.strict_quoting =
                    !changed.ir_module.lexer_config.strict_quoting;
            }
            5 => changed
                .procedures
                .values_mut()
                .for_each(|function| function.source_metadata_input = None),
            6 => changed.procedures.values_mut().for_each(|function| {
                function.source_config.strict_quoting = !function.source_config.strict_quoting;
            }),
            7 => changed
                .procedures
                .values_mut()
                .for_each(|function| function.irules_event_body = None),
            8 => changed.ir_module.irules_event_bodies.clear(),
            _ => changed
                .ir_module
                .procedures
                .values_mut()
                .for_each(|procedure| procedure.body.statements.clear()),
        }
        assert!(
            event_warnings(&changed, context.commands()).is_empty(),
            "warnings axis {axis}"
        );
    }
    let foreign = tcl_registry::model::resolve_known_environment("tcl9.1")
        .unwrap()
        .default_context_registry();
    assert!(
        find_conditional_collection_source_pairing_advice(
            &unit,
            foreign.commands(),
            Some(SurfaceQuery::any_release(Family::F5Irules))
        )
        .is_none(),
        "a foreign command store captures no iRules source query"
    );
    let (other, _) = supplied("when CLIENT_ACCEPTED {drop}", false);
    let mut donated = unit.clone();
    donated
        .procedures
        .values_mut()
        .next()
        .unwrap()
        .irules_event_body = other
        .procedures
        .values()
        .next()
        .unwrap()
        .irules_event_body
        .clone();
    assert_eq!(
        event_warnings(&donated, context.commands()),
        [] as [(DiagCode, String); 0]
    );
}

#[test]
fn explicitly_standalone_source_retains_events_without_report_name_assistance() {
    crate::install_surfaces();
    // naming.variable.registry-event-frame-identity
    // docs/design/analysis/name-resolution-proofs/variable-registry-event-frame-identity.md
    let (original, context) = supplied("when HTTP_REQUEST {drop}", false);
    let mut unit = CompilationUnit::build_for_with_config(
        &original.source,
        context.commands(),
        false,
        original.ir_module.lexer_config,
    );
    for function in unit.procedures.values_mut() {
        function.name = "::plain::report".to_owned();
    }
    assert!(
        find_unguarded_drop_warnings(&unit, Some(SurfaceQuery::any_release(Family::F5Irules)))
            .iter()
            .any(|warning| warning.code == DiagCode::Irule5002)
    );
    unit.procedures
        .values_mut()
        .next()
        .unwrap()
        .irules_event_body = None;
    assert_eq!(
        find_unguarded_drop_warnings(&unit, Some(SurfaceQuery::any_release(Family::F5Irules))),
        [] as [tcl_compiler::irules_checks::IrulesCheckWarning; 0]
    );
}
