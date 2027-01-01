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
use tcl_lsp_core::references::{method_reference_spans_in_document, references};
use tcl_lsp_core::rename::{TextEdit, method_spans_in_document, rename};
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

// #2595 — member words in a document that only extends the class.

/// `b.tcl` of the #2595 repro, analysed on its own: `Shape` is a `via_define`
/// record there, declaring no `Area`.
const EXTENDER_SRC: &str = "oo::define Shape export Area\nset s [Shape new]\n$s Area\n";

fn word_spans(src: &str, spans: &[tcl_lexer::Span]) -> Vec<(usize, String)> {
    let mut v: Vec<(usize, String)> = spans
        .iter()
        .map(|s| {
            (
                s.start() as usize,
                src[s.start() as usize..s.end() as usize].to_owned(),
            )
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

#[test]
fn extender_document_contributes_its_export_word_2595() {
    let analysis = analyse(EXTENDER_SRC);
    let export_at = EXTENDER_SRC.find("Area").unwrap();
    let refs = method_reference_spans_in_document(
        EXTENDER_SRC,
        profile(),
        &analysis,
        "::Shape",
        "Area",
        true,
        false,
    );
    assert!(
        word_spans(EXTENDER_SRC, &refs).contains(&(export_at, "Area".to_owned())),
        "{refs:?}"
    );
    let rename =
        method_spans_in_document(EXTENDER_SRC, profile(), &analysis, "::Shape", "Area", false);
    assert!(
        word_spans(EXTENDER_SRC, &rename).contains(&(export_at, "Area".to_owned())),
        "{rename:?}"
    );
}

/// Every `MemberRefKind::Method` keyword and `forward … my m`, in the spread
/// and block forms, with the class named qualified at top level and relative
/// inside its `namespace eval`. tclsh: with `::geo::Shape`, `::Other` and
/// `::elsewhere::Shape` each declaring `Area` (and `Area` redeclared after the
/// `renamemethod`), the script runs; `info class methods ::geo::Shape -all
/// -private` then lists `Zone` and `f` but no `Area`, while
/// `::elsewhere::Shape` still exports its own `Area` — the last two lines
/// reach other classes.
#[test]
fn extender_member_words_resolve_the_class_namespace_aware_2595() {
    let src = concat!(
        "oo::define ::geo::Shape export Area\n",
        "namespace eval geo {\n",
        "    oo::define Shape {\n",
        "        unexport Area\n",
        "        filter Area\n",
        "        forward f my Area\n",
        "    }\n",
        "    oo::define Shape renamemethod Area Zone\n",
        "}\n",
        "oo::define geo::Shape deletemethod Area\n",
        "oo::define Other export Area\n",
        "namespace eval elsewhere { oo::define Shape export Area }\n",
    );
    let analysis = analyse(src);
    let spans = method_reference_spans_in_document(
        src,
        profile(),
        &analysis,
        "::geo::Shape",
        "Area",
        true,
        false,
    );
    let lines: Vec<usize> = word_spans(src, &spans)
        .into_iter()
        .map(|(off, word)| {
            assert_eq!(word, "Area");
            src[..off].matches('\n').count()
        })
        .collect();
    // Lines 10 (`Other`) and 11 (`::elsewhere::Shape`) name other classes.
    assert_eq!(lines, vec![0, 3, 4, 5, 7, 9], "{spans:?}");
}

// #3787 — one name on both sides of a class: for its instances, and for the
// class itself through `self`.

/// The lines with a word that a rename of `old` in `::Dog` changes.
fn lines_naming_old(src: &str, environment: &str, is_classmethod: bool) -> Vec<usize> {
    let analysis = Analyser::new().analyse(src, environment).clone();
    let profile = tcl_registry::model::ingress::resolve_environment(environment).analyser_profile();
    let spans = method_spans_in_document(src, profile, &analysis, "::Dog", "old", is_classmethod);
    word_spans(src, &spans)
        .iter()
        .map(|(at, _)| src[..*at].matches('\n').count())
        .collect()
}

const TWO_SIDES: &str =
    "oo::class create Dog {\n    method old {} {return i}\n    self method old {} {return c}\n}\n";

#[test]
fn definition_words_belong_to_one_side_3787() {
    for (words, on_instances) in [
        ("oo::define Dog self renamemethod old new", false),
        ("oo::define Dog self {renamemethod old new}", false),
        ("oo::define Dog {self renamemethod old new}", false),
        ("oo::define Dog {self {\nexport old\n}}", false),
        ("oo::define Dog self deletemethod old", false),
        ("oo::define Dog self forward other my old", false),
        ("oo::define Dog renamemethod old new", true),
        ("oo::define Dog {renamemethod old new}", true),
        ("oo::define Dog forward other my old", true),
    ] {
        let src = format!("{TWO_SIDES}{words}\n");
        let word = TWO_SIDES.len() + words.find("old").expect("a word");
        let line = src[..word].matches('\n').count();
        for is_classmethod in [false, true] {
            assert_eq!(
                lines_naming_old(&src, "tcl8.6", is_classmethod).contains(&line),
                on_instances != is_classmethod,
                "{words}, class method: {is_classmethod}"
            );
        }
    }
}

/// A `classmethod` can be called on an instance too, so the words for
/// instances name it as well (tclsh 9.0.4: `unexport old` hides `$dog old`,
/// and `renamemethod old new` fails when `old` is gone).
#[test]
fn definition_words_of_a_classmethod_are_on_both_sides_3787() {
    let src = "oo::class create Dog {\n    classmethod old {} {return c}\n    unexport old\n    self unexport old\n}\n";
    assert_eq!(lines_naming_old(src, "tcl9.0", true), [1, 2, 3]);
}

/// Another file that only extends the class.
#[test]
fn extender_document_keeps_the_sides_apart_3787() {
    let src = "oo::define Dog {\n    self renamemethod old new\n}\n";
    assert!(lines_naming_old(src, "tcl8.6", false).is_empty());
    assert_eq!(lines_naming_old(src, "tcl8.6", true), [1]);
}

/// The rename itself leaves the words of the other side alone.
#[test]
fn rename_of_an_instance_method_leaves_the_class_method_3787() {
    let src = format!("{TWO_SIDES}oo::define Dog self renamemethod old new\n");
    let edits = rename_at(&src, 1, 11, "zap");
    assert_eq!(edit_starts(&edits), [(1, 11)], "{edits:?}");
}
