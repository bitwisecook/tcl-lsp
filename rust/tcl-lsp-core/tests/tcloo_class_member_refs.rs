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

//! References and rename for `TclOO` class names and class members named
//! outside the class's own `create` body.
//!
//! Every snippet is a complete script pinned against tclsh 8.6.18 and 9.0.4
//! (identical behaviour on both): the original runs cleanly, and the renamed
//! program the asserted edit set produces runs cleanly too — leaving any one
//! of the asserted words behind breaks it.

// Test column math indexes tiny in-memory sources; a `find`/`len` result
// always fits u32, so the pedantic truncation the lint warns of can't occur.
#![allow(clippy::cast_possible_truncation)]

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::definition::LspRange;
use tcl_lsp_core::references::references;
use tcl_lsp_core::rename::{TextEdit, rename};
use tcl_registry::CommandRegistry;

fn analyse(source: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(source, "tcl8.6").clone()
}

fn profile() -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile()
}

fn starts(ranges: &[LspRange]) -> Vec<(u32, u32)> {
    let mut v: Vec<(u32, u32)> = ranges
        .iter()
        .map(|r| (r.start_line, r.start_character))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn edit_starts(edits: &[TextEdit]) -> Vec<(u32, u32)> {
    let ranges: Vec<LspRange> = edits.iter().map(|e| e.range).collect();
    starts(&ranges)
}

/// Apply single-line rename edits to `src`.
fn apply(src: &str, edits: &[TextEdit]) -> String {
    let mut lines: Vec<String> = src.split('\n').map(str::to_owned).collect();
    let mut sorted: Vec<&TextEdit> = edits.iter().collect();
    sorted.sort_by_key(|e| std::cmp::Reverse((e.range.start_line, e.range.start_character)));
    for e in sorted {
        assert_eq!(e.range.start_line, e.range.end_line, "single-line edit");
        let line = &mut lines[e.range.start_line as usize];
        let (s, t) = (
            e.range.start_character as usize,
            e.range.end_character as usize,
        );
        line.replace_range(s..t, &e.new_text);
    }
    lines.join("\n")
}

fn rename_at(src: &str, line: u32, col: u32, new_name: &str) -> Vec<TextEdit> {
    let analysis = analyse(src);
    let registry = CommandRegistry::build_default();
    rename(
        src,
        profile(),
        line,
        col,
        new_name,
        &analysis,
        Some(&registry),
    )
}

// #2594 — `oo::define CLS …` names the class in its own file too.

/// The #2594 repro. tclsh 8.6.18 / 9.0.4 run it cleanly; renaming `A` at the
/// declaration, `A new` and `superclass A` but not the two `oo::define A`
/// words fails with `A does not refer to an object`.
const DEFINE_SRC: &str = "oo::class create A {\n    method run {} { return a }\n}\nset a [A new]\noo::class create K { superclass A }\noo::define A method extra {} { return x }\noo::define A {\n    method more {} { return y }\n}\n";

#[test]
fn class_references_include_same_file_oo_define_spread_and_block_forms_2594() {
    let analysis = analyse(DEFINE_SRC);
    let refs = references(DEFINE_SRC, profile(), 0, 18, &analysis, true);
    assert_eq!(
        starts(&refs),
        vec![(0, 17), (3, 7), (4, 32), (5, 11), (6, 11)],
        "{refs:?}"
    );
    // The lens counts call sites only — the declaration excluded.
    let calls = references(DEFINE_SRC, profile(), 0, 18, &analysis, false);
    assert_eq!(calls.len(), 4, "{calls:?}");
}

#[test]
fn class_rename_rewrites_every_oo_define_word_2594() {
    let edits = rename_at(DEFINE_SRC, 0, 18, "Alpha");
    assert_eq!(
        edit_starts(&edits),
        vec![(0, 17), (3, 7), (4, 32), (5, 11), (6, 11)],
        "{edits:?}"
    );
    let renamed = apply(DEFINE_SRC, &edits);
    assert!(!renamed.contains("oo::define A "), "{renamed}");
    assert_eq!(
        renamed,
        DEFINE_SRC
            .replace(" A ", " Alpha ")
            .replace("[A new]", "[Alpha new]"),
    );
}

/// `oo::objdefine CLS …` reconfigures the class object itself, and names it.
/// tclsh: `oo::objdefine A method hi {} {}` then `A hi` runs.
#[test]
fn class_references_include_oo_objdefine_target_2594() {
    let src = "oo::class create A\noo::objdefine A method hi {} { return hi }\nA hi\n";
    let analysis = analyse(src);
    let refs = references(src, profile(), 0, 17, &analysis, true);
    assert_eq!(starts(&refs), vec![(0, 17), (1, 14), (2, 0)], "{refs:?}");
}

/// A same-named class in another namespace is a different command: its
/// `oo::define` word is not a reference (tclsh: `::A` and `::ns::A` are two
/// objects).
#[test]
fn oo_define_of_a_same_named_class_elsewhere_is_not_a_reference_2594() {
    let src = "oo::class create A\nnamespace eval ns { oo::class create A }\nnamespace eval ns { oo::define A method m {} {} }\noo::define A method n {} {}\n";
    let analysis = analyse(src);
    let refs = references(src, profile(), 0, 17, &analysis, true);
    assert_eq!(starts(&refs), vec![(0, 17), (3, 11)], "{refs:?}");
}

// #2600 — class-name arguments of `oo::objdefine … class`, `info class …`,
// `info object class|isa`.

const WIDGET: &str = "oo::class create Widget {\n    method m {} {}\n}\n";

fn widget_refs(tail: &str) -> (String, Vec<(u32, u32)>) {
    let src = format!("{WIDGET}{tail}");
    let analysis = analyse(&src);
    let refs = references(&src, profile(), 0, 18, &analysis, true);
    (src, starts(&refs))
}

/// tclsh: after `oo::objdefine $o class Widget`, `$o m` runs.
#[test]
fn objdefine_class_word_is_a_class_reference_2600() {
    let (src, refs) = widget_refs("set o [oo::object new]\noo::objdefine $o class Widget\n$o m\n");
    assert_eq!(refs, vec![(0, 17), (4, 23)]);
    let edits = rename_at(&src, 0, 18, "Gadget");
    assert_eq!(edit_starts(&edits), refs);
    // The block form names it the same way.
    let (_, block) = widget_refs("set o [oo::object new]\noo::objdefine $o { class Widget }\n");
    assert_eq!(block, vec![(0, 17), (4, 25)]);
}

/// tclsh: `info class methods Widget` returns `m`; every `info class`
/// operation names the class right after the operation word.
#[test]
fn info_class_operand_is_a_class_reference_2600() {
    let (_, refs) = widget_refs("info class methods Widget\n");
    assert_eq!(refs, vec![(0, 17), (3, 19)]);
    let (_, refs) = widget_refs("info class superclasses Widget\n");
    assert_eq!(refs, vec![(0, 17), (3, 24)]);
}

/// tclsh: `info object isa typeof $o Widget` returns `1`, `info object class
/// $o Widget` returns `1`; a unique prefix of the operation / category is
/// accepted (`info object isa ty $o Widget`).
#[test]
fn info_object_class_operands_are_class_references_2600() {
    let (_, refs) = widget_refs("set o [Widget new]\ninfo object isa typeof $o Widget\n");
    assert_eq!(refs, vec![(0, 17), (3, 7), (4, 26)]);
    let (_, refs) = widget_refs("set o [Widget new]\ninfo object isa ty $o Widget\n");
    assert_eq!(refs, vec![(0, 17), (3, 7), (4, 22)]);
    let (_, refs) = widget_refs("set o [Widget new]\ninfo object class $o Widget\n");
    assert_eq!(refs, vec![(0, 17), (3, 7), (4, 21)]);
}

/// Negative guards: `info object isa object $o` names no class, `info object
/// class $o` (one word) only reports the class, and `info object methods $o`
/// names an object, not a class.
#[test]
fn info_object_non_class_operands_are_not_class_references_2600() {
    let (_, refs) =
        widget_refs("set o [Widget new]\ninfo object isa object $o\ninfo object class $o\n");
    assert_eq!(refs, vec![(0, 17), (3, 7)]);
}
