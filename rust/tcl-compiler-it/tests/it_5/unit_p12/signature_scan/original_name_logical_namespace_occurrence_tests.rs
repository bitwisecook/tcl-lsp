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

//! Moved from `tcl-compiler/src/signature_scan/original_name.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::signature_scan::original_name::*;
use tcl_diagnostics::analyser::state::Analyser;
use tcl_lexer::SourceImage;

#[test]
fn namespace_source_occurrence_requires_the_actual_role_scope_and_ensure() {
    crate::install_surfaces();
    let source = "namespace eval ::A {}; namespace exists ::A";
    let analysis = Analyser::new().analyse(source, "tcl");
    let declaration = analysis
        .namespace_refs
        .iter()
        .find(|row| row.declares)
        .unwrap();
    let captured = LogicalSourceNamespaceOccurrence::capture(&analysis, declaration).unwrap();
    assert!(captured.is_current(&analysis));
    assert_eq!(captured.image(), &SourceImage::document(source));
    let mut reporting = analysis.clone();
    for row in &mut reporting.namespace_refs {
        row.original_name = "OTHER".to_owned();
        row.qualified_name = "OTHER".to_owned();
        row.source_span = None;
    }
    assert!(captured.is_current(&reporting));
    let mut wrong_declaration = analysis.clone();
    let reference_span = {
        let reference = wrong_declaration
            .namespace_refs
            .iter_mut()
            .find(|row| !row.declares)
            .unwrap();
        reference.declares = true;
        reference.span
    };
    let reference = wrong_declaration
        .namespace_refs
        .iter()
        .find(|row| row.span == reference_span)
        .unwrap();
    assert!(LogicalSourceNamespaceOccurrence::capture(&wrong_declaration, reference).is_none());
    let mut no_scope = analysis.clone();
    no_scope.namespace_refs[0].source_context = None;
    assert!(
        LogicalSourceNamespaceOccurrence::capture(&no_scope, &no_scope.namespace_refs[0]).is_none()
    );
    let changed = Analyser::new().analyse("namespace eval ::B {}", "tcl");
    assert!(!captured.is_current(&changed));
}
