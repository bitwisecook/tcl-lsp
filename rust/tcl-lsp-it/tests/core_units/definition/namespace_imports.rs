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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_nav::definition::definition;

fn analyse(source: &str) -> tcl_diagnostics::analyser::AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6")
}

#[test]
fn wildcard_namespace_import_resolves_exported_proc() {
    crate::install_surfaces();
    // TP — single command in `Foo`, exported, reached only through the
    // wildcard import (tclsh9.0/8.6-verified: `bar` prints 1).
    let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nbar\n";
    let analysis = analyse(src);
    // Cursor on the bareword `bar` call (line 5, col 0).
    let locs = definition(src, 5, 0, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(
        locs[0].start_line, 1,
        "must resolve to Foo::bar's declaration"
    );
    assert_eq!(locs[0].start_character, 9);
}

#[test]
fn wildcard_namespace_import_resolves_exported_proc_alongside_unexported_sibling() {
    crate::install_surfaces();
    // TP — the finding's own headline shape: `Foo` has both an exported
    // `bar` and an unrelated, unexported `other`. Sibling count must not
    // enter into it: there is no "ambiguity threshold" in real Tcl.
    let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    proc other {} { return 2 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nbar\n";
    let analysis = analyse(src);
    // Cursor on the bareword `bar` call (line 6, col 0).
    let locs = definition(src, 6, 0, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(
        locs[0].start_line, 1,
        "must resolve to Foo::bar's declaration"
    );
    assert_eq!(locs[0].start_character, 9);
}

#[test]
fn single_file_definition_refuses_direction_b_through_the_fallback() {
    crate::install_surfaces();
    // FP guard (CRITICAL) — the whole Direction-B fixture in one
    // document. Oracle (8.6.14 / 9.0.4): the bare call is `invalid command
    // name "p"` and `info commands ::dst::*` is empty, so go-to-definition
    // must not answer `::src::p` through `fallback_proc_by_simple_name`.
    let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval src {\n    namespace export p\n}\nnamespace eval dst {\n    p\n}\n";
    let analysis = analyse(src);
    let locs = definition(src, 10, 4, &analysis);
    assert!(
        locs.is_empty(),
        "the lenient tail match must not overrule the import gate: {locs:?}"
    );
}

#[test]
fn single_file_definition_still_answers_when_the_import_is_live() {
    crate::install_surfaces();
    // TP — the same fixture with the export written *before* the import
    // must still resolve, or the tightening has simply broken the feature.
    let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval dst {\n    p\n}\n";
    let analysis = analyse(src);
    let locs = definition(src, 8, 4, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 1);
}

#[test]
fn the_tail_match_still_answers_where_no_import_names_that_namespace() {
    crate::install_surfaces();
    // Nothing imports `::other` and `::dst` has no path to it: tclsh
    // 8.4-9.1 and jimsh answer `invalid command name "helper"`, so a
    // same-file tail match must not answer.
    let src = "namespace eval other {\n    proc helper {} { return H }\n}\nnamespace eval dst {\n    helper\n}\n";
    let analysis = analyse(src);
    let locs = definition(src, 4, 4, &analysis);
    assert!(
        locs.is_empty(),
        "an unrelated same-file tail match must not answer: {locs:?}"
    );
}

#[test]
fn the_tail_match_still_answers_when_a_gated_import_names_another_namespace() {
    crate::install_surfaces();
    // A dead import of `::src` says nothing about `::other`, and nothing
    // else makes `::other::helper2` visible from `::dst`: tclsh 8.4-9.1
    // answer `invalid command name "helper2"`.
    let src = "namespace eval src {\n    proc helper {} { return S }\n}\nnamespace eval other {\n    proc helper2 {} { return O }\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval dst {\n    helper2\n}\n";
    let analysis = analyse(src);
    let locs = definition(src, 10, 4, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn the_tail_match_refuses_a_forgotten_import_too() {
    crate::install_surfaces();
    // TN — the same tightening covers every way the route can be dead,
    // not just the export snapshot: after `namespace forget ::src::p` the
    // bare call is `invalid command name` (oracle on `alias_live_at`), so
    // the fallback must not answer either.
    let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval dst {\n    namespace forget ::src::p\n}\nnamespace eval dst {\n    p\n}\n";
    let analysis = analyse(src);
    let locs = definition(src, 11, 4, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn the_tail_match_refuses_a_call_written_before_its_import() {
    crate::install_surfaces();
    // TN — the call-site ordering reaches the provider through the same
    // door: the call above the import resolves
    // nowhere, the one below it resolves. The early call is caught, as
    // tclsh 8.4-9.1 otherwise stop at `invalid command name "p"` before
    // the import runs (with the catch they print `P` for the later call).
    let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    catch {p}\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval dst {\n    p\n}\n";
    let analysis = analyse(src);
    assert!(
        definition(src, 5, 11, &analysis).is_empty(),
        "the call before the import must not resolve",
    );
    assert_eq!(
        definition(src, 11, 4, &analysis).len(),
        1,
        "the call after it must",
    );
}

#[test]
fn exact_namespace_import_resolves_source_proc_in_document() {
    crate::install_surfaces();
    // FP guard / bonus TP — a plain (non-glob) `namespace import
    // ::Foo::bar` must keep working through the same in-document path
    // (the wildcard resolver's glob match degrades to exact equality
    // for a literal pattern), matching the already-passing
    // cross-document `namespace_import_call_site_references_the_source_command`
    // (`tcl_ide_workspace::workspace_index`) — this exercises the same-file
    // case that resolver never covers.
    let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    namespace export bar\n}\nnamespace import ::Foo::bar\nbar\n";
    let analysis = analyse(src);
    let locs = definition(src, 5, 0, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(
        locs[0].start_line, 1,
        "must resolve to Foo::bar's declaration"
    );
}
