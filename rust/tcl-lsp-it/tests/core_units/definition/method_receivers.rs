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
fn jump_to_next_super_method() {
    crate::install_surfaces();
    // `next` inside B::greet jumps to the overridden A::greet.
    let src = "oo::class create A {\n    method greet {} { return hi }\n}\noo::class create B {\n    superclass A\n    method greet {} { next }\n}\n";
    let analysis = analyse(src);
    // Cursor on `next` (line 5). `    method greet {} { next }`
    let locs = definition(src, 5, 23, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // A::greet's name is on line 1 at column 11.
    assert_eq!(locs[0].start_line, 1);
    assert_eq!(locs[0].start_character, 11);
}

#[test]
fn jump_to_nextto_named_class_method() {
    crate::install_surfaces();
    // `nextto A` inside C::greet jumps to A::greet (skipping B).
    let src = "oo::class create A {\n    method greet {} { return hi }\n}\noo::class create B {\n    superclass A\n    method greet {} { next }\n}\noo::class create C {\n    superclass B\n    method greet {} { nextto A }\n}\n";
    let analysis = analyse(src);
    // Cursor on `nextto` (line 9). `    method greet {} { nextto A }`
    let locs = definition(src, 9, 22, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(locs[0].start_line, 1, "should land on A::greet");
    assert_eq!(locs[0].start_character, 11);
}

#[test]
fn jump_to_nextto_namespaced_class_method() {
    crate::install_surfaces();
    // `nextto A` names a namespaced sibling bare from within `::Ns::C`.
    // A method body resolves `A` through the object namespace, its
    // `::oo::Helpers` path, then `::` — never `::Ns` — so tclsh 8.6/9.0
    // raise "A does not refer to an object" and there is no target.
    let src = "namespace eval Ns {\n    oo::class create A {\n        method greet {} { return hi }\n    }\n    oo::class create B {\n        superclass A\n        method greet {} { next }\n    }\n    oo::class create C {\n        superclass B\n        method greet {} { nextto A }\n    }\n}\n";
    let analysis = analyse(src);
    // Cursor on `nextto` inside C::greet (line 10).
    let locs = definition(src, 10, 28, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn jump_to_nextto_relative_qualified_class_method() {
    crate::install_surfaces();
    // `nextto Ns::A` inside `::Ns::C` falls back to `::` and reaches
    // `::Ns::A` (tclsh 8.6/9.0 dispatch `::Ns::A::greet`).
    let src = "namespace eval Ns {\n    oo::class create A {\n        method greet {} { return hi }\n    }\n    oo::class create B {\n        superclass A\n        method greet {} { next }\n    }\n    oo::class create C {\n        superclass B\n        method greet {} { nextto Ns::A }\n    }\n}\n";
    let analysis = analyse(src);
    // Cursor on `nextto` inside C::greet (line 10).
    let locs = definition(src, 10, 28, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // ::Ns::A::greet's name token is on line 2.
    assert_eq!(locs[0].start_line, 2, "should land on ::Ns::A::greet");
}

#[test]
fn jump_to_nextto_fully_qualified_class_method() {
    crate::install_surfaces();
    // `nextto ::Ns::A` inside `::Ns::C` (tclsh 8.6/9.0 dispatch
    // `::Ns::A::greet`).
    let src = "namespace eval Ns {\n    oo::class create A {\n        method greet {} { return hi }\n    }\n    oo::class create B {\n        superclass A\n        method greet {} { next }\n    }\n    oo::class create C {\n        superclass B\n        method greet {} { nextto ::Ns::A }\n    }\n}\n";
    let analysis = analyse(src);
    // Cursor on `nextto` inside C::greet (line 10).
    let locs = definition(src, 10, 28, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    // ::Ns::A::greet's name token is on line 2.
    assert_eq!(locs[0].start_line, 2, "should land on ::Ns::A::greet");
}

#[test]
fn nextto_refuses_a_class_name_reached_through_the_helpers_path() {
    crate::install_surfaces();
    // Bare `A` reaches `::oo::Helpers::A` through the method body's
    // namespace path before `::A`: tclsh 8.6/9.0 dispatch
    // `::oo::Helpers::A::greet` (line 2), never `::A::greet` (line 6).
    // The run-time object namespace is not modelled, so the answer is
    // refused rather than guessed.
    let src = "namespace eval ::oo::Helpers {\n    oo::class create A {\n        method greet {} { return helpers }\n    }\n}\noo::class create A {\n    method greet {} { return root }\n}\noo::class create C {\n    superclass ::A ::oo::Helpers::A\n    method greet {} { nextto A }\n}\n";
    let analysis = analyse(src);
    // Cursor on `nextto` inside C::greet (line 10).
    let locs = definition(src, 10, 22, &analysis);
    assert!(locs.is_empty(), "{locs:?}");
}

#[test]
fn nextto_picks_occurrence_at_cursor_not_first_on_line() {
    crate::install_surfaces();
    // The line has a decoy `nextto` earlier (inside a string) before the
    // real `nextto A`.  With the cursor on the real one, resolution must
    // read the class after *that* occurrence (A), not the first match.
    let src = "oo::class create A {\n    method greet {} { return hi }\n}\noo::class create B {\n    superclass A\n    method greet {} { next }\n}\noo::class create C {\n    superclass B\n    method greet {} { set x \"nextto Z\" ; nextto A }\n}\n";
    let analysis = analyse(src);
    // Cursor inside the real `nextto` (line 9, col 44).
    let locs = definition(src, 9, 44, &analysis);
    assert_eq!(locs.len(), 1, "{locs:?}");
    assert_eq!(
        locs[0].start_line, 1,
        "should land on A::greet, not the string decoy"
    );
    assert_eq!(locs[0].start_character, 11);
}

#[test]
fn definition_does_not_resolve_an_unclosed_braced_instance_head() {
    crate::install_surfaces();
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset x [Dog new]\n${x bark\n";
    let analysis = analyse(src);
    let locs = definition(src, 4, 4, &analysis);
    assert!(
        locs.is_empty(),
        "unclosed `${{x` must not dispatch through real `x`: {locs:?}"
    );
}

#[test]
fn hyphenated_and_angle_bracketed_methods_resolve_from_a_call_site() {
    crate::install_surfaces();
    // TP — end-to-end. `with-dash` starts with an ASCII lowercase
    // letter so it is exported and dispatches externally; the TIP 558
    // accessor `<ReadProp-x>` starts with `<` so it is *unexported* and
    // only reachable from inside the class via `my` (oracle: tclsh
    // 9.0.4 answers `unknown method "<foo>"` for an external call but
    // runs `my <ReadProp-x>` fine).
    let src = concat!(
        "oo::class create C {\n",
        "    method with-dash {} { return 1 }\n",
        "    method <ReadProp-x> {} { return 2 }\n",
        "    method probe {} { my <ReadProp-x> }\n",
        "}\n",
        "C create rex\n",
        "rex with-dash\n",
    );
    let analysis = analyse(src);
    let dash = definition(src, 6, 6, &analysis);
    assert_eq!(dash.len(), 1, "{dash:?}");
    assert_eq!(dash[0].start_line, 1);
    assert_eq!(dash[0].start_character, 11);
    let prop = definition(src, 3, 28, &analysis);
    assert_eq!(prop.len(), 1, "{prop:?}");
    assert_eq!(prop[0].start_line, 2);
    assert_eq!(prop[0].start_character, 11);
}

#[test]
fn unexported_angle_bracketed_method_is_not_externally_dispatchable() {
    crate::install_surfaces();
    // TN — the export rule still applies to the widened word: an
    // external `rex <ReadProp-x>` is `unknown method` in real Tcl
    // (verified, tclsh 8.6.14 + 9.0.4), so it must resolve to nothing
    // rather than to the declaration.
    let src = concat!(
        "oo::class create C {\n",
        "    method <ReadProp-x> {} { return 2 }\n",
        "}\n",
        "C create rex\n",
        "rex <ReadProp-x>\n",
    );
    let analysis = analyse(src);
    assert_eq!(
        definition(src, 4, 8, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}
