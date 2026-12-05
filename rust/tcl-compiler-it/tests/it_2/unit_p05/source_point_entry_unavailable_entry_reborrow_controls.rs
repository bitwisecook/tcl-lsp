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

//! Moved from `tcl-compiler/src/command_binding/source_point_entry.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;

#[test]
fn source_entry_reborrow_refuses_unavailable_ordinary_and_unknown_history() {
    crate::install_surfaces();
    let source = "proc sample {} {puts VALUE}\n";
    let ordinary = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let input = ordinary.resolved_input.as_ref().unwrap().clone();
    let registry = input.borrowed_context_registry().commands();
    let unknown_entry = Arc::from(
        tcl_binding::command_binding::SourceAnalysisEntry::unknown_history_for_test(&input),
    );
    let unknown = tcl_diagnostics::analyser::Analyser::new()
        .with_resolved_input(input.clone())
        .with_source_analysis_entry(unknown_entry)
        .analyse(source, "tcl8.6");
    for (analysis, unknown_history) in [(ordinary, false), (unknown, true)] {
        let entry = analysis
            .original_source_analysis_entry(source, registry.facts(), None)
            .unwrap();
        assert_eq!(entry.options().unknown_entry, unknown_history);
        assert!(entry.options().source_point_entry.is_none());
        let mut unavailable = analysis.clone();
        unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
            environment: "tcl8.6".to_owned(),
            overlay: 1,
        });
        assert!(
            unavailable
                .original_source_analysis_entry(source, registry.facts(), None)
                .is_none()
        );
        let mut wrong_config = analysis.clone();
        wrong_config.body_lexer_config = None;
        assert!(
            wrong_config
                .original_source_analysis_entry(source, registry.facts(), None)
                .is_none()
        );
    }
}
