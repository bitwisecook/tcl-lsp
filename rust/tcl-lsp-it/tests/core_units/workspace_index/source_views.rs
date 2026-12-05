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

#[test]
fn original_source_view_capture_keeps_unavailable_context_terminal() {
    super::super::install_surfaces();
    let source = "proc sample {} {return VALUE}\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let uri = "file:///source.tcl";
    let context = |analysis: &AnalysisResult| {
        WorkspaceIndex::from_documents([(uri, analysis)])
            .diagnostic_source_context(uri)
            .is_some()
    };
    assert!(context(&analysis));
    let mut unavailable = analysis.clone();
    unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
        environment: "tcl8.6".to_owned(),
        overlay: 1,
    });
    assert!(!context(&unavailable));
    let mut no_input = analysis.clone();
    no_input.resolved_input = None;
    assert!(!context(&no_input));
    let mut wrong_config = analysis;
    wrong_config.body_lexer_config = None;
    assert!(!context(&wrong_config));
}

#[test]
fn indexed_order_context_is_replaced_and_missing_full_input_remains_unknown() {
    super::super::install_surfaces();
    let source = "set original 1\nset second 2\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let uri = "file:///order-currency.tcl";
    let mut index = WorkspaceIndex::from_documents([(uri, &analysis)]);
    assert!(index.diagnostic_source_context(uri).is_some());
    let mut stale = analysis.clone();
    stale.body_lexer_config.as_mut().unwrap().strict_quoting ^= true;
    index.replace_document(uri, &stale);
    assert!(index.diagnostic_source_context(uri).is_none());
    index.remove_document(uri);
    assert!(index.diagnostic_source_context(uri).is_none());
    index.add_document(uri, &analysis);
    assert!(index.diagnostic_source_context(uri).is_some());
}

#[test]
fn indexed_registry_borrow_rejects_foreign_input_and_cleared_slot() {
    super::super::install_surfaces();
    let source = "proc p {} {}; p";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let uri = "file:///source.tcl";
    let mut index = WorkspaceIndex::from_documents([(uri, &analysis)]);
    assert!(index.diagnostic_source_context(uri).is_some());
    index.remove_document(uri);
    index.add_document("file:///reused.tcl", &AnalysisResult::default());
    assert!(
        index
            .diagnostic_source_context("file:///reused.tcl")
            .is_none()
    );
    assert!(index.diagnostic_source_context(uri).is_none());
}

#[test]
fn indexed_document_releases_its_analysis_binding_realm() {
    super::super::install_surfaces();
    // The index retains a row per workspace file; a row holding the analysis
    // realm would keep that file's complete bindings alive.
    let source = "set dir [file dirname [info script]]\n\
                  source [file join $dir child.tcl]\n\
                  proc sample {} {return VALUE}\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(!analysis.path_constant_assignments.is_empty());
    let realm = std::sync::Arc::downgrade(
        tcl_binding::command_binding::body_report::BodyReport::retained_command_realm_arc(
            &analysis,
        )
        .unwrap(),
    );
    let uri = "file:///parent.tcl";
    let index = WorkspaceIndex::from_documents([(uri, &analysis)]);
    assert!(index.sources().any(|row| row.uri == uri));
    drop(analysis);
    assert!(
        realm.upgrade().is_none(),
        "the index retains the analysis realm"
    );
    assert!(index.contains_document(uri));
}
