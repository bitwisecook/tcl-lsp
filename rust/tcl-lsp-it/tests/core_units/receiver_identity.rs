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

//! Original receiver declarations retained at an actual source read or dispatch.
//! These views grant navigation only, independently of method execution,
//! visibility, result, purity and nominal completion candidates.

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_model::positions::{LspRange, span_to_range};
use tcl_ide_nav::definition::definition;
use tcl_ide_nav::references::references;
use tcl_lexer::{LineIndex, Span};

fn analyse(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6")
}

fn written_range(source: &str, offset: usize, written: &str) -> LspRange {
    assert_eq!(&source[offset..offset + written.len()], written);
    let span = Span::new(
        u32::try_from(offset).unwrap(),
        u32::try_from(offset + written.len()).unwrap(),
    );
    span_to_range(source, &LineIndex::new(source), span)
}

fn method_declaration_range(source: &str, name: &str) -> LspRange {
    let offset = source.find(&format!("method {name} ")).unwrap() + "method ".len();
    written_range(source, offset, name)
}

fn locations(analysis: &AnalysisResult, source: &str, cursor: u32) -> Vec<LspRange> {
    definition(source, 0, cursor, analysis)
}

fn method_references(
    analysis: &AnalysisResult,
    source: &str,
    cursor: u32,
    declaration: bool,
) -> Vec<LspRange> {
    references(
        source,
        analysis.resolved_profile().unwrap(),
        0,
        cursor,
        analysis,
        declaration,
    )
}

#[test]
fn original_own_object_navigation_joins_the_actual_configuration_allocation() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-own-object-method-transfer
    // docs/design/analysis/name-resolution-proofs/tcloo-original-own-object-method-transfer.md
    let source = r"oo::class create C {method shared {} {}}; C create object; oo::objdefine object {method shared {} {}; method p\uD800 {} {}; method p\uD801 {} {}}; object p\uD800; object p\uD801";
    let mut analysis = analyse(source);
    analysis.all_classes.clear();
    for spelling in [r"p\uD800", r"p\uD801"] {
        let selector = source.rfind(&format!("object {spelling}")).unwrap() + "object ".len();
        assert_eq!(
            locations(&analysis, source, u32::try_from(selector).unwrap()),
            [method_declaration_range(source, spelling)]
        );
    }
}

#[test]
fn original_receiver_navigation_joins_allocations_without_reporting_maps() {
    crate::install_surfaces();
    for class in ["C", r"C\uD800", r"C\uD801"] {
        let source = format!(
            "oo::class create {class} {{self method pick {{}} {{return ORIGINAL}}}}; {class} pick"
        );
        let mut analysis = analyse(&source);
        assert_eq!(analysis.original_class_declarations().count(), 1);
        analysis.all_classes.clear();
        analysis.superseded_classes.clear();
        let cursor = u32::try_from(source.rfind("pick").unwrap()).unwrap();
        assert_eq!(
            locations(&analysis, &source, cursor),
            [method_declaration_range(&source, "pick")]
        );
    }
}

#[test]
fn captured_prefix_references_require_actual_capture_and_deferred_registration() {
    crate::install_surfaces();
    for builder in ["[list [self] tick]", "[namespace code [list my tick]]"] {
        let source = format!(
            "oo::class create C {{method tick {{}} {{return OK}}; method setup {{}} {{set cb {builder}; after 0 $cb}}}}; C create obj; obj setup"
        );
        let analysis = analyse(&source);
        let cursor = u32::try_from(source.find("tick]").unwrap()).unwrap();
        assert_eq!(
            locations(&analysis, &source, cursor),
            [method_declaration_range(&source, "tick")]
        );
        assert_eq!(
            method_references(&analysis, &source, cursor, false),
            [written_range(&source, cursor as usize, "tick")]
        );
        assert!(tcl_ide_edit::rename::prepare_rename(&source, 0, cursor, &analysis).is_some());
        let edits = tcl_ide_edit::rename::rename(
            &source,
            analysis.resolved_profile().unwrap(),
            0,
            cursor,
            "tock",
            crate::rename_host::rename_analysis(&analysis),
            None,
        );
        assert!(!edits.is_empty(), "{source}");
    }
    for (registration, reached) in [
        ("after 0 $cb", false),
        ("puts $cb", true),
        ("set cb {OTHER tick}; after 0 $cb", true),
        (
            "oo::define C method tick {} {return NEW}; after 0 $cb",
            true,
        ),
        ("unknownOperation; after 0 $cb", true),
    ] {
        let source = format!(
            "oo::class create C {{method tick {{}} {{}}; method setup {{}} {{set cb [list [self] tick]; {registration}}}}}; {}",
            if reached {
                "C create obj; obj setup"
            } else {
                ""
            }
        );
        let analysis = analyse(&source);
        let cursor = u32::try_from(source.find("tick]").unwrap()).unwrap();
        assert!(locations(&analysis, &source, cursor).is_empty(), "{source}");
    }
}

#[test]
fn external_navigation_respects_the_retained_visibility_phase() {
    crate::install_surfaces();
    for (directive, visible) in [("", false), ("export Ping", true)] {
        let source = format!(
            "oo::class create C {{method Ping {{}} {{return ORIGINAL}}; {directive}}}; C create obj; obj Ping"
        );
        let analysis = analyse(&source);
        let cursor = u32::try_from(source.rfind("Ping").unwrap()).unwrap();
        assert_eq!(!locations(&analysis, &source, cursor).is_empty(), visible);
    }
    let source = "oo::class create C {method Ping {} {return ORIGINAL}; method run {} {my Ping}}; C create obj; obj run";
    let analysis = analyse(source);
    let cursor = u32::try_from(source.find("my Ping").unwrap() + 3).unwrap();
    assert_ne!(
        locations(&analysis, source, cursor),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}

#[test]
fn definition_metadata_names_use_the_original_phase_for_all_consumers() {
    crate::install_surfaces();
    let source = "oo::class create C {method Ping {} {return ORIGINAL}; export Ping}; C create obj; obj Ping";
    let analysis = analyse(source);
    let cursor = u32::try_from(source.find("export Ping").unwrap() + 7).unwrap();
    assert_eq!(
        locations(&analysis, source, cursor),
        [method_declaration_range(source, "Ping")]
    );
    assert!(
        tcl_ide_assist::hover::hover(source, 0, cursor, &analysis, None)
            .unwrap()
            .value
            .contains("::C::Ping")
    );
    let refs = tcl_ide_nav::references::references(
        source,
        analysis.resolved_profile().unwrap(),
        0,
        cursor,
        &analysis,
        true,
    );
    assert_eq!(refs.len(), 3, "{refs:?}");
    assert_eq!(
        tcl_ide_nav::references::document_highlights(
            source,
            analysis.resolved_profile().unwrap(),
            0,
            cursor,
            &analysis
        )
        .len(),
        3
    );
    assert!(tcl_ide_edit::rename::prepare_rename(source, 0, cursor, &analysis).is_some());
    let edits = tcl_ide_edit::rename::rename(
        source,
        analysis.resolved_profile().unwrap(),
        0,
        cursor,
        "Pong",
        crate::rename_host::rename_analysis(&analysis),
        None,
    );
    assert_eq!(edits.len(), 3, "{edits:?}");
}

#[test]
fn export_before_declaration_cannot_borrow_the_later_method() {
    crate::install_surfaces();
    let source = "proc Ping {} {return DECOY}; oo::class create C {export Ping; method Ping {} {return ORIGINAL}}";
    let analysis = analyse(source);
    let cursor = u32::try_from(source.find("export Ping").unwrap() + 7).unwrap();
    assert_eq!(
        tcl_ide_nav::definition::definition(source, 0, cursor, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert_eq!(
        tcl_ide_nav::references::references(
            source,
            analysis.resolved_profile().unwrap(),
            0,
            cursor,
            &analysis,
            true
        ),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert!(tcl_ide_assist::hover::hover(source, 0, cursor, &analysis, None).is_none());
    assert!(tcl_ide_edit::rename::prepare_rename(source, 0, cursor, &analysis).is_none());
    assert!(
        tcl_ide_edit::rename::rename_with_diagnosis(
            source,
            analysis.resolved_profile().unwrap(),
            0,
            cursor,
            "Pong",
            crate::rename_host::rename_analysis(&analysis),
            None
        )
        .is_err()
    );
}

#[test]
fn original_receiver_entry_is_shared_by_navigation_hover_and_rename() {
    crate::install_surfaces();
    for source in [
        "oo::class create C {self method ping {} {return CLASS}}; C ping",
        "oo::class create C {method ping {} {return INSTANCE}}; set obj [C new]; $obj ping",
        "oo::class create C {method ping {} {return INSTANCE}}; C create obj; obj ping",
    ] {
        let analysis = analyse(source);
        let cursor = u32::try_from(source.rfind("ping").unwrap()).unwrap();
        assert_eq!(
            tcl_ide_nav::definition::definition(source, 0, cursor, &analysis),
            vec![method_declaration_range(source, "ping")]
        );
        let hover = tcl_ide_assist::hover::hover(source, 0, cursor, &analysis, None).unwrap();
        assert!(hover.value.contains("::C::ping"), "{}", hover.value);
        let edits = tcl_ide_edit::rename::rename(
            source,
            analysis.resolved_profile().unwrap(),
            0,
            cursor,
            "pong",
            crate::rename_host::rename_analysis(&analysis),
            None,
        );
        assert_eq!(edits.len(), 2, "{edits:?}");
        assert!(edits.iter().all(|edit| edit.new_text == "pong"));
    }
}

#[test]
fn computed_method_selectors_report_identity_without_partial_rename_edits() {
    crate::install_surfaces();
    let source = "oo::class create C {method ping {} {return INSTANCE}}; set obj [C new]; set selected ping; $obj $selected";
    let analysis = analyse(source);
    let declaration =
        u32::try_from(source.find("method ping ").unwrap() + "method ".len()).unwrap();
    assert!(
        tcl_ide_edit::rename::rename_with_diagnosis(
            source,
            analysis.resolved_profile().unwrap(),
            0,
            declaration,
            "pong",
            crate::rename_host::rename_analysis(&analysis),
            None,
        )
        .is_err(),
        "a computed selector cannot be omitted from a supposedly complete method rename",
    );
}

#[test]
fn internal_receiver_navigation_requires_the_actual_receiver_and_dispatch_epoch() {
    crate::install_surfaces();
    let source = "oo::class create Base {method ping {} {return BASE}}; oo::class create Child {superclass Base; method run {} {my ping}}; Child create obj; obj run";
    let analysis = analyse(source);
    let cursor = u32::try_from(source.find("my ping").unwrap() + 3).unwrap();
    assert_eq!(
        locations(&analysis, source, cursor),
        [method_declaration_range(source, "ping")]
    );
    let deferred = "oo::class create C {method ping {} {return C}; method run {} {my ping}}";
    let analysis = analyse(deferred);
    let cursor = u32::try_from(deferred.find("my ping").unwrap() + 3).unwrap();
    // The original class declaration answers navigation before a receiver enters `run`.
    // tclsh 8.6/9.0/9.1 run `C::ping` for `[[C new] run]`.
    let declared = deferred.find("ping").unwrap();
    assert_eq!(
        tcl_ide_nav::definition::definition(deferred, 0, cursor, &analysis),
        vec![tcl_ide_model::positions::span_to_range(
            deferred,
            &tcl_lexer::LineIndex::new(deferred),
            tcl_lexer::Span::new(
                u32::try_from(declared).unwrap(),
                u32::try_from(declared + 4).unwrap()
            ),
        )]
    );
}

#[test]
fn frozen_self_heads_use_the_reached_receiver_instead_of_the_lexical_class() {
    crate::install_surfaces();
    let source = "oo::class create Base {method ping {} {return BASE}}; oo::class create Child {superclass Base; method run {} {[self] ping}}; Child create obj; obj run";
    let analysis = analyse(source);
    let cursor = u32::try_from(source.find("[self] ping").unwrap() + 7).unwrap();
    assert_eq!(
        locations(&analysis, source, cursor),
        [method_declaration_range(source, "ping")]
    );
    assert_eq!(
        method_references(&analysis, source, cursor, false),
        [written_range(source, cursor as usize, "ping")]
    );
}

#[test]
fn original_method_reference_sets_do_not_merge_reused_class_names() {
    crate::install_surfaces();
    let source = "oo::class create C {method ping {} {return FIRST}}; C create first; first ping; rename C old; oo::class create C {method ping {} {return SECOND}}; C create second; second ping";
    let analysis = analyse(source);
    let first = u32::try_from(source.find("first ping").unwrap() + 6).unwrap();
    let second = u32::try_from(source.find("second ping").unwrap() + 7).unwrap();

    let first_declaration = method_declaration_range(source, "ping");
    let second_offset = source.rfind("method ping ").unwrap() + "method ".len();
    let second_declaration = written_range(source, second_offset, "ping");
    assert_ne!(first_declaration, second_declaration);
    for (cursor, declaration) in [(first, first_declaration), (second, second_declaration)] {
        assert_eq!(locations(&analysis, source, cursor), [declaration]);
        assert_eq!(
            method_references(&analysis, source, cursor, false),
            [written_range(source, cursor as usize, "ping")]
        );
    }
}

#[test]
fn argument_mutation_withdraws_all_external_member_identity() {
    crate::install_surfaces();
    for source in [
        "oo::class create C {self method ping {x} {return CLASS}}; C ping [oo::objdefine C method ping {x} {return REPLACED}]",
        "oo::class create C {method ping {x} {return INSTANCE}}; set obj [C new]; $obj ping [oo::define C method ping {x} {return REPLACED}]",
        "oo::class create C {method ping {x} {return INSTANCE}}; C create obj; obj ping [oo::define C method ping {x} {return REPLACED}]",
    ] {
        let analysis = analyse(source);
        let cursor = u32::try_from(source.find("ping [").unwrap()).unwrap();
        assert_eq!(
            tcl_ide_nav::definition::definition(source, 0, cursor, &analysis).len(),
            0
        );
        assert_eq!(
            tcl_ide_edit::rename::rename(
                source,
                analysis.resolved_profile().unwrap(),
                0,
                cursor,
                "pong",
                crate::rename_host::rename_analysis(&analysis),
                None,
            )
            .len(),
            0
        );
    }
}

#[test]
fn object_type_navigation_uses_the_original_read_allocation() {
    crate::install_surfaces();
    let source = "oo::class create C {method ping {x} {return INSTANCE}}; set obj [C new]; $obj ping [oo::define C method ping {x} {return REPLACED}]";
    let analysis = analyse(source);
    let cursor = u32::try_from(source.find("$obj").unwrap() + 1).unwrap();
    assert_eq!(
        tcl_ide_nav::type_definition::type_definition(source, 0, cursor, &analysis),
        vec![written_range(source, source.find("C {").unwrap(), "C")]
    );
    let selector = u32::try_from(source.find("ping [").unwrap()).unwrap();
    assert_eq!(
        locations(&analysis, source, selector),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}

#[test]
fn nominal_class_names_and_display_dialect_cannot_replace_actual_receipts() {
    crate::install_surfaces();
    let source = "oo::class create C {self method ping {} {return CLASS}}; rename C old; proc C args {return DECOY}; C ping";
    let mut analysis = analyse(source);
    analysis.dialect.clear();
    let cursor = u32::try_from(source.rfind("ping").unwrap()).unwrap();
    assert_eq!(
        tcl_ide_nav::definition::definition(source, 0, cursor, &analysis).len(),
        0
    );
}
#[test]
fn captured_method_registration_keeps_actual_metadata_and_source_currency() {
    crate::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "oo::class create C {method tick {} {}; method setup {} {set cb [list [self] tick]; after 0 $cb}}; C create obj; obj setup";
    let baseline = analyse(source);
    let config = baseline.body_lexer_config.unwrap();
    let cursor = u32::try_from(source.find("tick]").unwrap()).unwrap();
    assert_eq!(
        locations(&baseline, source, cursor),
        [method_declaration_range(source, "tick")]
    );
    let mut missing = baseline.clone();
    missing.resolved_input = None;
    assert_eq!(
        locations(&missing, source, cursor),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert_eq!(
        locations(&baseline, &format!("{source} "), cursor),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    let mut changed = baseline.clone();
    changed.body_lexer_config = Some(tcl_lexer::LexerConfig {
        strict_quoting: !config.strict_quoting,
        ..config
    });
    assert_eq!(
        locations(&changed, source, cursor),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    let input = baseline.resolved_input.as_ref().unwrap();
    let context = input.context_registry();
    let mut foreign = baseline.clone();
    foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        std::sync::Arc::new(context.with_command_store(std::sync::Arc::new(
            tcl_registry::CommandRegistry::build_default(),
        ))),
        config,
    ));
    assert_eq!(
        locations(&foreign, source, cursor),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    let mut availability = baseline.clone();
    availability.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("tcl8.4").default_context_registry(),
        config,
    ));
    assert_eq!(
        locations(&availability, source, cursor),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}

#[test]
fn original_definition_method_cursor_requires_current_complete_editor_input() {
    crate::install_surfaces();
    let source = "oo::class create C {method Ping {} {return ORIGINAL}; export Ping}; C create obj; obj Ping";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let cursor = u32::try_from(source.find("export Ping").unwrap() + 7).unwrap();
    assert_ne!(
        locations(&analysis, source, cursor),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert!(tcl_ide_edit::rename::prepare_rename(source, 0, cursor, &analysis).is_some());
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    let mut changed_config = analysis.clone();
    let config = changed_config.body_lexer_config.as_mut().unwrap();
    config.strict_quoting = !config.strict_quoting;
    let mut foreign = analysis.clone();
    let mut commands = tcl_registry::CommandRegistry::build_default();
    let mut added = commands.get("puts").unwrap().clone();
    added.name = "foreign_added_command";
    commands.insert(added);
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .with_command_store(commands.snapshot().shared_registry()),
    );
    foreign.resolved_input = Some(tcl_model::input::ResolvedAnalysisInput::new(
        analysis.resolved_profile().unwrap(),
        analysis.resolved_profile().unwrap(),
        context,
        analysis.body_lexer_config.unwrap(),
    ));
    assert_eq!(
        foreign.body_lexer_config,
        Some(foreign.resolved_input.as_ref().unwrap().lexer_config())
    );
    for stale in [missing, changed_config, foreign] {
        assert_eq!(
            locations(&stale, source, cursor),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        assert!(tcl_ide_edit::rename::prepare_rename(source, 0, cursor, &stale).is_none());
        assert_eq!(
            tcl_ide_nav::references::references_in_program(
                source,
                analysis.resolved_profile().unwrap(),
                0,
                cursor,
                &stale,
                true,
                None
            ),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        assert_eq!(
            tcl_ide_nav::references::document_highlights_in_program(
                source,
                analysis.resolved_profile().unwrap(),
                0,
                cursor,
                &stale,
                tcl_ide_names::call_resolution::CallResolution::document_only()
            ),
            [] as [(
                tcl_ide_model::positions::LspRange,
                tcl_ide_nav::references::HighlightKind
            ); 0]
        );
        assert!(
            tcl_ide_edit::rename::method_target_with_access_in_workspace(
                source, 0, cursor, &stale, None
            )
            .is_none()
        );
        assert!(
            tcl_ide_edit::rename::rename_in_program(
                source,
                analysis.resolved_profile().unwrap(),
                0,
                cursor,
                "Pong",
                crate::rename_host::rename_analysis(&stale),
                tcl_ide_names::call_resolution::CallResolution::document_only()
            )
            .is_err()
        );
    }
    let changed = source.replace("ORIGINAL", "REPLACED");
    assert_eq!(
        locations(&analysis, &changed, cursor),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert!(tcl_ide_edit::rename::prepare_rename(&changed, 0, cursor, &analysis).is_none());
}
