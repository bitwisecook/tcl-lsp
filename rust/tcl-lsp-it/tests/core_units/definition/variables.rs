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
fn jump_to_var_definition() {
    crate::install_surfaces();
    let src = "set greeting hi\nputs $greeting\n";
    let analysis = analyse(src);
    // Cursor inside `$greeting` on line 1.
    let locs = definition(src, 1, 8, &analysis);
    assert_eq!(locs.len(), 1);
    assert_eq!(locs[0].start_line, 0, "{:?}", locs[0]);
}

#[test]
fn jump_to_catch_resultvar_bareword_resolves_to_the_reused_variable() {
    crate::install_surfaces();
    // TP — the finding's other confirmed shape: `catch script name`
    // reuses (writes back into) an *existing* variable — its own
    // bareword token is recorded in `VarDef.references`, not
    // `definition_span` (that stays pinned to the variable's original
    // declaration) — so a cursor placed directly on it must still
    // resolve, to the *original* declaration site.
    let src = "proc resolveSwitch {name def} {\n    catch {foo} name\n    return $name\n}\n";
    let analysis = analyse(src);
    // Cursor on the catch result-var `name` (line 1, col 16-20).
    let locs = definition(src, 1, 17, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(
        locs[0].start_line, 0,
        "must resolve to the original param declaration: {:?}",
        locs[0]
    );
    assert_eq!(locs[0].start_character, 20, "{:?}", locs[0]);
    assert_eq!(locs[0].end_character, 24, "{:?}", locs[0]);
}

#[test]
fn bareword_that_is_not_any_variable_occurrence_does_not_resolve_as_a_variable() {
    crate::install_surfaces();
    // FP guard — an ordinary bareword that never appears as any
    // variable's declaration or reference span (an unrelated command's
    // plain argument) must not be mistaken for a variable declaration
    // site, even in a file containing unrelated variables.
    let src = "proc greet {name} { return $name }\nputs literal\n";
    let analysis = analyse(src);
    // Cursor on `literal` (line 1, col 5-12) — not a variable anywhere.
    let locs = definition(src, 1, 7, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn jump_to_relatively_qualified_var_definition_from_sibling_namespace() {
    crate::install_surfaces();
    // TP — a relative qualifier (`B::v`, no leading `::`) resolves under
    // the *cursor's* command-resolution namespace (tclsh 9.0.4/8.6.16
    // -verified: identical rule to what an unqualified command there
    // would resolve against), not the file's top level. `show` is
    // defined in `::A`, so `B::v` must reach `::A::B::v`, never a
    // top-level `::B::v`.
    let src = "namespace eval ::A {\n    namespace eval ::A::B {\n        variable v \"nested\"\n    }\n    proc show {} {\n        puts $B::v\n    }\n}\n";
    let analysis = analyse(src);
    // Cursor on `v` inside `$B::v` (line 5, col 17).
    let locs = definition(src, 5, 17, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 2, "{:?}", locs[0]);
    assert_eq!(locs[0].start_character, 17, "{:?}", locs[0]);
}

#[test]
fn qualified_var_definition_for_var_declared_in_a_reopened_namespace() {
    crate::install_surfaces();
    // TP — a namespace `namespace eval`-reopened in two unrelated
    // places: the qualified reference must find the declaration
    // regardless of which block declares it (no single lexical block
    // may be assumed to hold every variable a qualified reference
    // might mean).
    let src = "namespace eval ::A {\n    proc noop {} {}\n}\nnamespace eval ::A {\n    variable v 1\n}\nputs $::A::v\n";
    let analysis = analyse(src);
    let locs = definition(src, 6, 11, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 4, "{:?}", locs[0]);
}

#[test]
fn namespace_write_and_read_navigate_to_the_release_selected_storage() {
    crate::install_surfaces();
    let source =
        "set x global\nnamespace eval ::n { set x nsevalset }\nnamespace eval ::n { set y $x }\n";
    for (dialect, reaches_root) in [
        ("tcl8.4", true),
        ("tcl8.5", true),
        ("tcl8.6", true),
        ("tcl9.0", false),
        ("tcl9.1", false),
    ] {
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, dialect);
        let lines: Vec<_> = definition(source, 2, 28, &analysis)
            .into_iter()
            .map(|range| range.start_line)
            .collect();
        assert_eq!(
            lines,
            if reaches_root { &[0, 1][..] } else { &[1] },
            "{dialect}"
        );

        let locations = tcl_ide_nav::references::references(
            source,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            2,
            28,
            &analysis,
            true,
        );
        let lines: Vec<u32> = locations
            .into_iter()
            .map(|range| range.start_line)
            .collect();
        assert_eq!(
            lines,
            if reaches_root {
                &[0, 1, 2][..]
            } else {
                &[1, 2]
            },
            "{dialect}"
        );
    }
}

#[test]
fn qualified_var_definition_abstains_for_unknown_namespace() {
    crate::install_surfaces();
    // TN — a qualified reference into a namespace that's never declared
    // anywhere in the file must abstain (empty), not guess at an
    // unrelated variable.
    let src = "namespace eval ::real {\n    variable v 1\n}\nputs $::nonexistent::v\n";
    let analysis = analyse(src);
    let locs = definition(src, 3, 20, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}
