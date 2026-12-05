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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/source_load.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_binding::registry_invocation::source_structure::*;
use tcl_diagnostics::analyser::state::Analyser;
use tcl_diagnostics::analyser::types::AnalysisResult; // p07-parent-use

fn parent() -> (&'static str, AnalysisResult, OriginalProjectSourceLoad) {
    let source = "proc helper {} {return ROOT}; namespace eval lib {proc helper {} {return GOOD}}; namespace eval app {namespace path ::lib; source child.tcl}";
    let result = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("source child.tcl").unwrap()).unwrap();
    let load = original_project_source_load_at(source, &result, offset).unwrap();
    (source, result, load)
}

#[test]
fn source_point_receipt_retains_the_actual_parent_attachment() {
    crate::install_surfaces();
    let (source, a, load_a) = parent();
    let a_entry = load_a
        .source_point_entry(&a)
        .expect("exact pre-handler source point");
    assert!(a_entry.matches_parent_analysis(&a));
    assert!(a_entry.matches_parent_analysis(&a.clone()));
    assert_eq!(Some(a_entry.clone()), load_a.source_point_entry(&a));
    let b = Analyser::new().analyse(source, "tcl8.6");
    let offset = u32::try_from(source.find("source child.tcl").unwrap()).unwrap();
    let load_b = original_project_source_load_at(source, &b, offset).unwrap();
    let b_entry = load_b
        .source_point_entry(&b)
        .expect("new source point owner");
    assert_ne!(a_entry, b_entry);
    assert!(!a_entry.matches_parent_analysis(&b));
    assert!(!b_entry.matches_parent_analysis(&a));
    let mut wrong_body_config = a.clone();
    wrong_body_config.body_lexer_config = None;
    assert!(!a_entry.matches_parent_analysis(&wrong_body_config));
    assert!(load_a.source_point_entry(&wrong_body_config).is_none());
    let mut unavailable = a.clone();
    unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
        environment: "tcl8.6".to_owned(),
        overlay: 1,
    });
    assert!(!a_entry.matches_parent_analysis(&unavailable));
    assert!(load_a.source_point_entry(&unavailable).is_none());
    let mut unavailable = a.clone();
    unavailable.resolved_input = None;
    assert!(!a_entry.matches_parent_analysis(&unavailable));
    assert!(load_a.source_point_entry(&unavailable).is_none());
}

#[test]
fn source_point_unavailable_state_never_becomes_a_namespace_seed() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    for source in [
        "set auto_index(unknown_effect) {source lib.tcl}; unknown_effect; source child.tcl",
        "trace add execution source enter callback; source child.tcl",
        "proc source args {}; source child.tcl",
    ] {
        let result = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.rfind("source child.tcl").unwrap()).unwrap();
        if let Some(load) = original_project_source_load_at(source, &result, offset) {
            assert!(load.source_point_entry(&result).is_none(), "{source}");
        }
    }
}
/// The retained child entry's optimiser unit keeps the source point and
/// grants no native entry, provider or compilation.
fn assert_child_unit_keeps_source_point(
    child_source: &str,
    child: &AnalysisResult,
    entry_a: &tcl_binding::command_binding::OriginalSourcePointEntry,
) {
    let input = child.resolved_input.as_ref().unwrap();
    let unit = child
        .original_optimiser_source_unit(
            child_source,
            input.borrowed_context_registry().commands().facts(),
            None,
        )
        .expect("same retained child entry CU");
    assert_eq!(
        unit.ir_module.source_entry().source_point_entry.as_ref(),
        Some(entry_a)
    );
    assert!(unit.ir_module.source_entry().native_entry.is_none());
    assert!(
        unit.ir_module
            .source_entry()
            .compiled_variable_provider
            .is_none()
    );
    assert_eq!(
        unit.ir_module.source_entry().native_compilation,
        tcl_registry::native_compilation::NativeCompilationContext::default()
    );
    assert_eq!(
        unit.ir_module
            .facts
            .original_native_declaration_body_units
            .len(),
        0
    );
    assert!(
        child
            .original_optimiser_source_unit(
                "proc run {} {WRONG}",
                input.borrowed_context_registry().commands().facts(),
                None
            )
            .is_none()
    );
}

#[test]
fn inherited_source_point_keeps_path_and_actual_ancestor_without_native_grants() {
    crate::install_surfaces();
    let (parent_source, parent_a, load_a) = parent();
    let entry_a = load_a.source_point_entry(&parent_a).unwrap();
    let child_source = "proc run {} {helper}";
    let offset = u32::try_from(child_source.find("helper").unwrap()).unwrap();
    let mut analyser = Analyser::new();
    let child = analyser
        .analyse_with_source_point_entry(child_source, "tcl8.6", &entry_a)
        .expect("authentic inherited source view");
    assert!(entry_a.matches_child_analysis(&child));
    assert!(!entry_a.matches_child_analysis(&parent_a));
    assert!(child.original_completed_command_world().is_none());
    let call =
        tcl_binding::registry_invocation::source_structure::source_original_procedure_call_at(
            child_source,
            &child,
            offset,
        )
        .expect("conditional path-selected parent helper");
    assert!(call.declaration(&child).is_none());
    assert_eq!(
        call.declaration_in_parent(&child, &parent_a)
            .unwrap()
            .name_input()
            .bytes(),
        b"helper"
    );
    let header = call.declaration_in_parent(&child, &parent_a).unwrap();
    assert_eq!(
        &parent_source[header.metadata().body_span.as_range()],
        "return GOOD"
    );
    let declarations = child.original_procedure_declarations().collect::<Vec<_>>();
    assert_eq!(declarations.len(), 1);
    assert!(matches!(
        declarations[0].declaration_site().source.kind(),
        tcl_names::origin::SourceOriginKind::InheritedPoint { .. }
    ));
    let (_, parent_b, load_b) = parent();
    let entry_b = load_b.source_point_entry(&parent_b).unwrap();
    assert_ne!(entry_a, entry_b);
    assert!(call.declaration_in_parent(&child, &parent_b).is_none());
    let second = Analyser::new()
        .analyse_with_source_point_entry(child_source, "tcl8.6", &entry_b)
        .unwrap();
    assert!(call.declaration_in_parent(&second, &parent_a).is_none());
    assert!(!entry_a.matches_child_analysis(&second));
    assert!(entry_b.matches_child_analysis(&second));
    let mut unavailable_child = child.clone();
    unavailable_child.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
        environment: "tcl8.6".to_owned(),
        overlay: 1,
    });
    assert!(!entry_a.matches_child_analysis(&unavailable_child));
    let mut wrong_config_child = child.clone();
    wrong_config_child.body_lexer_config = None;
    assert!(!entry_a.matches_child_analysis(&wrong_config_child));
    assert_child_unit_keeps_source_point(child_source, &child, &entry_a);
    let fresh = analyser.analyse(child_source, "tcl8.6");
    assert!(
        tcl_binding::registry_invocation::source_structure::source_original_procedure_call_at(
            child_source,
            &fresh,
            offset
        )
        .is_none()
    );
    assert!(
        Analyser::new()
            .analyse_with_source_point_entry(child_source, "tcl9.0", &entry_a)
            .is_none()
    );
}

#[test]
fn inherited_source_point_rejoins_transitive_actual_ancestors() {
    crate::install_surfaces();
    let (_, root_parent, load) = parent();
    let entry = load.source_point_entry(&root_parent).unwrap();
    let middle_source = "source leaf.tcl";
    let middle = Analyser::new()
        .analyse_with_source_point_entry(middle_source, "tcl8.6", &entry)
        .unwrap();
    let middle_load = original_project_source_load_at(middle_source, &middle, 0).unwrap();
    let middle_entry = middle_load.source_point_entry(&middle).unwrap();
    let leaf_source = "proc run {} {helper}";
    let leaf = Analyser::new()
        .analyse_with_source_point_entry(leaf_source, "tcl8.6", &middle_entry)
        .unwrap();
    let call =
        tcl_binding::registry_invocation::source_structure::source_original_procedure_call_at(
            leaf_source,
            &leaf,
            u32::try_from(leaf_source.find("helper").unwrap()).unwrap(),
        )
        .unwrap();
    assert_eq!(
        call.declaration_in_parent(&leaf, &root_parent)
            .unwrap()
            .name_input()
            .bytes(),
        b"helper"
    );
    assert!(call.declaration_in_parent(&leaf, &middle).is_none());
    let (_, foreign, _) = parent();
    assert!(call.declaration_in_parent(&leaf, &foreign).is_none());
}

#[test]
fn carried_load_card_cannot_select_a_different_inherited_hook() {
    crate::install_surfaces();
    let outer_a = "namespace eval app {::source parent.tcl}";
    let outer_b = "namespace eval app {proc source args {}; ::source parent.tcl}";
    let make_entry = |source: &str| {
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.find("::source parent.tcl").unwrap()).unwrap();
        original_project_source_load_at(source, &analysis, offset)
            .unwrap()
            .source_point_entry(&analysis)
            .unwrap()
    };
    let entry_a = make_entry(outer_a);
    let entry_b = make_entry(outer_b);
    let source = "source child.tcl";
    let a = Analyser::new()
        .analyse_with_source_point_entry(source, "tcl8.6", &entry_a)
        .unwrap();
    let b = Analyser::new()
        .analyse_with_source_point_entry(source, "tcl8.6", &entry_b)
        .unwrap();
    let load = original_project_source_load_at(source, &a, 0).unwrap();
    assert!(load.source_point_entry(&a).is_some());
    assert!(load.source_point_entry(&b).is_none());
}
#[test]
fn global_source_point_remains_inherited_and_local_publication_is_typed() {
    crate::install_surfaces();
    let parent_source = "source child.tcl";
    let parent = Analyser::new().analyse(parent_source, "tcl8.6");
    let load = original_project_source_load_at(parent_source, &parent, 0).unwrap();
    let point = load.source_point_entry(&parent).unwrap();
    let source = "proc local {} {}; local";
    let child = Analyser::new()
        .analyse_with_source_point_entry(source, "tcl8.6", &point)
        .unwrap();
    let call = child
        .command_invocations
        .iter()
        .find(|invocation| {
            invocation.range.start() == u32::try_from(source.rfind("local").unwrap()).unwrap()
        })
        .unwrap();
    let definition = call
        .resolved_definition
        .as_ref()
        .expect("conditional local declaration reference");
    assert!(matches!(
        definition.allocation().site.source.kind(),
        tcl_names::origin::SourceOriginKind::InheritedPoint { .. }
    ));
    assert!(child.proc_for_definition(definition, source).is_some());
    assert!(
        !definition
            .allocation()
            .matches_source_declaration(source, 0)
    );
    let independently_authored = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        independently_authored
            .proc_for_definition(definition, source)
            .is_none()
    );
}
#[test]
fn source_point_decode_options_remain_unavailable_without_an_ingress_owner() {
    crate::install_surfaces();
    for source in [
        "source -encoding utf-8 child.tcl",
        "source -encoding $encoding child.tcl",
        "source -nopkg child.tcl",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        if let Some(load) = original_project_source_load_at(source, &analysis, 0) {
            assert!(load.source_point_entry(&analysis).is_none(), "{source}");
        }
    }
    let (_, parent, load) = parent();
    let entry = load.source_point_entry(&parent).unwrap();
    assert!(
        entry.obligations().contains(
            &tcl_binding::command_binding::OriginalSourcePointObligation::FileReadAndDecode
        )
    );
}
