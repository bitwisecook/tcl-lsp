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

//! References, code lens, rename, definition and document symbols for
//! **per-object methods** (#2597): `oo::objdefine OBJ method m`, the block
//! form, and `oo::define C self { method m … }`.
//!
//! Every snippet runs under tclsh 8.6.18 and 9.0.4 (identical): a method
//! installed on one object is callable on that object only —
//! `oo::class create C {}; C create one; C create two;
//! oo::objdefine one method ping {} {return pong}; one ping` -> `pong`, and
//! `two ping` -> `unknown method "ping"`.

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::code_lens::code_lenses;
use tcl_lsp_core::definition::{LspRange, definition};
use tcl_lsp_core::document_symbols::document_symbols_from_analysis;
use tcl_lsp_core::references::references;
use tcl_lsp_core::rename::rename;
use tcl_registry::CommandRegistry;

const DIALECTS: [&str; 2] = ["tcl8.6", "tcl9.0"];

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
fn refs(src: &str, dialect: &str, line: u32, col: u32) -> Vec<(u32, u32)> {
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

/// The seven repros of the issue: source, declaration cursor, call cursors,
/// expected reference starts.
struct Repro {
    src: &'static str,
    decl: (u32, u32),
    calls: &'static [(u32, u32)],
    expect: &'static [(u32, u32)],
}

const REPROS: &[Repro] = &[
    // 1. named object, inline form
    Repro {
        src: "oo::class create C {}\nC create one\noo::objdefine one method ping {} { return pong }\none ping\n",
        decl: (2, 26),
        calls: &[(3, 5)],
        expect: &[(2, 25), (3, 4)],
    },
    // 2. variable receiver
    Repro {
        src: "oo::class create C {}\nset o [C new]\noo::objdefine $o method ping {} { return pong }\n$o ping\n",
        decl: (2, 27),
        calls: &[(3, 4)],
        expect: &[(2, 24), (3, 3)],
    },
    // 3. block form
    Repro {
        src: "oo::class create C {}\nC create one\noo::objdefine one {\n    method ping {} { return 1 }\n}\none ping\n",
        decl: (3, 12),
        calls: &[(5, 5)],
        expect: &[(3, 11), (5, 4)],
    },
    // 4. block form with a `my` call from a sibling method
    Repro {
        src: "oo::class create C {}\nC create one\noo::objdefine one {\n    method ping {} { return 1 }\n    method go {} { my ping }\n}\none ping\none go\n",
        decl: (3, 12),
        calls: &[(4, 23), (6, 5)],
        expect: &[(3, 11), (4, 22), (6, 4)],
    },
    // 5. `oo::object create`
    Repro {
        src: "oo::object create solo\noo::objdefine solo method ping {} { return 1 }\nsolo ping\n",
        decl: (1, 27),
        calls: &[(2, 6)],
        expect: &[(1, 26), (2, 5)],
    },
    // 6. class object receiver
    Repro {
        src: "oo::class create C {}\noo::objdefine C method make {} { return 1 }\nC make\n",
        decl: (1, 24),
        calls: &[(2, 3)],
        expect: &[(1, 23), (2, 2)],
    },
    // 7. `oo::define C self { … }`
    Repro {
        src: "oo::class create C {}\noo::define C self {\n    method make {} { return 1 }\n}\nC make\n",
        decl: (2, 12),
        calls: &[(4, 3)],
        expect: &[(2, 11), (4, 2)],
    },
];

#[test]
fn references_cover_every_repro_from_declaration_and_call_2597() {
    for dialect in DIALECTS {
        for (n, repro) in REPROS.iter().enumerate() {
            let expect = repro.expect.to_vec();
            assert_eq!(
                refs(repro.src, dialect, repro.decl.0, repro.decl.1),
                expect,
                "{dialect} repro {} from the declaration",
                n + 1
            );
            for call in repro.calls {
                assert_eq!(
                    refs(repro.src, dialect, call.0, call.1),
                    expect,
                    "{dialect} repro {} from the call at {call:?}",
                    n + 1
                );
            }
        }
    }
}

/// Without the declaration, the references are the call sites alone.
#[test]
fn references_without_declaration_are_the_call_sites_2597() {
    let src = REPROS[3].src;
    let analysis = analyse(src, "tcl9.0");
    let out = references(src, profile("tcl9.0"), 3, 12, &analysis, false);
    assert_eq!(starts(&out), vec![(4, 22), (6, 4)]);
}

/// A method installed on `one` is not credited with another instance's calls.
#[test]
fn another_instance_of_the_class_is_not_a_call_site_2597() {
    let src = "oo::class create C {}\nC create one\nC create two\noo::objdefine one method ping {} { return pong }\none ping\ncatch {two ping}\n";
    for dialect in DIALECTS {
        assert_eq!(
            refs(src, dialect, 3, 26),
            vec![(3, 25), (4, 4)],
            "{dialect}"
        );
    }
}

/// Two unrelated locals named `o` in different procs are different objects.
#[test]
fn same_named_locals_in_other_frames_are_not_call_sites_2597() {
    let src = "oo::class create C {}\nproc a {} {\n    set o [C new]\n    oo::objdefine $o method ping {} { return 1 }\n    $o ping\n}\nproc b {} {\n    set o [C new]\n    catch {$o ping}\n}\n";
    for dialect in DIALECTS {
        assert_eq!(
            refs(src, dialect, 3, 29),
            vec![(3, 28), (4, 7)],
            "{dialect}"
        );
    }
}

/// A class method of the same name is a different member: the class's own
/// references do not include the per-object method's calls, and the
/// per-object method's do not include the class's.
#[test]
fn per_object_method_and_same_named_class_method_stay_apart_2597() {
    let src = "oo::class create C {\n    method ping {} { return class }\n}\nC create one\nC create two\noo::objdefine one method ping {} { return object }\none ping\ntwo ping\n";
    for dialect in DIALECTS {
        assert_eq!(
            refs(src, dialect, 5, 26),
            vec![(5, 25), (6, 4)],
            "{dialect}"
        );
    }
}

#[test]
fn definition_of_my_call_inside_a_per_object_method_2597() {
    let src = REPROS[3].src;
    let analysis = analyse(src, "tcl9.0");
    let out = definition(src, 4, 23, &analysis);
    assert_eq!(starts(&out), vec![(3, 11)]);
}

fn lens_titles(src: &str, dialect: &str) -> Vec<(u32, String)> {
    let analysis = analyse(src, dialect);
    let mut out: Vec<(u32, String)> = code_lenses(src, profile(dialect), Some(&analysis), None, "")
        .into_iter()
        .map(|l| (l.range.start_line, l.command_title))
        .collect();
    out.sort();
    out
}

#[test]
fn code_lens_counts_the_call_sites_of_a_per_object_method_2597() {
    for dialect in DIALECTS {
        // Repro 1: one call; the class lens on line 0 is `C`'s own.
        let lenses = lens_titles(REPROS[0].src, dialect);
        assert!(
            lenses.contains(&(2, "1 reference".to_owned())),
            "{dialect}: {lenses:?}"
        );
        // Repro 4: `ping` is called through `my` and from outside; `go` once.
        let lenses = lens_titles(REPROS[3].src, dialect);
        assert!(
            lenses.contains(&(3, "2 references".to_owned())),
            "{dialect}: {lenses:?}"
        );
        assert!(
            lenses.contains(&(4, "1 reference".to_owned())),
            "{dialect}: {lenses:?}"
        );
        // Repro 7: the class-object method.
        let lenses = lens_titles(REPROS[6].src, dialect);
        assert!(
            lenses.contains(&(2, "1 reference".to_owned())),
            "{dialect}: {lenses:?}"
        );
    }
}

#[test]
fn per_object_lens_qname_round_trips_2597() {
    let src = REPROS[0].src;
    let analysis = analyse(src, "tcl9.0");
    let lens = code_lenses(src, profile("tcl9.0"), Some(&analysis), None, "")
        .into_iter()
        .find(|l| l.range.start_line == 2)
        .expect("lens on the objdefine method");
    assert_eq!(lens.qname, "one::objdefine-method::ping");
    assert!(tcl_lsp_core::code_lens::lens_qname_exists(
        &analysis,
        &lens.qname
    ));
    assert!(!tcl_lsp_core::code_lens::lens_qname_exists(
        &analysis,
        "two::objdefine-method::ping"
    ));
}

fn renamed(src: &str, dialect: &str, line: u32, col: u32, new_name: &str) -> Option<String> {
    let analysis = analyse(src, dialect);
    let registry = CommandRegistry::build_default();
    let mut edits = rename(
        src,
        profile(dialect),
        line,
        col,
        new_name,
        &analysis,
        Some(&registry),
    );
    if edits.is_empty() {
        return None;
    }
    // Apply back to front; every fixture edit is single-line.
    edits.sort_by_key(|e| std::cmp::Reverse((e.range.start_line, e.range.start_character)));
    let mut lines: Vec<String> = src.split('\n').map(str::to_owned).collect();
    for e in edits {
        let line = &mut lines[e.range.start_line as usize];
        let (a, b) = (
            e.range.start_character as usize,
            e.range.end_character as usize,
        );
        line.replace_range(a..b, &e.new_text);
    }
    Some(lines.join("\n"))
}

#[test]
fn rename_rewrites_the_declaration_and_every_call_on_that_object_2597() {
    for dialect in DIALECTS {
        for (n, repro) in REPROS.iter().enumerate() {
            let out = renamed(repro.src, dialect, repro.decl.0, repro.decl.1, "pong2")
                .unwrap_or_else(|| panic!("{dialect} repro {}: no edits", n + 1));
            assert_eq!(
                out.matches("pong2").count(),
                repro.expect.len(),
                "{dialect} repro {}:\n{out}",
                n + 1
            );
        }
        // From a call site too.
        let out = renamed(REPROS[3].src, dialect, 6, 5, "pang").expect("edits");
        assert!(
            out.contains("method pang {}") && out.contains("my pang") && out.contains("one pang")
        );
        assert!(out.contains("one go"), "other members untouched:\n{out}");
    }
}

#[test]
fn rename_leaves_another_instance_alone_2597() {
    let src = "oo::class create C {}\nC create one\nC create two\noo::objdefine one method ping {} { return pong }\none ping\ncatch {two ping}\n";
    let out = renamed(src, "tcl9.0", 3, 26, "pang").expect("edits");
    assert!(
        out.contains("one pang") && out.contains("two ping"),
        "{out}"
    );
}

/// Renaming onto an existing per-object method would replace it, and a
/// renamed method that the object `unexport`s would leave that word behind.
#[test]
fn rename_refuses_unsafe_destinations_2597() {
    let clash = "oo::object create solo\noo::objdefine solo {\n    method a {} {}\n    method b {} {}\n}\nsolo a\n";
    assert_eq!(renamed(clash, "tcl9.0", 2, 12, "b"), None);
    let unexported =
        "oo::object create solo\noo::objdefine solo {\n    method a {} {}\n    unexport a\n}\n";
    assert_eq!(renamed(unexported, "tcl9.0", 2, 12, "z"), None);
}

#[test]
fn document_symbols_list_the_object_and_its_methods_2597() {
    for dialect in DIALECTS {
        let src = REPROS[4].src;
        let analysis = analyse(src, dialect);
        let symbols = document_symbols_from_analysis(src, &analysis);
        let solo = symbols
            .iter()
            .find(|s| s.name == "solo")
            .unwrap_or_else(|| panic!("{dialect}: no `solo` symbol in {symbols:?}"));
        assert_eq!(solo.children.len(), 1);
        assert_eq!(solo.children[0].name, "ping");
        // The child sits inside the parent's range.
        assert!(
            (solo.range.start_line, solo.range.start_character)
                <= (
                    solo.children[0].range.start_line,
                    solo.children[0].range.start_character
                )
        );
    }
}

#[test]
fn class_method_references_skip_the_object_that_overrides_it_2597() {
    let src = "oo::class create C {\n    method ping {} { return class }\n}\nC create one\nC create two\noo::objdefine one method ping {} { return object }\none ping\ntwo ping\n";
    for dialect in DIALECTS {
        assert_eq!(
            refs(src, dialect, 1, 12),
            vec![(1, 11), (7, 4)],
            "{dialect}"
        );
    }
}

/// `foreach o {::a ::b} { oo::objdefine $o method probe … }` gives *both*
/// objects the method (tclsh 8.6.18 / 9.0.4): each `OBJ probe` is a call site.
#[test]
fn loop_defined_method_is_reached_by_every_object_command_2597() {
    let src = "oo::object create ::a\noo::object create ::b\nforeach o {::a ::b} {\n    oo::objdefine $o method probe {} { return 1 }\n}\n::a probe\n::b probe\n";
    for dialect in DIALECTS {
        assert_eq!(
            refs(src, dialect, 3, 31),
            vec![(3, 28), (5, 4), (6, 4)],
            "{dialect}"
        );
    }
}

/// 0-based `(line, col)` of the `nth` (1-based) `needle`, `offset` bytes in.
fn at(src: &str, needle: &str, nth: usize, offset: usize) -> (u32, u32) {
    let start = src
        .match_indices(needle)
        .nth(nth - 1)
        .unwrap_or_else(|| panic!("no occurrence {nth} of {needle:?}"))
        .0
        + offset;
    let line = src[..start].matches('\n').count();
    let col = start - src[..start].rfind('\n').map_or(0, |nl| nl + 1);
    (
        u32::try_from(line).expect("line"),
        u32::try_from(col).expect("col"),
    )
}

/// The PR #2683 review repro: a per-object `filter` names the method, and a
/// later `deletemethod` retracts it.  Under tclsh 8.6.18 / 9.0.4 `solo hi`
/// prints `TRACE` then `hi`, and the `deletemethod` succeeds; renaming only
/// the declaration silently disables the filter and makes `deletemethod`
/// error (`method trace does not exist`).
const FILTERED: &str = "oo::object create solo\n\
oo::objdefine solo { method trace {} {puts TRACE; next}; method hi {} {puts hi}; filter trace }\n\
solo hi\n\
oo::objdefine solo deletemethod trace\n\
solo hi\n";

#[test]
fn object_definition_words_are_references_of_a_per_object_method_2683() {
    let (dl, dc) = at(FILTERED, "method trace", 1, 7);
    for dialect in DIALECTS {
        assert_eq!(
            refs(FILTERED, dialect, dl, dc),
            vec![
                (dl, dc),
                at(FILTERED, "filter trace", 1, 7),
                at(FILTERED, "deletemethod trace", 1, 13),
            ],
            "{dialect}"
        );
    }
}

#[test]
fn rename_rewrites_filter_and_deletemethod_words_2683() {
    let (dl, dc) = at(FILTERED, "method trace", 1, 7);
    for dialect in DIALECTS {
        let out = renamed(FILTERED, dialect, dl, dc, "tr").expect("edits");
        assert_eq!(
            out,
            FILTERED
                .replace("trace", "tr")
                .replace("puts tr", "puts TRACE"),
            "{dialect}"
        );
    }
}

/// The single-call forms — `oo::objdefine solo filter m`, `renamemethod m …`
/// (old-name word only) and `forward f my m` — name the method too.  The
/// same words on another object (`other`) are a different method and stay.
/// tclsh 8.6.18 / 9.0.4 run the original and the renamed program alike.
const SPREAD: &str = "oo::object create solo\n\
oo::object create other\n\
oo::objdefine solo method trace {args} {puts TRACE; next {*}$args}\n\
oo::objdefine solo method hi {} {puts hi}\n\
oo::objdefine solo forward fw my trace\n\
oo::objdefine other method trace {args} {puts OTHER; next {*}$args}\n\
oo::objdefine other method hi {} {puts ohi}\n\
oo::objdefine other filter trace\n\
oo::objdefine solo filter trace\n\
solo hi\n\
other hi\n\
oo::objdefine solo renamemethod trace trace2\n\
oo::objdefine solo filter\n\
oo::objdefine solo deletemethod trace2\n";

#[test]
fn single_call_definition_words_are_references_2683() {
    let (dl, dc) = at(SPREAD, "method trace", 1, 7);
    for dialect in DIALECTS {
        assert_eq!(
            refs(SPREAD, dialect, dl, dc),
            vec![
                (dl, dc),
                at(SPREAD, "my trace", 1, 3),
                at(SPREAD, "filter trace", 2, 7),
                at(SPREAD, "renamemethod trace", 1, 13),
            ],
            "{dialect}"
        );
        let out = renamed(SPREAD, dialect, dl, dc, "tr").expect("edits");
        assert!(
            out.contains("solo method tr {args}")
                && out.contains("forward fw my tr\n")
                && out.contains("solo filter tr\n")
                && out.contains("renamemethod tr trace2\n"),
            "{dialect}:\n{out}"
        );
        // `other`'s method and filter are untouched.
        assert!(
            out.contains("other method trace {args}") && out.contains("other filter trace\n"),
            "{dialect}:\n{out}"
        );
        assert_eq!(
            out.matches("tr ").count() + out.matches("tr\n").count(),
            4,
            "{out}"
        );
    }
}

/// A block the reference scan cannot reach — here an `oo::objdefine` inside
/// a class's method body — may hold a word naming the method, so the rename
/// is refused rather than emitted partially.
#[test]
fn rename_refuses_when_an_object_definition_block_is_out_of_reach_2683() {
    let src = "oo::object create solo\n\
oo::objdefine solo method trace {args} {next {*}$args}\n\
oo::class create K {\n    method arm {} { oo::objdefine solo filter trace }\n}\n";
    let (dl, dc) = at(src, "method trace", 1, 7);
    for dialect in DIALECTS {
        assert_eq!(renamed(src, dialect, dl, dc, "tr"), None, "{dialect}");
    }
}
