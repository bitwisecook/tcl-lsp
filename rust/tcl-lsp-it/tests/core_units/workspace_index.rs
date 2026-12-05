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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_workspace::workspace_index::WorkspaceIndex;

fn analyse(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6").clone()
}

#[test]
fn remove_document_drops_its_entries() {
    super::install_surfaces();
    let a = analyse("proc a {} {}\n");
    let b = analyse("proc b {} {}\n");
    let mut index = WorkspaceIndex::new();
    index.add_document("file:///a.tcl", &a);
    index.add_document("file:///b.tcl", &b);
    assert_eq!(index.procs().count(), 2);
    index.remove_document("file:///a.tcl");
    assert_eq!(index.procs().count(), 1);
    assert_eq!(index.procs().next().map(|p| p.name.as_str()), Some("b"));
}

#[test]
fn remove_document_leaves_the_other_documents_alone() {
    super::install_surfaces();
    let a = analyse("proc a {} {}\na\n");
    let b = analyse("proc b {} {}\nb\n");
    let c = analyse("proc c {} {}\nc\n");
    let mut index = WorkspaceIndex::new();
    index.add_document("file:///a.tcl", &a);
    index.add_document("file:///b.tcl", &b);
    index.add_document("file:///c.tcl", &c);
    index.remove_document("file:///b.tcl");
    let names: Vec<&str> = index.procs().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["a", "c"]);
    let call_uris: std::collections::BTreeSet<&str> =
        index.invocations().map(|i| i.uri.as_str()).collect();
    assert_eq!(
        call_uris,
        ["file:///a.tcl", "file:///c.tcl"].into_iter().collect()
    );
    assert_eq!(
        index.document_uris(),
        vec!["file:///a.tcl", "file:///c.tcl"]
    );
}

#[test]
fn re_indexing_a_document_keeps_its_size_and_its_place() {
    super::install_surfaces();
    let a = analyse("proc a {} {}\n");
    let b = analyse("proc b {} {}\n");
    let mut index = WorkspaceIndex::new();
    index.add_document("file:///a.tcl", &a);
    index.add_document("file:///b.tcl", &b);
    for _ in 0..5 {
        index.remove_document("file:///a.tcl");
        index.add_document("file:///a.tcl", &a);
    }
    let names: Vec<&str> = index.procs().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["a", "b"]);
}

#[test]
fn removing_an_unindexed_document_changes_nothing() {
    super::install_surfaces();
    let a = analyse("proc a {} {}\n");
    let mut index = WorkspaceIndex::new();
    index.add_document("file:///a.tcl", &a);
    index.remove_document("file:///never-indexed.tcl");
    assert_eq!(index.procs().count(), 1);
}

#[test]
fn several_views_of_one_document_accumulate_and_drop_together() {
    super::install_surfaces();
    let a = analyse("proc helper {} {}\n");
    let mut index = WorkspaceIndex::new();
    index.add_document("file:///a.tcl", &a);
    index.add_document("file:///a.tcl", &a);
    assert_eq!(index.procs().count(), 2);
    index.remove_document("file:///a.tcl");
    assert_eq!(index.procs().count(), 0);
}

#[test]
fn generation_advances_on_every_mutation() {
    super::install_surfaces();
    let a = analyse("proc helper {} {}\n");
    let mut index = WorkspaceIndex::new();
    let start = index.generation();
    index.add_document("file:///a.tcl", &a);
    let after_add = index.generation();
    assert_ne!(start, after_add, "add_document must bump the generation");
    index.remove_document("file:///a.tcl");
    assert_ne!(
        after_add,
        index.generation(),
        "remove_document must bump the generation",
    );
}

#[test]
fn document_revision_changes_only_with_that_document() {
    super::install_surfaces();
    let a = analyse("proc alpha {} {}\n");
    let b = analyse("proc beta {} {}\n");
    let mut index = WorkspaceIndex::new();
    index.add_document("file:///a.tcl", &a);
    let a_revision = index.document_revision("file:///a.tcl").unwrap();

    index.add_document("file:///b.tcl", &b);
    assert_eq!(
        index.document_revision("file:///a.tcl"),
        Some(a_revision),
        "an unrelated mutation must not invalidate a source snapshot",
    );
    index.replace_document("file:///a.tcl", &a);
    assert_ne!(
        index.document_revision("file:///a.tcl"),
        Some(a_revision),
        "replacing the document must invalidate its source snapshot",
    );
    index.remove_document("file:///a.tcl");
    assert_eq!(index.document_revision("file:///a.tcl"), None);
}

#[test]
fn conditional_revision_removal_preserves_a_newer_replacement() {
    super::install_surfaces();
    let old = analyse("proc old {} {}\n");
    let new = analyse("proc new {} {}\n");
    let mut index = WorkspaceIndex::new();
    let old_revision = index.replace_document_with_revision("file:///a.tcl", &old);
    let new_revision = index.replace_document_with_revision("file:///a.tcl", &new);

    assert!(
        !index.remove_document_if_revision("file:///a.tcl", old_revision),
        "an obsolete publisher must not remove a newer replacement",
    );
    assert_eq!(index.document_revision("file:///a.tcl"), Some(new_revision));
    assert!(index.workspace_command_exists("::new"));
    assert!(!index.workspace_command_exists("::old"));
    assert!(index.remove_document_if_revision("file:///a.tcl", new_revision));
    assert!(!index.contains_document("file:///a.tcl"));
}

#[test]
fn document_revision_survives_slot_reuse_aba_1854() {
    super::install_surfaces();
    let a = analyse("proc alpha {} {}\n");
    let b = analyse("proc beta {} {}\n");
    let mut index = WorkspaceIndex::new();
    index.add_document("file:///a.tcl", &a);
    let old_revision = index.document_revision("file:///a.tcl").unwrap();

    index.remove_document("file:///a.tcl");
    index.add_document("file:///b.tcl", &b);
    index.add_document("file:///a.tcl", &a);

    assert_ne!(
        index.document_revision("file:///a.tcl"),
        Some(old_revision),
        "re-adding a URI must not recycle its old token after slot churn",
    );
}

#[test]
fn remove_document_drops_invocations_too() {
    super::install_surfaces();
    let a = analyse("helper\n");
    let mut index = WorkspaceIndex::new();
    index.add_document("file:///a.tcl", &a);
    assert!(index.invocations().next().is_some());
    index.remove_document("file:///a.tcl");
    assert!(index.invocations().next().is_none());
}

fn analyse_as(source: &str, dialect: &'static tcl_dialect::DialectProfile) -> AnalysisResult {
    Analyser::new().analyse(source, dialect.name).clone()
}

mod logical_cross_document_class_member_tests;

mod logical_class_navigation_candidate_tests;

mod logical_indexed_variable_location_tests;

mod logical_navigation_candidate_tests;

mod logical_indexed_namespace_locations_tests;

mod logical_namespace_request_symbol_tests;

mod logical_indexed_declaration_membership_tests;

mod logical_self_member_source_tests;

mod logical_library_input_correspondence_tests;

mod retained_logical_call_membership_tests;

mod selected_import_export_policy_tests;

mod logical_variable_input_correspondence_tests;

mod class_dispatch;

mod import_lifecycle;

mod import_resolution;

mod declarations;

mod symbol_occurrences;

mod import_conflicts;

mod load_order;

mod command_settlement;

mod original_namespace_export_index_tests;

mod wildcard_index;

mod original_settlement_transport_tests;

mod typed_variable_source_index_tests;

mod shared_import_pattern_classification_tests;

mod retained_store_consumer_tests;

mod source_views;

mod forced_import_shadow;

mod original_source_order_transport_tests;
