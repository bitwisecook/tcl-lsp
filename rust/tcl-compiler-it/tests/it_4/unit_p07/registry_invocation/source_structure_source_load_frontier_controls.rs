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

use tcl_compiler::analyser::types::AnalysisResult; // p07-parent-use
// p07-parent-use
// p07-parent-use
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::registry_invocation::source_structure::*;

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
    let folded = tcl_compiler::auto_path_eval::fold_constant_assignments(&prefix, None);
    let at = load.path_word().unwrap().span().start();
    assert_eq!(folded.lookup_at("::sourceDir", at).as_deref(), Some("/LIB"));
    assert!(folded.lookup_at("::late", at).is_none());
    assert_ne!(folded.exported().len(), 0);
    let too_late = tcl_compiler::auto_path_eval::fold_constant_assignments(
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
    let folded = tcl_compiler::auto_path_eval::fold_constant_assignments(&prefix, None);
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
