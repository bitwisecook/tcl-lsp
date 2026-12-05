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
use tcl_ide_edit::refactor::inline_variable;
use tcl_lexer::LineIndex;

fn run(source: &str, cursor: u32) -> Option<String> {
    let registry = tcl_registry::model::resolve_environment("tcl8.6")
        .default_context_registry()
        .commands()
        .clone();
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    inline_variable(
        source,
        cursor,
        &analysis,
        registry.facts(),
        &LineIndex::new(source),
    )
    .map(|action| action.try_apply(source).unwrap())
}

#[test]
fn inline_single_use() {
    crate::install_surfaces();
    let source = "set name \"hello\"\nputs $name";
    let applied = run(source, 0).expect("result");
    assert!(!applied.contains("set name"), "{applied:?}");
    assert!(applied.contains("\"hello\""), "{applied:?}");
}
#[test]
fn inline_braced_reference() {
    crate::install_surfaces();
    let source = "set x 1\nputs ${x}";
    assert_eq!(run(source, 0).as_deref(), Some("puts 1"));
}
#[test]
fn does_not_inline_braced_literal_with_subst_into_quotes() {
    crate::install_surfaces();
    // `set x {a $b}` holds the LITERAL `a $b`. Inlining it
    // into `"v: $x"` would turn `$b` into a live substitution, so the
    // refactor must decline rather than corrupt the value.
    let source = "set x {a $b}\nputs \"v: $x\"";
    assert_eq!(run(source, 0), None);
    // A `[cmd]` in a braced literal is equally unsafe.
    let source2 = "set x {a [cmd]}\nputs \"v: $x\"";
    assert_eq!(run(source2, 0), None);
    // FP-guard: a braced literal WITHOUT substitution chars still inlines.
    let source3 = "set x {a b}\nputs \"v: $x\"";
    assert_eq!(run(source3, 0).as_deref(), Some("puts \"v: a b\""));
}
#[test]
fn inline_preserves_following_line_without_trailing_newline() {
    crate::install_surfaces();
    let source = "set x 1\nset y $x";
    assert_eq!(run(source, 0).as_deref(), Some("set y 1"));
}
#[test]
fn inline_into_command_substitution() {
    crate::install_surfaces();
    // The only use sits inside `[…]`, so the reference resolves through
    // the substitution's own command.
    let source = "set timeout 30\nset result [list URL -timeout $timeout]";
    assert_eq!(
        run(source, 0).as_deref(),
        Some("set result [list URL -timeout 30]")
    );
    let unproved = "set timeout 30\nset result [http::geturl $url -timeout $timeout]";
    assert!(run(unproved, 0).is_none());
}
#[test]
fn inline_into_nested_command_substitution() {
    crate::install_surfaces();
    let source = "set n 2\nputs [format %d [string repeat x $n]]";
    assert_eq!(
        run(source, 0).as_deref(),
        Some("puts [format %d [string repeat x 2]]")
    );
}
#[test]
fn no_inline_of_a_reference_inside_a_braced_word() {
    crate::install_surfaces();
    // `expr {$n + 1}` holds `$n` in a braced literal, which `expr`
    // substitutes itself; the segmenter has no VAR token there, so
    // there is no reference span to rewrite.
    let source = "set n 2\nputs [expr {$n + 1}]";
    assert_eq!(run(source, 0), None);
}
#[test]
fn inline_keeps_the_following_line_indentation() {
    crate::install_surfaces();
    // Deleting the `set` line must take its indentation with it.
    let source = "proc p {} {\n    set timeout 30\n    puts $timeout\n}\np";
    assert_eq!(
        run(source, 16).as_deref(),
        Some("proc p {} {\n    puts 30\n}\np")
    );
}
#[test]
fn no_inline_multiple_uses() {
    crate::install_surfaces();
    assert!(run("set x 42\nputs $x\nputs $x", 0).is_none());
}
#[test]
fn no_inline_read_form() {
    crate::install_surfaces();
    assert!(run("set x", 0).is_none());
}

fn run_in(source: &str, dialect: &str) -> Option<String> {
    let registry = tcl_registry::model::resolve_environment(dialect)
        .default_context_registry()
        .commands()
        .clone();
    let analysis = Analyser::new().analyse(source, dialect);
    let cursor = u32::try_from(source.find("set v").unwrap()).unwrap();
    inline_variable(
        source,
        cursor,
        &analysis,
        registry.facts(),
        &LineIndex::new(source),
    )
    .filter(|action| !action.edits.is_empty())
    .map(|action| action.try_apply(source).unwrap())
}

/// The value would end the command (`;`) or the quoted word (`"`): the
/// originals print `prea;bpost` and `prea"bpost` on tclsh 8.4–9.1, the
/// spliced forms raise. A plain value still inlines (#2633).
#[test]
fn inline_refuses_a_value_that_changes_the_receiving_word_2633() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        for source in [
            "proc p {} {\n set v {a;b}\n puts pre${v}post\n}\np\n",
            "proc p {} {\n set v {a\"b}\n puts \"pre${v}post\"\n}\np\n",
        ] {
            assert_eq!(run_in(source, dialect), None, "{dialect}: {source}");
        }
    }
    assert_eq!(
        run_in("set v ab\nputs pre${v}post\n", "tcl").as_deref(),
        Some("puts preabpost\n")
    );
}

/// Inlining past `set x B` would read the later `x`: the original prints
/// `a` on tclsh 8.4–9.1, the moved form `b`. With no write between, the
/// substitution moves (#2634).
#[test]
fn inline_refuses_to_move_a_substitution_past_a_write_2634() {
    crate::install_surfaces();
    let source = "proc p {} {\n set x A\n set v [string tolower $x]\n set x B\n puts $v\n}\np\n";
    for dialect in ["tcl", "tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        assert_eq!(run_in(source, dialect), None, "{dialect}");
    }
    assert_eq!(
        run_in("set x A\nset v [string tolower $x]\nputs $v\n", "tcl").as_deref(),
        Some("set x A\nputs [string tolower $x]\n")
    );
}

/// A global outlives the script: its assignment is deleted only when the
/// document proves nothing else reads it; otherwise the use is inlined and
/// the assignment kept. A procedure local's assignment is deleted.
#[test]
fn inline_global_deletes_the_assignment_only_when_unreferenced() {
    crate::install_surfaces();
    for dialect in ["tcl", "tcl8.4", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let cases: [(&str, Option<&str>); 7] = [
            ("set v 1\nputs $v\n", Some("puts 1\n")),
            (
                "set v 1\nputs $v\nproc show {} {global v; return $v}\n",
                Some("set v 1\nputs 1\nproc show {} {global v; return $v}\n"),
            ),
            (
                "set v 1\nputs $v\nproc show {} {upvar #0 v w; return $w}\n",
                Some("set v 1\nputs 1\nproc show {} {upvar #0 v w; return $w}\n"),
            ),
            (
                "set v 1\nputs $v\nset v 2\nputs $v\n",
                Some("set v 1\nputs 1\nset v 2\nputs $v\n"),
            ),
            (
                "set v 1\nputs $v\nputs [info exists ::v]\n",
                Some("set v 1\nputs 1\nputs [info exists ::v]\n"),
            ),
            (
                "set v 1\nputs $v\nset n [gets stdin]\nputs [set $n]\n",
                Some("set v 1\nputs 1\nset n [gets stdin]\nputs [set $n]\n"),
            ),
            (
                "proc p {} {\n set v 1\n puts $v\n}\np\n",
                Some("proc p {} {\n puts 1\n}\np\n"),
            ),
        ];
        for (index, (source, expected)) in cases.into_iter().enumerate() {
            let actual = run_in(source, dialect);
            // Declining is safe: the version-less Logical recipe declines
            // any document that defines a procedure, links, introspects or
            // evaluates by name, and every route declines name introspection
            // and dynamic names.
            let may_decline = (dialect == "tcl" && index > 0) || matches!(index, 4 | 5);
            if may_decline && actual.is_none() {
                continue;
            }
            assert_eq!(actual.as_deref(), expected, "{dialect}: {source:?}");
        }
    }
}
