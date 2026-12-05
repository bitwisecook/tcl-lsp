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

//! Moved from `tcl-compiler/src/registry_invocation/source_structure/source_load/frontier.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::types::AnalysisResult; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_binding::registry_invocation::source_structure::*;
use tcl_diagnostics::analyser::state::Analyser;
use tcl_diagnostics::auto_path_eval::{ConditionalRegionPathInventory, SourceCutPathAdvice};

fn load(source: &str, parent: &AnalysisResult, text: &str) -> OriginalProjectSourceLoad {
    original_project_source_load_at(
        source,
        parent,
        u32::try_from(source.find(text).unwrap()).unwrap(),
    )
    .unwrap()
}
fn expect_association(frontier: OriginalProjectSourceFrontier) -> OriginalProjectSourceAssociation {
    let OriginalProjectSourceFrontier::ConditionalAssociation(association) = frontier else {
        panic!("genuine declared/deferred body association required: {frontier:?}");
    };
    association
}
fn expect_cut(frontier: OriginalProjectSourceFrontier) -> OriginalProjectSourceCurrentCut {
    let OriginalProjectSourceFrontier::CurrentCut(cut) = frontier else {
        panic!("genuine finite kernel cut required: {frontier:?}");
    };
    cut
}

#[test]
fn path_prefix_is_cut_before_the_actual_head_and_refuses_foreign_owner() {
    crate::install_surfaces();
    let source = "set ::sourceDir /LIB; source child.tcl; set ::late LATE";
    let parent = Analyser::new().analyse(source, "tcl8.6");
    let load = load(source, &parent, "source child");
    let cut = expect_cut(load.frontier(&parent));
    let prefix = cut.path_advice_before_handler(&parent).unwrap();
    let folded = tcl_diagnostics::auto_path_eval::fold_constant_assignments(&prefix, None);
    let at = load.path_word().unwrap().span().start();
    assert_eq!(folded.lookup_at("::sourceDir", at).as_deref(), Some("/LIB"));
    assert!(folded.lookup_at("::late", at).is_none());
    assert_ne!(folded.exported().len(), 0);
    let too_late = tcl_diagnostics::auto_path_eval::fold_constant_assignments(
        &parent.path_constant_assignments.before(at),
        None,
    );
    assert_eq!(
        too_late.exported().len(),
        0,
        "operand offset includes own SourceLoad barrier"
    );
    let foreign = Analyser::new().analyse(source, "tcl8.6");
    assert!(cut.path_advice_before_handler(&foreign).is_none());
    let mut changed = parent.clone();
    changed.body_lexer_config = None;
    assert!(cut.path_advice_before_handler(&changed).is_none());
}

#[test]
fn inherited_path_prefix_retains_exact_source_namespace_home() {
    crate::install_surfaces();
    let source = "namespace eval app {source child.tcl}";
    let parent = Analyser::new().analyse(source, "tcl8.6");
    let first = load(source, &parent, "source child");
    let cut = expect_cut(first.frontier(&parent));
    let child_source = "set local LOCAL; set ::global GLOBAL; source leaf.tcl";
    let child = Analyser::new()
        .analyse_with_source_point_entry(child_source, "tcl8.6", cut.point())
        .unwrap();
    let leaf = load(child_source, &child, "source leaf");
    let leaf_cut = expect_cut(leaf.frontier(&child));
    let prefix = leaf_cut.path_advice_before_handler(&child).unwrap();
    let folded = tcl_diagnostics::auto_path_eval::fold_constant_assignments(&prefix, None);
    let at = leaf.path_word().unwrap().span().start();
    assert_eq!(folded.lookup_at("local", at).as_deref(), Some("LOCAL"));
    assert_eq!(
        folded.lookup_at("::app::local", at).as_deref(),
        Some("LOCAL")
    );
    assert!(folded.lookup_at("::local", at).is_none());
    assert_eq!(folded.lookup_at("::global", at).as_deref(), Some("GLOBAL"));
}

#[test]
fn finite_root_and_namespace_cuts_retain_actual_kernel_plans() {
    crate::install_surfaces();
    for source in [
        "source child.tcl\n",
        "namespace eval ::app {source child.tcl}\n",
    ] {
        let parent = Analyser::new().analyse(source, "tcl8.6");
        let load = load(source, &parent, "source child");
        let cut = expect_cut(load.frontier(&parent));
        assert!(cut.matches_parent_analysis(&parent));
        assert!(cut.point().matches_parent_analysis(&parent));
        assert_eq!(cut.source_load(), &load);
        let mut unavailable = parent.clone();
        unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
            environment: "tcl8.6".to_owned(),
            overlay: 1,
        });
        assert!(!cut.matches_parent_analysis(&unavailable));
        assert!(matches!(
            load.frontier(&unavailable),
            OriginalProjectSourceFrontier::Unknown
        ));
        let mut changed = parent.clone();
        changed.body_lexer_config = None;
        assert!(!cut.matches_parent_analysis(&changed));
        changed = parent.clone();
        changed.resolved_input = None;
        assert!(!cut.matches_parent_analysis(&changed));
        assert_eq!(
            load.frontier(&parent),
            OriginalProjectSourceFrontier::CurrentCut(cut)
        );
    }
}

#[test]
fn association_receipts_refuse_foreign_parent_and_unavailable_or_changed_input() {
    crate::install_surfaces();
    let source = "proc load_optional {} {source optional.tcl}\n";
    let parent = Analyser::new().analyse(source, "tcl8.6");
    let load = load(source, &parent, "source optional");
    let association = expect_association(load.frontier(&parent));
    let foreign = Analyser::new().analyse(source, "tcl8.6");
    let foreign_load = original_project_source_load_at(
        source,
        &foreign,
        u32::try_from(source.find("source optional").unwrap()).unwrap(),
    )
    .unwrap();
    let foreign_receipt = expect_association(foreign_load.frontier(&foreign));
    assert!(foreign_receipt.matches_parent_analysis(&foreign));
    assert!(!association.matches_parent_analysis(&foreign));
    assert!(!foreign_receipt.matches_parent_analysis(&parent));
    assert_ne!(association, foreign_receipt);
    let mut unavailable = parent.clone();
    unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
        environment: "tcl8.6".to_owned(),
        overlay: 1,
    });
    assert!(!association.matches_parent_analysis(&unavailable));
    assert!(matches!(
        load.frontier(&unavailable),
        OriginalProjectSourceFrontier::Unknown
    ));
    let mut changed = parent.clone();
    changed.body_lexer_config = None;
    assert!(!association.matches_parent_analysis(&changed));
    changed = parent.clone();
    changed.resolved_input = None;
    assert!(!association.matches_parent_analysis(&changed));
}

#[test]
fn unsupported_decode_dynamic_path_and_later_held_load_remain_unknown() {
    crate::install_surfaces();
    for (source, target) in [
        ("source -encoding utf-8 child.tcl\n", "source -encoding"),
        ("source $runtimePath\n", "source $runtimePath"),
        ("source first.tcl\nsource second.tcl\n", "source second"),
    ] {
        let parent = Analyser::new().analyse(source, "tcl8.6");
        let load = load(source, &parent, target);
        assert!(
            matches!(
                load.frontier(&parent),
                OriginalProjectSourceFrontier::Unknown
            ),
            "{source}"
        );
    }
}

#[test]
fn independently_selected_enclosing_body_is_not_an_association_only_frontier() {
    crate::install_surfaces();
    let source = "proc load_optional {} {source optional.tcl}\nload_optional\n";
    let parent = Analyser::new().analyse(source, "tcl8.6");
    let load = load(source, &parent, "source optional");
    assert!(matches!(
        load.frontier(&parent),
        OriginalProjectSourceFrontier::Unknown
    ));
}

fn assert_unknown_retained_frontier(frontier: &OriginalProjectSourceFrontier) {
    assert!(matches!(frontier, OriginalProjectSourceFrontier::Unknown));
}

fn assert_foreign_frontier_keeps_its_own_region(
    parent: &tcl_diagnostics::analyser::AnalysisResult,
    first: &OriginalProjectSourceLoad,
    later: &OriginalProjectSourceLoad,
    first_cut: &OriginalProjectSourceCurrentCut,
    region: &tcl_binding::command_binding::OriginalSourceConditionalRegion,
) {
    let foreign_child = Analyser::new()
        .analyse_with_source_point_entry("", "tcl8.6", first_cut.point())
        .unwrap();
    let foreign_continuation = first
        .conditional_continuation(parent, &foreign_child)
        .unwrap();
    let foreign_chain = foreign_continuation
        .source_regions(parent, &foreign_child)
        .unwrap();
    let foreign_region = foreign_chain.regions().first().unwrap();
    let foreign_view = Analyser::new()
        .analyse_source_region(foreign_region, parent, &foreign_child)
        .unwrap();
    assert!(
        foreign_region
            .reissued_source_frontier(parent, later, &foreign_view)
            .is_some()
    );
    assert!(
        region
            .reissued_source_frontier(parent, later, &foreign_view)
            .is_none()
    );
}

#[test]
fn region_path_inventory_uses_only_its_actual_remaining_commands() {
    crate::install_surfaces();
    let source = "set ::before ROOT; source first.tcl; set ::regionValue SUFFIX; source second.tcl";
    let parent = Analyser::new().analyse(source, "tcl8.6");
    let first = load(source, &parent, "source first");
    let cut = expect_cut(first.frontier(&parent));
    let child = Analyser::new()
        .analyse_with_source_point_entry("", "tcl8.6", cut.point())
        .unwrap();
    let continuation = first.conditional_continuation(&parent, &child).unwrap();
    let chain = continuation.source_regions(&parent, &child).unwrap();
    let region = chain.regions().first().unwrap();
    let view = Analyser::new()
        .analyse_source_region(region, &parent, &child)
        .unwrap();
    let inventory = region.path_inventory(&view).unwrap();
    let folded = tcl_diagnostics::auto_path_eval::fold_constant_assignments(&inventory, None);
    let at = u32::try_from(source.find("source second").unwrap()).unwrap() - 1;
    assert_eq!(
        folded.lookup_at("::regionValue", at).as_deref(),
        Some("SUFFIX")
    );
    assert!(folded.lookup_at("::before", at).is_none());
    assert!(region.path_inventory(&parent).is_none());
    assert!(tcl_binding::command_binding::body_report::current_analysis(source, &view).is_none());
}

#[test]
fn declared_procedure_and_deferred_package_body_keep_conditional_association_debts() {
    crate::install_surfaces();
    for source in [
        "proc load_optional {} {source optional.tcl}\nproc local {} {}\nlocal\n",
        "package ifneeded Optional 1.0 {source optional.tcl}\nproc local {} {}\nlocal\n",
    ] {
        let parent = Analyser::new().analyse(source, "tcl8.6");
        let load = load(source, &parent, "source optional");
        let association = expect_association(load.frontier(&parent));
        assert!(association.matches_parent_analysis(&parent));
        assert_eq!(association.source_load(), &load);
        assert_eq!(
            association.source_load().literal_path().as_deref(),
            Some("optional.tcl")
        );
        assert_ne!(association.source_advice().obligations().len(), 0);
        assert_eq!(
            load.frontier(&parent),
            OriginalProjectSourceFrontier::ConditionalAssociation(association)
        );
    }
}

#[test]
fn whole_scope_join_refuses_a_region_view_but_keeps_full_child_views() {
    crate::install_surfaces();
    let source = "source first.tcl; source second.tcl";
    let parent = Analyser::new().analyse(source, "tcl8.6");
    assert!(tcl_binding::command_binding::body_report::current_analysis(source, &parent).is_some());
    let first = load(source, &parent, "source first");
    let cut = expect_cut(first.frontier(&parent));
    let child = Analyser::new()
        .analyse_with_source_point_entry("", "tcl8.6", cut.point())
        .unwrap();
    assert!(tcl_binding::command_binding::body_report::current_analysis("", &child).is_some());
    let continuation = first.conditional_continuation(&parent, &child).unwrap();
    let chain = continuation.source_regions(&parent, &child).unwrap();
    let region = chain.regions().first().unwrap();
    let view = Analyser::new()
        .analyse_source_region(region, &parent, &child)
        .unwrap();
    assert!(region.matches_region_analysis(&view));
    assert!(tcl_binding::command_binding::body_report::current_analysis(source, &view).is_none());
    // Image matching remains available to genuine region-specific APIs.
    let input = view.resolved_input.as_ref().unwrap();
    assert!(view.matches_original_source_image(
        &tcl_lexer::SourceImage::document(source),
        input.lexer_config()
    ));
}

#[test]
fn replayed_frontier_transfers_only_the_exact_prefix_command_debt() {
    crate::install_surfaces();
    for source in [
        "source first.tcl; source second.tcl; source third.tcl",
        "namespace eval ::app {source first.tcl; source second.tcl; source third.tcl}",
    ] {
        let parent = Analyser::new().analyse(source, "tcl8.6");
        let first = load(source, &parent, "source first");
        let later = load(source, &parent, "source second");
        assert!(matches!(
            later.frontier(&parent),
            OriginalProjectSourceFrontier::Unknown
        ));
        let first_cut = expect_cut(first.frontier(&parent));
        let child = Analyser::new()
            .analyse_with_source_point_entry("", "tcl8.6", first_cut.point())
            .unwrap();
        let continuation = first.conditional_continuation(&parent, &child).unwrap();
        let chain = continuation.source_regions(&parent, &child).unwrap();
        let region = chain.regions().first().unwrap();
        let view = Analyser::new()
            .analyse_source_region(region, &parent, &child)
            .unwrap();
        let (reissued_load, replayed) = region
            .reissued_source_frontier(&parent, &later, &view)
            .unwrap();
        let replayed = expect_cut(replayed);
        assert_eq!(replayed.source_load(), &reissued_load);
        let third = load(source, &parent, "source third");
        let (held_third, held_frontier) = region
            .reissued_source_frontier(&parent, &third, &view)
            .unwrap();
        assert_unknown_retained_frontier(&held_frontier);
        let second_child = Analyser::new()
            .analyse_with_source_point_entry("", "tcl8.6", replayed.point())
            .unwrap();
        let second_continuation = reissued_load
            .conditional_continuation(&view, &second_child)
            .unwrap();
        let second_chain = second_continuation
            .source_regions(&view, &second_child)
            .unwrap();
        let second_region = second_chain.regions().first().unwrap();
        let second_view = Analyser::new()
            .analyse_source_region(second_region, &view, &second_child)
            .unwrap();
        let (_, third_frontier) = second_region
            .reissued_source_frontier(&view, &held_third, &second_view)
            .unwrap();
        assert!(expect_cut(third_frontier).matches_parent_analysis(&second_view));
        // An ancestor prefix cannot bypass the genuine intermediate owner.
        assert!(
            second_region
                .reissued_source_frontier(&parent, &third, &second_view)
                .is_none()
        );
        assert!(replayed.matches_parent_analysis(&view));
        assert_eq!(
            replayed.source_load().literal_path().as_deref(),
            Some("second.tcl")
        );
        assert!(
            region
                .reissued_source_frontier(&parent, &first, &view)
                .is_none()
        );
        let foreign = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            region
                .reissued_source_frontier(&foreign, &later, &view)
                .is_none()
        );
        let mut unavailable = parent.clone();
        unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
            environment: "tcl8.6".to_owned(),
            overlay: 1,
        });
        assert!(
            region
                .reissued_source_frontier(&unavailable, &later, &view)
                .is_none()
        );
        let mut unavailable_view = view.clone();
        unavailable_view.analysis_context_unavailable =
            unavailable.analysis_context_unavailable.clone();
        assert!(
            region
                .reissued_source_frontier(&parent, &later, &unavailable_view)
                .is_none()
        );
        assert_foreign_frontier_keeps_its_own_region(&parent, &first, &later, &first_cut, region);
    }
}

#[test]
fn region_cut_rejoins_the_exact_view_and_refuses_equal_byte_foreign_region() {
    crate::install_surfaces();
    let source = "source first.tcl; source second.tcl";
    let parent = Analyser::new().analyse(source, "tcl8.6");
    let first = load(source, &parent, "source first");
    let first_cut = expect_cut(first.frontier(&parent));
    let child = Analyser::new()
        .analyse_with_source_point_entry("", "tcl8.6", first_cut.point())
        .unwrap();
    let continuation = first.conditional_continuation(&parent, &child).unwrap();
    let chain = continuation.source_regions(&parent, &child).unwrap();
    assert_eq!(chain.regions().len(), 1);
    let region = &chain.regions()[0];
    let view = Analyser::new()
        .analyse_source_region(region, &parent, &child)
        .unwrap();
    let second = load(source, &view, "source second");
    let second_cut = expect_cut(second.frontier(&view));
    assert!(second_cut.matches_parent_analysis(&view));
    assert!(!second_cut.matches_parent_analysis(&parent));
    assert!(matches!(
        first.frontier(&view),
        OriginalProjectSourceFrontier::Unknown
    ));
    let foreign_child = Analyser::new()
        .analyse_with_source_point_entry("", "tcl8.6", first_cut.point())
        .unwrap();
    let foreign_continuation = first
        .conditional_continuation(&parent, &foreign_child)
        .unwrap();
    let foreign_chain = foreign_continuation
        .source_regions(&parent, &foreign_child)
        .unwrap();
    let foreign_region = &foreign_chain.regions()[0];
    let foreign_view = Analyser::new()
        .analyse_source_region(foreign_region, &parent, &foreign_child)
        .unwrap();
    assert!(foreign_region.matches_region_analysis(&foreign_view));
    assert!(!second_cut.matches_parent_analysis(&foreign_view));
}
