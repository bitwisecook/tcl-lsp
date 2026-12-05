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

//! References and go-to-definition for dispatch shapes that reach a `TclOO`
//! member or a proc indirectly: `next` / `nextto` chains, object-receiver
//! callbacks, class-object receivers and ensemble subcommands.
//!
//! Every snippet's runtime behaviour is pinned against tclsh 8.6.18 and
//! 9.0.4 (identical on both unless a test says otherwise).

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::definition::{LspRange, definition};
use tcl_lsp_core::references::references;
use tcl_lsp_core::rename::rename;
use tcl_registry::CommandRegistry;

fn analyse(source: &str, dialect: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(source, dialect).clone()
}

fn profile(dialect: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile()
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

/// Reference starts (0-based, declaration included) from `line:col`.
fn refs_in(src: &str, dialect: &str, line: u32, col: u32) -> Vec<(u32, u32)> {
    let analysis = analyse(src, dialect);
    starts(&references(
        src,
        profile(dialect),
        line,
        col,
        &analysis,
        true,
    ))
}

fn refs(src: &str, line: u32, col: u32) -> Vec<(u32, u32)> {
    refs_in(src, "tcl8.6", line, col)
}

// #2596 — `next` / `nextto` reach the overridden implementation.

const NEXT_SRC: &str = "oo::class create Base {\n    method greet {} { return b }\n}\noo::class create Kid {\n    superclass Base\n    method greet {} { return [next] }\n}\n";

#[test]
fn next_is_a_reference_to_the_overridden_method_2596() {
    assert_eq!(refs(NEXT_SRC, 1, 12), vec![(1, 11), (5, 30)]);
}

#[test]
fn next_is_not_a_reference_to_the_enclosing_method_2596() {
    assert_eq!(refs(NEXT_SRC, 5, 12), vec![(5, 11)]);
}

#[test]
fn nextto_is_a_reference_to_the_named_class_method_2596() {
    let src = "oo::class create Base {\n    method greet {} { return b }\n}\noo::class create Kid {\n    superclass Base\n    method greet {} { nextto Base }\n}\n";
    assert_eq!(refs(src, 1, 12), vec![(1, 11), (5, 22)]);
    assert_eq!(refs(src, 5, 12), vec![(5, 11)]);
}

/// A mixin's `next` continues into the class it is mixed into (`m>c`).
#[test]
fn mixin_next_reaches_the_class_it_is_mixed_into_2596() {
    let src = "oo::class create M {\n    method greet {} { return \"m>[next]\" }\n}\noo::class create C {\n    mixin M\n    method greet {} { return c }\n}\n";
    assert!(refs(src, 5, 12).contains(&(1, 33)));
    assert_eq!(refs(src, 1, 12), vec![(1, 11)]);
}

/// Unchanged: a constructor's `next` is a reference to the superclass's
/// constructor.
#[test]
fn constructor_next_stays_a_superclass_constructor_reference_2596() {
    let src = "oo::class create P {\n    constructor {} { puts pc }\n}\noo::class create Q {\n    superclass P\n    constructor {} { next }\n}\n";
    assert_eq!(refs(src, 1, 6), vec![(1, 4), (5, 21)]);
}

// #2598 — a callback that captures an object receiver dispatches the method.

const TICK_CLASS: &str = "oo::class create T {\n    method tick {args} { return 0 }\n}\n";

/// `(appended lines, the tick word's 0-based position)` for each row of the
/// issue; every one runs `tick` under tclsh 8.6.18 / 9.0.4.
const CALLBACK_ROWS: &[(&str, (u32, u32))] = &[
    ("set o [T new]\nafter 10 [list $o tick]\n", (4, 18)),
    ("T create tt\nafter 10 [list tt tick]\n", (4, 18)),
    ("T create tt\nafter 10 tt tick\n", (4, 12)),
    (
        "set o [T new]\ntrace add variable ::v write [list $o tick]\n",
        (4, 38),
    ),
    (
        "set o [T new]\nlsort -command [list $o tick] {b a}\n",
        (4, 24),
    ),
    (
        "proc f {} { set o [T new]; after 10 [list $o tick] }\n",
        (3, 45),
    ),
    (
        "set o [T new]\nafter 10 [namespace code [list $o tick]]\n",
        (4, 34),
    ),
];

#[test]
fn object_receiver_callbacks_are_method_references_2598() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (tail, site) in CALLBACK_ROWS {
            let src = format!("{TICK_CLASS}{tail}");
            assert_eq!(
                refs_in(&src, dialect, 1, 12),
                vec![(1, 11), *site],
                "{dialect}: {tail}"
            );
            // From the callback word itself.
            assert_eq!(
                refs_in(&src, dialect, site.0, site.1 + 1),
                vec![(1, 11), *site],
                "{dialect} (cursor on the callback): {tail}"
            );
            let analysis = analyse(&src, dialect);
            let defs = definition(&src, site.0, site.1 + 1, &analysis);
            assert_eq!(starts(&defs), vec![(1, 11)], "{dialect} definition: {tail}");
        }
    }
}

#[test]
fn object_receiver_callback_renames_with_the_method_2598() {
    let src = format!(
        "{TICK_CLASS}set o [T new]\nafter 10 [list $o tick]\nT create tt\nafter 10 tt tick\n"
    );
    let analysis = analyse(&src, "tcl8.6");
    let registry = CommandRegistry::build_default();
    let edits = rename(
        &src,
        profile("tcl8.6"),
        1,
        12,
        "tock",
        &analysis,
        Some(&registry),
    );
    let mut at: Vec<(u32, u32)> = edits
        .iter()
        .map(|e| (e.range.start_line, e.range.start_character))
        .collect();
    at.sort_unstable();
    assert_eq!(at, vec![(1, 11), (4, 18), (6, 12)]);
}

/// Guards: an unexported method is unreachable through the object command
/// (`unknown method "Tick"`), a receiver of unknown class abstains, a
/// prefix that is only data or is concatenated / expanded is not a call.
#[test]
fn object_receiver_callback_false_positive_guards_2598() {
    let src = "oo::class create T {\n    method tick {args} { return 0 }\n    method Tick {args} { return 1 }\n}\nset o [T new]\nafter 10 [list $o Tick]\nset data [list $o tick]\nafter 10 [list $unknown tick]\nafter 10 [list $o tick]x\nlsort -command {*}[list $o tick] {b a}\n";
    assert_eq!(refs(src, 1, 12), vec![(1, 11)]);
    assert_eq!(refs(src, 2, 12), vec![(2, 11)]);
}

// #2599 — `[self class] m` / `[info object class $o] m` dispatch on the class
// object.

const SELF_CLASS_SRC: &str = "oo::class create C {\n    self method make {} { return 1 }\n    method go {} { [self class] make }\n}\n";
const INFO_CLASS_SRC: &str = "oo::class create C {\n    self method make {} { return 1 }\n}\nset o [C new]\n[info object class $o] make\n";

#[test]
fn self_class_receiver_is_a_class_method_reference_2599() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            refs_in(SELF_CLASS_SRC, dialect, 1, 17),
            vec![(1, 16), (2, 32)],
            "{dialect}"
        );
        assert_eq!(
            refs_in(SELF_CLASS_SRC, dialect, 2, 33),
            vec![(1, 16), (2, 32)],
            "{dialect} (from the call)"
        );
        let analysis = analyse(SELF_CLASS_SRC, dialect);
        assert_eq!(
            starts(&definition(SELF_CLASS_SRC, 2, 33, &analysis)),
            vec![(1, 16)],
            "{dialect}"
        );
    }
}

#[test]
fn info_object_class_receiver_is_a_class_method_reference_2599() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            refs_in(INFO_CLASS_SRC, dialect, 1, 17),
            vec![(1, 16), (4, 23)],
            "{dialect}"
        );
        assert_eq!(
            refs_in(INFO_CLASS_SRC, dialect, 4, 24),
            vec![(1, 16), (4, 23)],
            "{dialect} (from the call)"
        );
        let analysis = analyse(INFO_CLASS_SRC, dialect);
        assert_eq!(
            starts(&definition(INFO_CLASS_SRC, 4, 24, &analysis)),
            vec![(1, 16)],
            "{dialect}"
        );
    }
}

/// Tcl 9's `classmethod` is inherited by the subclass's class object, so
/// `[self class] make` inside `D` and `[info object class $d] make` reach
/// `P::make` (tclsh 9.0.4 prints `p` for both).
#[test]
fn class_object_receiver_follows_classmethod_inheritance_2599() {
    let src = "oo::class create P {\n    classmethod make {} { return p }\n}\noo::class create D {\n    superclass P\n    method go {} { [self class] make }\n}\nset d [D new]\n[info object class $d] make\n";
    assert_eq!(
        refs_in(src, "tcl9.0", 1, 16),
        vec![(1, 16), (5, 32), (8, 23)]
    );
}

/// Guards: a stock `self method` is not inherited (`[self class] make` in a
/// subclass fails with `unknown method`), `[self class]` raises inside a
/// class-side method, and `info object class OBJ CLS` is a membership test.
#[test]
fn class_object_receiver_false_positive_guards_2599() {
    let src = "oo::class create P {\n    self method make {} { return p }\n    self method again {} { [self class] make }\n}\noo::class create D {\n    superclass P\n    method go {} { [self class] make }\n}\nset o [P new]\n[info object class $o P] make\n";
    assert_eq!(refs_in(src, "tcl8.6", 1, 17), vec![(1, 16)]);
    assert_eq!(refs_in(src, "tcl9.0", 1, 17), vec![(1, 16)]);
}

// #2611 — an ensemble without `-map` dispatches to its namespace's exports.

/// `(source, dispatch word position)` for each form of the issue; every one
/// runs `::tool::work` under tclsh 8.6.18 / 9.0.4.
const ENSEMBLE_ROWS: &[(&str, (u32, u32))] = &[
    (
        "namespace eval tool {\n    proc work {args} { return 1 }\n    namespace export work\n    namespace ensemble create\n}\ntool work\n",
        (5, 5),
    ),
    (
        "namespace eval tool {\n    proc work {args} { return 1 }\n    namespace export *\n    namespace ensemble create\n}\ntool work\n",
        (5, 5),
    ),
    (
        "namespace eval tool {\n    proc work {args} { return 1 }\n    namespace export work\n    namespace ensemble create -command ::t2\n}\nt2 work\n",
        (5, 3),
    ),
    (
        "namespace eval tool {\n    proc work {args} { return 1 }\n    namespace ensemble create -subcommands {work}\n}\ntool work\n",
        (4, 5),
    ),
    (
        "namespace eval tool {\n    proc work {args} { return 1 }\n    namespace export *\n    namespace ensemble create\n}\ntool wo\n",
        (5, 5),
    ),
];

/// The written entry that names `work` inside the declaration — a literal
/// `namespace export work` or the `-subcommands {work}` element — when
/// there is one.
fn ensemble_entry(src: &str) -> Option<(u32, u32)> {
    src.lines().enumerate().find_map(|(line, text)| {
        let col = text
            .find("export work")
            .map(|c| c + 7)
            .or_else(|| text.find("{work}").map(|c| c + 1))?;
        Some((u32::try_from(line).ok()?, u32::try_from(col).ok()?))
    })
}

#[test]
fn exported_ensemble_subcommands_are_proc_references_2611() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        for (src, site) in ENSEMBLE_ROWS {
            let mut want = vec![(1, 9), *site];
            want.extend(ensemble_entry(src));
            want.sort_unstable();
            assert_eq!(refs_in(src, dialect, 1, 10), want, "{dialect}: {src}");
            assert_eq!(
                refs_in(src, dialect, site.0, site.1 + 1),
                want,
                "{dialect} (from the dispatch word): {src}"
            );
            let analysis = analyse(src, dialect);
            assert_eq!(
                starts(&definition(src, site.0, site.1 + 1, &analysis)),
                vec![(1, 9)],
                "{dialect} definition: {src}"
            );
        }
    }
}

/// Renaming the proc rewrites the dispatch word and a literal export, so the
/// renamed program still runs (`tool job` → 1 under tclsh 8.6.18 / 9.0.4).
#[test]
fn exported_ensemble_subcommand_renames_with_the_proc_2611() {
    let src = ENSEMBLE_ROWS[0].0;
    let analysis = analyse(src, "tcl8.6");
    let registry = CommandRegistry::build_default();
    let edits = rename(
        src,
        profile("tcl8.6"),
        1,
        10,
        "job",
        &analysis,
        Some(&registry),
    );
    let mut at: Vec<(u32, u32)> = edits
        .iter()
        .map(|e| (e.range.start_line, e.range.start_character))
        .collect();
    at.sort_unstable();
    assert_eq!(at, vec![(1, 9), (2, 21), (5, 5)]);
    assert!(edits.iter().all(|e| e.new_text == "job"));
}

/// Guards: a proc that is not exported is not a subcommand (`unknown or
/// ambiguous subcommand "hidden": must be work`), nor is anything when the
/// namespace exports nothing, and an ambiguous prefix reaches no proc.
#[test]
fn exported_ensemble_false_positive_guards_2611() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        let hidden = "namespace eval tool {\n    proc work {args} { return 1 }\n    proc hidden {args} { return 1 }\n    namespace export work\n    namespace ensemble create\n}\ncatch {tool hidden}\n";
        assert_eq!(refs_in(hidden, dialect, 2, 10), vec![(2, 9)], "{dialect}");
        let none = "namespace eval tool {\n    proc work {args} { return 1 }\n    namespace ensemble create\n}\ncatch {tool work}\n";
        assert_eq!(refs_in(none, dialect, 1, 10), vec![(1, 9)], "{dialect}");
        let ambiguous = "namespace eval tool {\n    proc work {} {}\n    proc worry {} {}\n    namespace export *\n    namespace ensemble create\n}\ncatch {tool wo}\n";
        assert_eq!(
            refs_in(ambiguous, dialect, 1, 10),
            vec![(1, 9)],
            "{dialect}"
        );
    }
}
