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
use tcl_ide_names::namespace_import::ExportVerdict;
use tcl_ide_names::source_graph::RunPoint;
use tcl_ide_workspace::workspace_index::CallSite;
use tcl_lexer::LineIndex;
fn test_resolve(
    parent_uri: &str,
    _raw_path: &str,
    expression: Option<&tcl_diagnostics::auto_path_eval::OriginalSourcePathExpression>,
    source_offset: u32,
    raw_constants: &tcl_diagnostics::auto_path_eval::PathConstantAssignments,
    imported: &tcl_diagnostics::auto_path_eval::FoldedPathConstants,
) -> Option<String> {
    let parent = parent_uri.strip_prefix("file://")?;
    let dir = std::path::Path::new(parent).parent()?;
    let expression = expression?;
    if !expression.matches_assignments(raw_constants)
        || expression.source_span().start() > source_offset
        || source_offset >= expression.source_span().end()
    {
        return None;
    }
    let constants = tcl_diagnostics::auto_path_eval::fold_constant_assignments_with_imports(
        raw_constants,
        Some(parent),
        imported,
    );
    let raw = expression.evaluate(Some(parent), &|name| {
        tcl_diagnostics::auto_path_eval::PathConstantLookup::path_constant(
            &constants.at(source_offset),
            name,
        )
    })?;
    let child = tcl_ide_workspace::source_graph::resolve_under(dir, &raw);
    Some(format!("file://{}", child.display()))
}

/// The server's constant folder, in miniature — the counterpart of
/// [`test_resolve`], same URI-to-path convention.
fn test_fold(
    uri: &str,
    writes: &tcl_diagnostics::auto_path_eval::PathConstantAssignments,
    imported: &tcl_diagnostics::auto_path_eval::FoldedPathConstants,
) -> tcl_diagnostics::auto_path_eval::FoldedPathConstants {
    let path = uri.strip_prefix("file://");
    tcl_diagnostics::auto_path_eval::fold_constant_assignments_with_imports(writes, path, imported)
}

/// An index over `documents` with the `source`-path resolver installed —
/// the shape the real server builds ([`WorkspaceIndex::set_source_resolver`]).
fn sourced_index<'a>(
    documents: impl IntoIterator<Item = (&'a str, &'a AnalysisResult)>,
) -> WorkspaceIndex {
    let mut index = WorkspaceIndex::new();
    index.set_source_resolver(test_resolve, test_fold);
    for (uri, analysis) in documents {
        index.add_document(uri, analysis);
    }
    index
}

// Both tiers on the two-file `namespace import -force` shadow.
//
// `MAIN` below is one document, byte-for-byte identical in every test of
// this group. What changes is the *rest of the program*, and with it the
// correct answer — which is exactly why the single-document tier needed a
// whole-program export oracle. Oracle transcript (tclsh 8.6.14 and 9.0.4,
// byte-identical), running `MAIN` from a loader that does or does not also
// source the `namespace export helper`:
//
//   with the export sourced first: call -> SRC    origin -> ::src::helper
//   with nothing exporting it:     call -> LOCAL  origin -> ::app::helper

/// The pinned two-file shape's main document.
const MAIN: &str = "namespace eval src {\n    proc helper {} { return SRC }\n    proc other {} { return O }\n    namespace export other\n}\nnamespace eval app {\n    proc helper {} { return LOCAL }\n}\nnamespace eval app {\n    namespace import -force ::src::*\n}\nnamespace eval app {\n    helper\n}\n";

/// What each tier says about the `helper` call at the end of [`MAIN`],
/// given the rest of the program.
///
/// Returns `(in-document target, cross-document target)`, where a tier's
/// "target" is the qualified name the call reaches: the local definition
/// when the `-force` import bound nothing, the import's source when it
/// did, and `None` when the tier cannot say. The two are computed
/// independently — the single-document resolver over `MAIN`'s own analysis
/// plus the index's export oracle, and the workspace's own
/// [`WorkspaceIndex::resolve_wildcard_import`] — so agreeing is a real
/// result and not a tautology.
fn both_tiers_on_main(others: &[(&str, &AnalysisResult)]) -> (Option<String>, Option<String>) {
    let main = analyse(MAIN);
    let mut index = WorkspaceIndex::new();
    index.set_source_resolver(test_resolve, test_fold);
    index.add_document("file:///main.tcl", &main);
    for (uri, analysis) in others {
        index.add_document(uri, analysis);
    }
    let call = u32::try_from(MAIN.rfind("    helper\n").expect("call present") + 4)
        .expect("tiny test source");
    let candidates =
        tcl_syntax::naming::command_resolution_candidates("::app", &[] as &[String], "helper");

    let exports = index.export_snapshot();
    let line_index = LineIndex::new(MAIN);
    let position = line_index.position_at_utf16(call, MAIN);
    let ranges = tcl_ide_nav::definition::definition_with(
        MAIN,
        position.line,
        position.character.get(),
        &main,
        Some(tcl_ide_names::call_resolution::ProgramExports {
            uri: "file:///main.tcl",
            oracle: exports.as_ref(),
        }),
    );
    let in_document = main
        .all_procs
        .values()
        .find(|proc_def| {
            ranges.contains(&tcl_ide_model::positions::span_to_range(
                MAIN,
                &line_index,
                proc_def.name_span,
            ))
        })
        .map(|proc_def| proc_def.qualified_name.clone());

    // The cross-document tier answers the import question; when no import
    // is live the call reaches whatever the workspace defines under the
    // first candidate, which is the local proc.
    let cross_document = index
        .resolve_wildcard_import(
            "helper",
            &candidates,
            CallSite {
                uri: "file:///main.tcl",
                at: call,
                enclosing_body: main.innermost_definition_body_span(call),
            },
        )
        .or_else(|| {
            candidates
                .iter()
                .find(|c| index.workspace_command_exists(c))
                .cloned()
        });
    (in_document, cross_document)
}

#[test]
fn both_tiers_shadow_when_another_file_holds_the_covering_export() {
    super::super::install_surfaces();
    // TP (CRITICAL) — the export that decides it lives in `exports.tcl`.
    // Oracle: SRC / `::src::helper`.
    let exports = analyse("namespace eval src {\n    namespace export helper\n}\n");
    let loader = analyse("source exports.tcl\nsource main.tcl\n");
    let (in_document, cross_document) = both_tiers_on_main(&[
        ("file:///exports.tcl", &exports),
        ("file:///loader.tcl", &loader),
    ]);
    assert_eq!(in_document.as_deref(), Some("::src::helper"));
    assert_eq!(
        in_document, cross_document,
        "the two tiers must reach the same command",
    );
}

#[test]
fn both_tiers_keep_the_local_when_the_whole_program_exports_nothing() {
    super::super::install_surfaces();
    // TN, byte-identical `MAIN` — nothing anywhere exports `helper`, so
    // the `-force` import binds only `other` and the local definition
    // survives. Oracle: LOCAL / `::app::helper`.
    let unrelated = analyse("namespace eval other {\n    proc q {} {}\n}\n");
    let (in_document, cross_document) =
        both_tiers_on_main(&[("file:///unrelated.tcl", &unrelated)]);
    assert_eq!(in_document.as_deref(), Some("::app::helper"));
    assert_eq!(
        in_document, cross_document,
        "the two tiers must reach the same command",
    );
}

#[test]
fn both_tiers_shadow_when_the_source_namespace_is_wholly_in_another_file() {
    super::super::install_surfaces();
    // TP — the third oracle shape: `::src`'s procs *and* its export are
    // elsewhere, so this document sees only the `-force` import and the
    // local proc it deletes. Oracle: SRC / `::src::helper`.
    let main = analyse(WHOLLY_FOREIGN);
    let lib = analyse(
        "namespace eval src {\n    proc helper {} { return SRC }\n    namespace export helper\n}\n",
    );
    let mut index = WorkspaceIndex::new();
    index.add_document("file:///main.tcl", &main);
    index.add_document("file:///lib.tcl", &lib);
    let call = u32::try_from(WHOLLY_FOREIGN.rfind("    helper\n").expect("call present") + 4)
        .expect("tiny test source");
    let candidates =
        tcl_syntax::naming::command_resolution_candidates("::app", &[] as &[String], "helper");
    let exports = index.export_snapshot();
    // In-document: the source is in no local table, so the resolver cannot
    // *name* the target — but it must refuse to answer with the local
    // definition the import deleted, which is the abstention the shadow
    // gate exists for.
    let ctx = tcl_ide_names::call_resolution::CallResolution::document_only().in_program(
        tcl_ide_names::call_resolution::ProgramExports {
            uri: "file:///main.tcl",
            oracle: exports.as_ref(),
        },
    );
    assert!(tcl_ide_names::call_resolution::forced_import_shadows_call(
        &main,
        ctx,
        "helper",
        &candidates,
        call,
    ));
    let position = LineIndex::new(WHOLLY_FOREIGN).position_at_utf16(call, WHOLLY_FOREIGN);
    assert!(
        tcl_ide_nav::definition::definition_with(
            WHOLLY_FOREIGN,
            position.line,
            position.character.get(),
            &main,
            Some(tcl_ide_names::call_resolution::ProgramExports {
                uri: "file:///main.tcl",
                oracle: exports.as_ref()
            })
        )
        .is_empty(),
        "the deleted local definition must not be the answer"
    );
    // …and the cross-document tier supplies the name.
    assert_eq!(
        index.resolve_wildcard_import(
            "helper",
            &candidates,
            CallSite {
                uri: "file:///main.tcl",
                at: call,
                enclosing_body: main.innermost_definition_body_span(call),
            },
        ),
        Some("::src::helper".to_owned()),
    );
}

/// The `-force` shape whose source namespace is wholly in another file.
const WHOLLY_FOREIGN: &str = "namespace eval app {\n    proc helper {} { return LOCAL }\n}\nnamespace eval app {\n    namespace import -force ::src::*\n}\nnamespace eval app {\n    helper\n}\n";

#[test]
fn the_settled_call_moves_to_the_import_source_when_the_shadow_is_live() {
    super::super::install_surfaces();
    // The same fact on the *settle* path find-references reads: a
    // candidate naming the command a `-force` import deleted must not
    // settle the call, or find-references files it under a definition
    // go-to-definition no longer answers with.
    let exports = analyse("namespace eval src {\n    namespace export helper\n}\n");
    let main = analyse(MAIN);
    let loader = analyse("source exports.tcl\nsource main.tcl\n");
    let index = sourced_index([
        ("file:///main.tcl", &main),
        ("file:///exports.tcl", &exports),
        ("file:///loader.tcl", &loader),
    ]);
    assert_eq!(
        index
            .linked_invocations_of("::src::helper", "file:///exports.tcl")
            .len(),
        1,
        "the shadowed call is a reference to the import source",
    );
    assert!(
        index
            .linked_invocations_of("::app::helper", "file:///exports.tcl")
            .is_empty(),
        "…and not to the command the import deleted",
    );
}

#[test]
fn the_settled_call_stays_local_when_the_program_exports_nothing() {
    super::super::install_surfaces();
    // TN, byte-identical `MAIN` — with nothing exporting `helper` the
    // import binds nothing and the call still belongs to the local proc.
    let unrelated = analyse("namespace eval other {\n    proc q {} {}\n}\n");
    let main = analyse(MAIN);
    let index = WorkspaceIndex::from_documents([
        ("file:///main.tcl", &main),
        ("file:///unrelated.tcl", &unrelated),
    ]);
    assert_eq!(
        index
            .linked_invocations_of("::app::helper", "file:///unrelated.tcl")
            .len(),
        1,
        "the surviving local definition owns the call",
    );
    assert!(
        index
            .linked_invocations_of("::src::helper", "file:///unrelated.tcl")
            .is_empty(),
        "…and an import that bound nothing creates no reference",
    );
}

#[test]
fn the_export_snapshot_answers_unknown_for_a_namespace_no_file_declares() {
    // The abstention, stated directly on the oracle: `::msgcat` is an
    // installed package, in no indexed document. Silence about its exports
    // is not evidence that it exports nothing — the same rule
    // `live_command_links` already applies to exact imports.
    use tcl_ide_names::namespace_import::NamespaceExportOracle as _;
    super::super::install_surfaces();
    let app = analyse(
        "package require msgcat; namespace eval app {\n    namespace import -force ::msgcat::*\n}\n",
    );
    let index = WorkspaceIndex::from_documents([("file:///app.tcl", &app)]);
    let snapshot = index.export_snapshot();
    let site = RunPoint {
        uri: "file:///app.tcl",
        at: 0,
        enclosing_body: None,
    };
    assert_eq!(
        snapshot.exported_at("::msgcat", "mc", site),
        ExportVerdict::Unknown,
    );
    // …while a namespace the workspace *can* see gives a real negative.
    assert_eq!(
        snapshot.exported_at("::app", "mc", site),
        ExportVerdict::NotExported,
    );
}
