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
use tcl_ide_nav::definition::definition;

fn analyse(source: &str) -> AnalysisResult {
    Analyser::new().analyse(source, "tcl8.6")
}

#[test]
fn multi_list_foreach_name_resolves_to_its_own_loop_not_an_unrelated_later_one() {
    crate::install_surfaces();
    // The failure mode on the real pix corpus file (docs/pixdoc.tcl) — a
    // *second* `foreach` reusing the bare name `name` (a wholly
    // unrelated, later loop) wins whenever it is the only `VarDef` named
    // `name` in the flat top-level scope, which happens if the first
    // loop's own `name` (the second varList of a `foreach dirName
    // {...} name {...} {...}` multi-list form) is not bound at
    // all. tclsh9.0/8.6 both prove `name` inside the first loop's body
    // is that loop's own variable, never reaching the second loop.
    let src = "foreach dirName {src src {src core}} name {alpha beta gamma} {\n    puts \"$dirName $name\"\n    if {$name eq \"pixutils\"} { puts skip }\n}\nforeach name {examples color changes} {\n    puts $name.ruff\n}\n";
    let analysis = analyse(src);
    // Cursor on the first loop's own `$name` read (line 1, col 21).
    let locs = definition(src, 1, 21, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(
        locs[0].start_line, 0,
        "must resolve to the first loop's own `name` clause (line 0), not the unrelated second loop (line 4): {locs:?}"
    );
    assert_eq!(locs[0].start_character, 37);

    // Same wrong-location bug reproduced from a second usage inside
    // the same loop body (line 2, `if {$name eq ...}`).
    let locs2 = definition(src, 2, 10, &analysis);
    assert_eq!(locs2.len(), 1, "{locs2:?}");
    assert_eq!(locs2[0].start_line, 0, "{locs2:?}");
}

#[test]
fn jump_to_proc_param_bareword_declaration_resolves_to_itself() {
    crate::install_surfaces();
    // TP — a cursor placed directly on a proc parameter's own bareword
    // name (not a `$`-prefixed read) must resolve, even though
    // `scope_chain_at` never reaches the proc's own scope for a byte
    // offset inside the parameter list, which sits textually *before*
    // that scope's `body_span` even starts.
    let src = "proc greet {name} { return $name }\n";
    let analysis = analyse(src);
    // Cursor on `name` inside the parameter list (col 12-16).
    let locs = definition(src, 0, 13, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 0, "{:?}", locs[0]);
    assert_eq!(locs[0].start_character, 12, "{:?}", locs[0]);
    assert_eq!(locs[0].end_character, 16, "{:?}", locs[0]);
}

#[test]
fn jump_to_absolutely_qualified_var_definition() {
    crate::install_surfaces();
    // TP — the shape defer.tcl's `$::defer::idVar` and uri.tcl's
    // namespace-current pattern both reduce to: a `variable` declared at
    // namespace-eval scope, referenced elsewhere via its fully
    // `::`-qualified name.
    let src = "namespace eval ::simple {\n    variable v \"hello\"\n}\nputs $::simple::v\n";
    let analysis = analyse(src);
    // Cursor on `v` inside `$::simple::v` (line 3, col 16).
    let locs = definition(src, 3, 16, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 1, "{:?}", locs[0]);
    assert_eq!(locs[0].start_character, 13, "{:?}", locs[0]);
    assert_eq!(locs[0].end_character, 14, "name-sized span: {:?}", locs[0]);
}

#[test]
fn qualified_var_definition_does_not_match_a_same_named_proc_local() {
    crate::install_surfaces();
    // FP guard — a proc's local variable must never satisfy a
    // namespace-qualified lookup even though the proc's own
    // command-resolution namespace coincides with the target: `f`'s
    // local `v` is unrelated to `::A::v`, which is never declared here.
    let src = "namespace eval ::A {\n    proc f {} {\n        set v 1\n    }\n}\nputs $::A::v\n";
    let analysis = analyse(src);
    let locs = definition(src, 5, 11, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

/// Go-to-definition of a formal-parameter use must resolve to
/// the parameter *name* in the declaration, not the proc name (proc) or the
/// whole method/constructor body (`TclOO`). The returned range must be a
/// single-line, name-sized span over `arg1`.
#[test]
fn param_definition_points_at_the_name_not_the_body() {
    crate::install_surfaces();
    let cases = [
        // (source, usage line, usage char, expected decl line, decl start col)
        (
            "proc greet {arg1 arg2} {\n    puts $arg1\n}\n",
            1,
            11,
            0,
            12,
        ),
        (
            "oo::class create C {\n    method m {arg1 arg2} {\n        puts $arg1\n    }\n}\n",
            2,
            15,
            1,
            14,
        ),
        (
            "oo::class create C {\n    constructor {arg1 arg2} {\n        puts $arg1\n    }\n}\n",
            2,
            15,
            1,
            17,
        ),
    ];
    for (src, ul, uc, dl, dc) in cases {
        let analysis = analyse(src);
        let locs = definition(src, ul, uc, &analysis);
        assert_eq!(locs.len(), 1, "one def for {src:?}: {locs:?}");
        let r = locs[0];
        assert_eq!(r.start_line, dl, "decl line for {src:?}: {r:?}");
        assert_eq!(r.start_character, dc, "decl col for {src:?}: {r:?}");
        // Name-sized: same line, spans the 4-char `arg1`.
        assert_eq!(r.end_line, dl, "decl is single-line for {src:?}: {r:?}");
        assert_eq!(
            r.end_character - r.start_character,
            4,
            "decl spans `arg1` (4 chars) for {src:?}: {r:?}",
        );
    }
}

#[test]
fn proc_local_var_jumps_to_proc_scope_definition() {
    crate::install_surfaces();
    // `local` is defined inside `proc f`.  Cursor on
    // `$local` inside `f`'s body must jump to the
    // proc-local definition, not the global scope
    // (which has none).
    let src = "proc f {} {\n    set local 1\n    puts $local\n}\n";
    let analysis = analyse(src);
    // Cursor inside `$local` on line 2.
    let locs = definition(src, 2, 12, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // The proc-local `set local 1` is on line 1.
    assert_eq!(locs[0].start_line, 1, "{:?}", locs[0]);
}
