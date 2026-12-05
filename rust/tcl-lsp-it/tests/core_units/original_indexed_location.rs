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
use tcl_ide_names::original_indexed_location::OriginalIndexedSourceLocation;
use tcl_ide_workspace::workspace_index::WorkspaceDiagnosticSourceContext;

#[test]
fn original_indexed_variable_locations_require_complete_current_source_and_fact() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-indexed-source-location
    // docs/design/analysis/name-resolution-proofs/original-indexed-source-location.md
    let source = r"namespace eval N {set v\uD800 1; set v\uD801 2}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let context = WorkspaceDiagnosticSourceContext::for_analysis(&analysis).unwrap();
    let row = analysis
        .original_variable_symbols
        .iter()
        .find(|row| {
            row.is_declaration() && row.original_name_input().bytes().ends_with(b"\xed\xa0\x80")
        })
        .expect("an authentic opaque source declaration");
    let first =
        OriginalIndexedSourceLocation::from_variable("file:///first.tcl", &context, row).unwrap();
    let second =
        OriginalIndexedSourceLocation::from_variable("file:///second.tcl", &context, row).unwrap();
    assert_eq!(first.validated_span(source, &analysis), Some(row.span()));
    assert_eq!(second.validated_span(source, &analysis), Some(row.span()));
    assert_ne!(first.uri(), second.uri());
    assert!(first.is_declaration());
    let mut missing = analysis.clone();
    missing
        .original_variable_symbols
        .retain(|candidate| candidate != row);
    assert!(first.validated_span(source, &missing).is_none());
    let mut conflict = analysis.clone();
    conflict.original_variable_symbol_conflicts.push(row.span());
    assert!(first.validated_span(source, &conflict).is_none());
    let changed_source = source.replace("D800", "D802");
    let changed = Analyser::new().analyse(&changed_source, "tcl8.6");
    assert!(first.validated_span(&changed_source, &changed).is_none());
    assert!(first.validated_span(&changed_source, &analysis).is_none());
    let mut changed_config = analysis.clone();
    changed_config
        .body_lexer_config
        .as_mut()
        .unwrap()
        .strict_quoting ^= true;
    assert!(first.validated_span(source, &changed_config).is_none());
}

#[test]
fn original_indexed_namespace_locations_ignore_reports_and_reject_foreign_facts() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-indexed-source-location
    // docs/design/analysis/name-resolution-proofs/original-indexed-source-location.md
    let source = r"namespace eval N\uD800 {}; namespace eval N\uD801 {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let context = WorkspaceDiagnosticSourceContext::for_analysis(&analysis).unwrap();
    let row = analysis
        .namespace_refs
        .iter()
        .find(|row| row.declares)
        .unwrap();
    let captured =
        OriginalIndexedSourceLocation::from_namespace("file:///ns.tcl", &context, row).unwrap();
    let mut reporting = analysis.clone();
    for row in &mut reporting.namespace_refs {
        row.original_name.clear();
        row.qualified_name = "COLLIDING-LABEL".to_owned();
        row.source_span = None;
    }
    assert_eq!(captured.validated_span(source, &reporting), Some(row.span));
    let mut missing = analysis.clone();
    missing.namespace_refs.remove(0);
    assert!(captured.validated_span(source, &missing).is_none());
    let foreign_source = source.replace("D800", "D802");
    let foreign = Analyser::new().analyse(&foreign_source, "tcl8.6");
    let foreign_row = foreign
        .namespace_refs
        .iter()
        .find(|row| row.declares)
        .unwrap();
    let foreign_capture =
        OriginalIndexedSourceLocation::from_namespace("file:///ns.tcl", &context, foreign_row)
            .unwrap();
    assert!(foreign_capture.validated_span(source, &analysis).is_none());
    assert!(
        captured
            .validated_span(source, &AnalysisResult::default())
            .is_none()
    );
}

#[test]
fn original_indexed_locations_reject_changed_registry_with_identical_source_and_config() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-indexed-source-location
    // docs/design/analysis/name-resolution-proofs/original-indexed-source-location.md
    let source = r"namespace eval N\uD800 {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let context = WorkspaceDiagnosticSourceContext::for_analysis(&analysis).unwrap();
    let row = analysis
        .namespace_refs
        .iter()
        .find(|row| row.declares)
        .unwrap();
    let captured =
        OriginalIndexedSourceLocation::from_namespace("file:///registry.tcl", &context, row)
            .unwrap();
    assert_eq!(captured.validated_span(source, &analysis), Some(row.span));
    let retained = analysis.resolved_input.as_ref().unwrap();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "indexed_currency_marker",
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let changed_context = std::sync::Arc::new(
        retained
            .context_registry()
            .with_command_store(std::sync::Arc::new(registry)),
    );
    let changed_input = tcl_model::input::ResolvedAnalysisInput::new(
        retained.analyser_profile(),
        retained.unit_profile(),
        changed_context,
        retained.lexer_config(),
    );
    let changed = Analyser::new()
        .with_resolved_input(changed_input.clone())
        .analyse(source, "tcl8.6");
    let current = WorkspaceDiagnosticSourceContext::for_analysis(&changed).unwrap();
    assert_eq!(context.image(), current.image());
    assert_eq!(context.config(), current.config());
    assert_eq!(context.uses_original_names(), current.uses_original_names());
    assert_ne!(context, current);
    assert!(captured.validated_span(source, &changed).is_none());
    // Equal retained facts cannot replace the independently current store.
    let mut same_facts = analysis.clone();
    same_facts.resolved_input = Some(changed_input);
    assert_eq!(same_facts.namespace_refs, analysis.namespace_refs);
    assert!(captured.validated_span(source, &same_facts).is_none());
    let mut missing = analysis.clone();
    missing.resolved_input = None;
    assert!(WorkspaceDiagnosticSourceContext::for_analysis(&missing).is_none());
    assert!(captured.validated_span(source, &missing).is_none());
}

#[test]
fn original_indexed_implicit_parents_require_current_declaring_geometry() {
    crate::install_surfaces();
    // Implementation contract: naming.editor.original-indexed-source-location
    // docs/design/analysis/name-resolution-proofs/original-indexed-source-location.md
    let source = r"namespace eval N\uD800::child {}; namespace exists N\uD800";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let context = WorkspaceDiagnosticSourceContext::for_analysis(&analysis).unwrap();
    let cursor = u32::try_from(source.rfind("D800").unwrap()).unwrap();
    let std::ops::ControlFlow::Break(Some(parent)) =
        tcl_ide_names::namespace_symbol::select_at_offset(source, &analysis, cursor)
    else {
        panic!("a genuine original implicit parent")
    };
    let row = analysis
        .namespace_refs
        .iter()
        .find(|row| row.declares)
        .unwrap();
    let captured = OriginalIndexedSourceLocation::from_implicit_namespace_parent(
        "file:///parent.tcl",
        &context,
        row,
        &parent,
    )
    .unwrap();
    let span = captured.validated_span(source, &analysis).unwrap();
    assert_eq!(source.get(span.as_range()), Some(r"N\uD800"));
    let mut missing = analysis.clone();
    missing.namespace_refs.clear();
    assert!(captured.validated_span(source, &missing).is_none());
    assert!(
        captured
            .validated_span(&format!("{source}\n"), &analysis)
            .is_none()
    );
}
