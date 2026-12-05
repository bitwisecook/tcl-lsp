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

use super::import_slot_lifecycle::{analyse, imported_name_at, modeled_import_target};
use tcl_ide_workspace::workspace_index::WorkspaceIndex;

#[test]
fn wildcard_namespace_import_unexported_sibling_stays_unresolved() {
    crate::install_surfaces();
    // FP guard (CRITICAL) — `other` lives in `Foo` but is never
    // exported, so real Tcl's `namespace import ::Foo::*` never binds
    // it: a bare `other` call errors "invalid command name" at runtime
    // (Tcl manual, `namespace` — "namespace import" only imports
    // exported names). The wildcard-import resolver must not
    // manufacture a resolution the interpreter itself would reject.
    //
    // Exercises `proc_visible_via_wildcard_import` directly rather than
    // the full `definition()` provider: `resolve_called_proc`'s own
    // pre-existing, unrelated lenient fallback
    // (`fallback_proc_by_simple_name`, "any proc with this simple name,
    // anywhere") would otherwise also resolve a bare `other` call
    // regardless of import/export state — a longstanding, documented
    // leniency for procs whose defining namespace isn't statically
    // visible, not the gate this test is proving.
    let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    proc other {} { return 2 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nother\n";
    let analysis = analyse(src);
    let hit = imported_name_at(src, &analysis, "::", "other", u32::MAX, None);
    assert!(
        hit.is_none(),
        "an unexported sibling must stay unresolved through the wildcard import: {hit:?}"
    );
}

#[test]
fn import_site_snapshot_survives_a_later_export_clear() {
    crate::install_surfaces();
    // TP, direction A — `namespace export -clear` after the
    // import does NOT revoke the alias the import already installed.
    // Oracle: `namespace eval ::src {proc p {} {return P}; namespace
    // export p}; namespace eval ::dst {namespace import ::src::*};
    // namespace eval ::src {namespace export -clear}; ::dst::p` → `P`,
    // and `info commands ::dst::*` still lists `::dst::p`.
    let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval src {\n    namespace export -clear\n}\n";
    let analysis = analyse(src);
    let hit = imported_name_at(src, &analysis, "dst", "p", u32::MAX, None);
    assert!(
        hit.as_deref().is_some_and(|target| target == "::src::p"),
        "a `-clear` written after the import must not revoke it: {hit:?}"
    );
}

#[test]
fn import_site_snapshot_ignores_a_later_export() {
    crate::install_surfaces();
    // FP guard (CRITICAL), direction B — exporting a name
    // *after* an import does not add it retroactively. Oracle:
    // `namespace eval ::src {proc p {} {return P}}; namespace eval ::dst
    // {namespace import ::src::*}; namespace eval ::src {namespace export
    // p}; ::dst::p` → `invalid command name "::dst::p"`.
    let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval src {\n    namespace export p\n}\n";
    let analysis = analyse(src);
    let hit = imported_name_at(src, &analysis, "dst", "p", u32::MAX, None);
    assert!(
        hit.is_none(),
        "an export written after the import must not apply retroactively: {hit:?}"
    );
}

#[test]
fn a_global_rooted_import_is_export_gated_in_document_too() {
    crate::install_surfaces();
    // TN / TP pair — `namespace import ::p` reads as an *empty* source
    // namespace, which is easy to skip and so bypass the gate. Oracle
    // (8.6.14 /
    // 9.0.4): without `namespace export p` at global level the import is a
    // silent no-op and `info commands ::dst::*` stays empty; with it,
    // `::dst::p` binds.
    let ungated =
        "proc p {} { return GLOBAL }\nnamespace eval dst {\n    namespace import ::p\n}\n";
    let analysis = analyse(ungated);
    let index = WorkspaceIndex::from_documents([("file:///imports.tcl", &analysis)]);
    assert_eq!(
        index.resolve_command_target("::dst::p"),
        "::dst::p",
        "an unexported global command installs nothing",
    );
    let gated = "proc p {} { return GLOBAL }\nnamespace export p\nnamespace eval dst {\n    namespace import ::p\n}\n";
    let analysis = analyse(gated);
    let index = WorkspaceIndex::from_documents([("file:///imports.tcl", &analysis)]);
    assert_eq!(
        index.resolve_command_target("::dst::p"),
        "::p",
        "with the export it binds",
    );
}

#[test]
fn a_second_import_after_a_later_export_does_pick_the_name_up() {
    crate::install_surfaces();
    // TP — each import takes its own snapshot, so the *second* import,
    // written after the export, binds `q` even though the first could
    // not. Oracle: `namespace eval ::src {proc p …; proc q …; namespace
    // export p}; namespace eval ::dst {namespace import ::src::*};
    // namespace eval ::src {namespace export -clear p q}; namespace eval
    // ::dst {namespace import ::src::*}` → both `::dst::p` and
    // `::dst::q` run.
    let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n    proc q {} { return Q }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\nnamespace eval src {\n    namespace export -clear p q\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
    let analysis = analyse(src);
    for name in ["p", "q"] {
        let hit = modeled_import_target(&analysis, "dst", name, u32::MAX, None);
        assert!(
            hit.is_some(),
            "the second import must see `{name}`: {hit:?}"
        );
    }
}
