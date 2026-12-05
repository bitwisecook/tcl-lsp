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

use super::import_slot_lifecycle::imported_name_at;
use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_nav::definition::definition;

fn analyse(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6")
}

#[test]
fn wildcard_namespace_import_wins_over_an_unrelated_decoy_with_the_same_simple_name() {
    crate::install_surfaces();
    // TP — a bareword call reached via a wildcard import must consult
    // `namespace_imports`: falling straight to
    // `fallback_proc_by_simple_name`'s lenient "any proc with this simple
    // name, prefer lexicographically smallest qualified name" tie-break
    // silently resolves (and hovers) to an entirely unrelated,
    // never-imported decoy
    // (`::decoyns::helper`, "d" < "r") instead of the real,
    // oracle-proven target (`::realns::helper`, tclsh9.0/8.6-verified:
    // prints `REAL`). The wildcard-import resolution is tried *before*
    // that fallback, so it must win here.
    let src = "namespace eval realns {\n    namespace export helper\n    proc helper {} { return REAL }\n}\nnamespace eval decoyns {\n    proc helper {} { return DECOY }\n}\nnamespace eval userns {\n    namespace import ::realns::*\n    proc run {} {\n        return [helper]\n    }\n}\n";
    let analysis = analyse(src);
    // Cursor on the bareword `helper` call inside `userns::run` (line
    // 10, col 16 — `        return [helper]`).
    let locs = definition(src, 10, 16, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(
        locs[0].start_line, 2,
        "must resolve to realns::helper (the exported, imported target), \
         not the decoy: {locs:?}"
    );
}

#[test]
fn export_clear_before_the_import_does_revoke() {
    crate::install_surfaces();
    // TN — the ordering gate is real in both directions: a `-clear`
    // written *before* the import leaves nothing for it to bind.
    // Oracle: after `namespace export -clear`, `namespace export`
    // returns the empty list, and the later import binds no command.
    let src = "rename auto_import savedPrelude; namespace eval src {\n    proc p {} { return P }\n    namespace export p\n    namespace export -clear\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
    let analysis = analyse(src);
    let hit = imported_name_at(src, &analysis, "dst", "p", u32::MAX, None);
    assert!(
        hit.is_none(),
        "a `-clear` before the import leaves nothing exported: {hit:?}"
    );
}

#[test]
fn export_clear_with_patterns_on_the_same_call_keeps_only_the_new_ones() {
    crate::install_surfaces();
    // TP + TN — `namespace export a b; namespace export -clear p` leaves
    // exactly `p` exported (oracle: `namespace export` → `p`), so an
    // import after it binds `p` and not `a`.
    let src = "rename auto_import savedPrelude; namespace eval src {\n    proc a {} { return A }\n    proc p {} { return P }\n    namespace export a\n    namespace export -clear p\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
    let analysis = analyse(src);
    assert!(
        imported_name_at(src, &analysis, "dst", "p", u32::MAX, None).is_some(),
        "the `-clear` call's own pattern survives it"
    );
    assert!(
        imported_name_at(src, &analysis, "dst", "a", u32::MAX, None).is_none(),
        "the pattern cleared by the same call must not survive"
    );
}

#[test]
fn separate_export_calls_are_additive() {
    crate::install_surfaces();
    // TP — `namespace export a` then `namespace export b` exports both
    // (oracle: `namespace export` → `a b`); `export` appends, it does
    // not replace. A snapshot model that kept only the newest call's
    // patterns would lose `a`.
    let src = "namespace eval src {\n    proc a {} { return A }\n    proc b {} { return B }\n    namespace export a\n    namespace export b\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
    let analysis = analyse(src);
    for name in ["a", "b"] {
        assert!(
            imported_name_at(src, &analysis, "dst", name, u32::MAX, None).is_some(),
            "`{name}` must stay exported — `namespace export` is additive"
        );
    }
}

#[test]
fn export_glob_patterns_use_tcl_glob_semantics() {
    crate::install_surfaces();
    // TP + TN — export patterns are glob *patterns*: oracle `namespace
    // export get*` with `getX`/`setX` in the namespace imports only
    // `getX` (`::dst::setX` → `invalid command name`).
    let src = "namespace eval src {\n    proc getX {} { return GX }\n    proc setX {} { return SX }\n    namespace export get*\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
    let analysis = analyse(src);
    assert!(imported_name_at(src, &analysis, "dst", "getX", u32::MAX, None).is_some());
    assert!(imported_name_at(src, &analysis, "dst", "setX", u32::MAX, None).is_none());
}

#[test]
fn an_export_written_before_the_proc_still_exports_it() {
    crate::install_surfaces();
    // TP — an export pattern is a *name pattern*, not a reference to a
    // command: oracle `namespace eval ::src {namespace export p; proc p
    // {} {return P}}` then importing `::src::*` yields a working
    // `::dst::p`. Nothing in the snapshot may require the proc to have
    // been defined by the time the export ran.
    let src = "namespace eval src {\n    namespace export p\n    proc p {} { return P }\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
    let analysis = analyse(src);
    assert!(
        imported_name_at(src, &analysis, "dst", "p", u32::MAX, None).is_some(),
        "`namespace export` names a pattern, not an existing command"
    );
}

#[test]
fn an_import_inside_a_body_sees_a_later_top_level_export() {
    crate::install_surfaces();
    // TP — the same-document half of the ordering rule the workspace tier
    // must match (pinned on both sides so they cannot drift): the import
    // runs only when `setup` is called, by which
    // time the whole file — including the `namespace export` written below
    // it — has loaded. Oracle (tclsh 8.6.14 / 9.0.4): `::app::setup;
    // ::app::run` → `HELP`.
    //
    // `indirection::in_effect` states exactly that; a plain offset compare
    // does not.
    let src = "namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    proc setup {} { namespace import ::src::*; p }\n}\nnamespace eval src {\n    namespace export p\n}\n::dst::setup\n";
    let analysis = analyse(src);
    let cursor = u32::try_from(src.find("; p }").unwrap() + 2).unwrap();
    let hit = imported_name_at(src, &analysis, "dst", "p", cursor, None);
    assert!(
        hit.as_deref().is_some_and(|target| target == "::src::p"),
        "a body-local import observes a top-level export written later in \
         the same file: {hit:?}"
    );
}

#[test]
fn an_export_in_the_importing_body_itself_stays_ordered() {
    crate::install_surfaces();
    // FN guard for the leniency above: the "whole file loads first"
    // exception does not extend to a statement of the *same* body, where
    // the offsets are in genuine execution order. Oracle: `proc setup {}
    // {namespace import ::src::*; namespace eval ::src {namespace export
    // p}}` then `::dst::setup` leaves `::dst::p` an invalid command name.
    let src = "namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    proc setup {} { namespace import ::src::* ; namespace eval ::src { namespace export p }; p }\n}\ncatch {::dst::setup}\n";
    let analysis = analyse(src);
    let cursor = u32::try_from(src.find("; p }").unwrap() + 2).unwrap();
    let hit = imported_name_at(src, &analysis, "dst", "p", cursor, None);
    assert!(
        hit.is_none(),
        "an export written after the import in the same body has not run \
         yet: {hit:?}"
    );
}

#[test]
fn a_command_named_like_the_export_flag_is_exportable() {
    crate::install_surfaces();
    // TP — the user-visible consequence of consuming only one `-clear`:
    // `namespace export -clear -clear`
    // exports a command genuinely *named* `-clear`, and a wildcard import
    // then binds it. Oracle (tclsh 8.6.14 / 9.0.4): `namespace export`
    // returns `-clear`, and `info commands ::dst::*` lists `::dst::-clear`.
    // Consuming both words as flags would drop the export entirely.
    let src = "namespace eval src {\n    proc -clear {} { return DC }\n    namespace export -clear -clear\n}\nnamespace eval dst {\n    namespace import ::src::*\n}\n";
    let analysis = analyse(src);
    let hit = imported_name_at(src, &analysis, "dst", "-clear", u32::MAX, None);
    assert!(
        hit.as_deref()
            .is_some_and(|target| target == "::src::-clear"),
        "the second `-clear` is an export pattern, not a second flag: {hit:?}"
    );
}
