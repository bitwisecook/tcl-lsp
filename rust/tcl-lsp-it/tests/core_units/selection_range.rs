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

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_symbols::selection_range::SelectionRange;

#[path = "fixtures/selection_range.rs"]
mod selection_range_fixture;
use selection_range_fixture::selection_range;

#[test]
fn original_selection_uses_retained_bodies_and_declines_stale_body_roles() {
    super::install_surfaces();
    // Implementation contract: naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    let source = "proc p {} {\n puts [list inner]\n}\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let ranges = selection_range(source, 1, 13, Some(&analysis));
    assert!(ranges.iter().any(|range| range.range.start_line == 1
        && range.range.start_character == 7
        && range.range.end_character == 17));
    let stale = source.replace("inner", "other");
    let ranges = selection_range(&stale, 1, 13, Some(&analysis));
    assert!(!ranges.iter().any(|range| range.range.start_line == 1
        && range.range.start_character == 7
        && range.range.end_character == 17));
}

#[test]
fn selection_range_chain_grows_outward() {
    super::install_surfaces();
    let src = "set x 1\nputs hi\n";
    let ranges = selection_range(src, 0, 5, None);
    assert_ne!(ranges, [] as [SelectionRange; 0]);
    // Innermost should be the word `1` (or `x` if cursor was earlier).
    let inner = &ranges[0];
    assert_eq!(inner.range.start_line, 0);
    // Each subsequent range must strictly contain its child.
    for w in ranges.windows(2) {
        let child = &w[0];
        let parent = &w[1];
        assert!(parent.range.start_line <= child.range.start_line);
        assert!(parent.range.end_line >= child.range.end_line);
    }
}

/// An empty document yields exactly one link, not none — the old name
/// said the opposite, and its `x || !x` assertion was true of every
/// value, so it tested only that the call returned (#2072).
///
/// One link rather than two is the load-bearing part: the line range and
/// the whole-document range both come out as `(0,0)-(0,0)` here, and
/// `dedup` collapses them. Without that collapse the client is handed a
/// chain whose "grow" step does not grow — commenting out the `dedup`
/// call makes this fail with `left: 2, right: 1`.
#[test]
fn empty_source_still_yields_a_document_range() {
    super::install_surfaces();
    let ranges = selection_range("", 0, 0, None);
    assert_eq!(ranges.len(), 1, "{ranges:?}");
    let doc = &ranges[0];
    assert_eq!(
        (
            doc.range.start_line,
            doc.range.start_character,
            doc.range.end_line,
            doc.range.end_character
        ),
        (0, 0, 0, 0),
        "the one range covers the whole (empty) document"
    );
    assert!(doc.parent_index.is_none(), "it is the outermost range");
}

#[test]
fn cursor_in_whitespace_still_emits_line_and_doc_ranges() {
    super::install_surfaces();
    let src = "  \n  \n";
    let ranges = selection_range(src, 0, 1, None);
    // No word match; we still get line + doc ranges.
    assert!(ranges.len() >= 2);
}

#[test]
fn command_segment_inserted_between_word_and_line_with_semicolon() {
    super::install_surfaces();
    // `set x 1; puts $x` — cursor in the second command,
    // command segment is `puts $x`, line is the whole line.
    // Expect 4 chain links: word → command segment → line
    // → document.
    let src = "set x 1; puts $x\n";
    let ranges = selection_range(src, 0, 12, None);
    assert!(ranges.len() >= 4, "chain too short: {ranges:?}");
    // Same-line links (word, segment, line) must
    // nest by character span; the outermost document
    // link spans multiple lines, so we check it with
    // line-aware containment instead.
    for w in ranges.windows(2) {
        let child = &w[0];
        let parent = &w[1];
        let contains = if parent.range.start_line == parent.range.end_line
            && child.range.start_line == child.range.end_line
            && parent.range.start_line == child.range.start_line
        {
            parent.range.start_character <= child.range.start_character
                && parent.range.end_character >= child.range.end_character
        } else {
            parent.range.start_line <= child.range.start_line
                && parent.range.end_line >= child.range.end_line
        };
        assert!(
            contains,
            "parent {parent:?} doesn't contain child {child:?}",
        );
    }
    // Command segment should start at column 9 (after
    // `; `) and end before any trailing whitespace.
    let seg = &ranges[1];
    assert_eq!(seg.range.start_character, 9, "{seg:?}");
}

#[test]
fn command_segment_omitted_when_coincident_with_line() {
    super::install_surfaces();
    // `puts hi\n` — no `;`, no whitespace around the
    // command.  The command segment would equal the line
    // range, so the rich link is suppressed and the chain
    // is just word → line → doc.
    let src = "puts hi\n";
    let ranges = selection_range(src, 0, 5, None);
    // No duplicate ranges by start/end char.
    for w in ranges.windows(2) {
        assert!(
            w[0].range.start_character != w[1].range.start_character
                || w[0].range.end_character != w[1].range.end_character,
            "duplicate range pair: {ranges:?}",
        );
    }
}

#[test]
fn command_segment_emitted_with_leading_whitespace() {
    super::install_surfaces();
    // `    set x 1\n` — leading whitespace.  Command
    // segment starts at column 4, line range starts at 0.
    // The rich link should be present.
    let src = "    set x 1\n";
    let ranges = selection_range(src, 0, 6, None);
    // Find the command segment (between word and line).
    let starts: Vec<u32> = ranges.iter().map(|r| r.range.start_character).collect();
    // Expect at least one range starting at column 4
    // (segment) and one starting at column 0 (line + doc).
    assert!(
        starts.contains(&4),
        "expected segment starting at col 4; got starts={starts:?}",
    );
    assert!(
        starts.contains(&0),
        "expected line / doc range starting at col 0; got starts={starts:?}",
    );
}

#[test]
fn parent_indices_form_outward_chain() {
    super::install_surfaces();
    let src = "set x 1; puts $x\n";
    let ranges = selection_range(src, 0, 12, None);
    // Every link except the outermost should have its
    // `parent_index` pointing to the next link in the
    // Vec.
    for (i, r) in ranges.iter().enumerate() {
        if i + 1 < ranges.len() {
            assert_eq!(r.parent_index, Some(i + 1), "link {i}: {r:?}");
        } else {
            assert_eq!(r.parent_index, None, "outermost link {i}: {r:?}");
        }
    }
}

#[test]
fn command_segment_uses_segmenter_between_semicolons() {
    super::install_surfaces();
    let line = "a 1; b 2; c 3";
    let spans = selection_range(line, 0, 6, None);
    assert!(
        spans
            .iter()
            .any(|range| { range.range.start_character == 5 && range.range.end_character == 8 })
    );
}

#[test]
fn command_segment_trims_whitespace() {
    super::install_surfaces();
    let line = "  set x 1  ";
    let spans = selection_range(line, 0, 5, None);
    assert!(
        spans
            .iter()
            .any(|range| { range.range.start_character == 2 && range.range.end_character == 9 })
    );
}

#[test]
fn command_segment_does_not_split_literal_semicolon_in_braces() {
    super::install_surfaces();
    let src = "foo {a; b} c";
    let spans = selection_range(src, 0, 6, None);
    assert!(spans.iter().any(|range| {
        range.range.start_character == 0
            && range.range.end_character == u32::try_from(src.encode_utf16().count()).unwrap()
    }));
}

fn analyse(source: &str) -> AnalysisResult {
    let mut a = tcl_diagnostics::analyser::Analyser::new();
    a.analyse(source, "tcl8.6").clone()
}

#[test]
fn chain_is_strictly_nested_for_mid_line_body() {
    super::install_surfaces();
    // A single-line-ish proc whose body ends mid-line
    // (`set x 1 }` on line 1) must still yield a strictly-nested chain —
    // every range contained by its outward neighbour.
    let src = "proc foo {} {\n    set x 1 }\n";
    let analysis = analyse(src);
    let ranges = selection_range(src, 1, 5, Some(&analysis));
    assert!(ranges.len() >= 2, "{ranges:?}");
    // Each range must be contained by its parent (the next outward link).
    let key = |l: u32, c: u32| (l, c);
    for r in &ranges {
        let Some(pi) = r.parent_index else { continue };
        let p = &ranges[pi];
        assert!(
            key(p.range.start_line, p.range.start_character)
                <= key(r.range.start_line, r.range.start_character),
            "parent must start at/before child: parent={:?} child={:?}",
            p.range,
            r.range,
        );
        assert!(
            key(r.range.end_line, r.range.end_character)
                <= key(p.range.end_line, p.range.end_character),
            "parent must end at/after child: parent={:?} child={:?}",
            p.range,
            r.range,
        );
    }
}

#[test]
fn analysis_chain_adds_enclosing_proc_body() {
    super::install_surfaces();
    // Cursor inside the proc body — should add a link
    // covering the body, between line and document.
    let src = "proc greet {} {\n    set x 1\n}\n";
    let analysis = analyse(src);
    let ranges = selection_range(src, 1, 8, Some(&analysis));
    // Strict containment removes a line/command link when clamping makes
    // it equal to the proc body: word + body + document is the minimal
    // valid chain here.
    assert!(ranges.len() >= 3, "{ranges:?}");
    // Find the body link — its start_line should be 0
    // (the opening `{` line) and end_line >= 2.
    let body_link = ranges
        .iter()
        .find(|r| r.range.start_line == 0 && r.range.end_line >= 2);
    assert!(body_link.is_some(), "expected body link; got {ranges:?}");
}

#[test]
fn analysis_chain_skips_body_when_cursor_outside() {
    super::install_surfaces();
    // Cursor on the line AFTER the proc body.  No
    // enclosing-body link should appear.
    let src = "proc greet {} {\n    set x 1\n}\nset z 9\n";
    let analysis = analyse(src);
    let ranges = selection_range(src, 3, 5, Some(&analysis));
    // No range covers lines 0–2 inclusive (the body).
    let has_body = ranges
        .iter()
        .any(|r| r.range.start_line == 0 && r.range.end_line == 2);
    assert!(!has_body, "unexpected body link: {ranges:?}");
}

#[test]
fn analysis_chain_orders_inner_body_before_outer_class() {
    super::install_surfaces();
    // Method body inside a class body.  Cursor inside the
    // method body should yield the method body first, then
    // the class body.
    let src = "oo::class create C {\n    method m {} {\n        set x 1\n    }\n}\n";
    let analysis = analyse(src);
    let ranges = selection_range(src, 2, 16, Some(&analysis));
    // Multi-line links are (in chain order, innermost first):
    // method body, class body, document.  The document link
    // is always the very last one — drop it before checking
    // the body ordering.
    let multi_line: Vec<&SelectionRange> = ranges
        .iter()
        .filter(|r| r.range.start_line != r.range.end_line)
        .collect();
    assert!(
        multi_line.len() >= 3,
        "expected method-body + class-body + doc; got {ranges:?}",
    );
    // Drop the document link (the last one).
    let bodies = &multi_line[..multi_line.len() - 1];
    assert!(
        bodies.len() >= 2,
        "expected ≥2 enclosing-body links; got {bodies:?}",
    );
    // Each body's span should be no wider than the next.
    let width = |r: &SelectionRange| r.range.end_line - r.range.start_line;
    for win in bodies.windows(2) {
        assert!(
            width(win[0]) <= width(win[1]),
            "expected innermost-first body ordering, got {bodies:?}",
        );
    }
}

#[test]
fn continuation_and_multiline_bracket_cursor_keep_command_parent_nested() {
    super::install_surfaces();
    let src = "set result [format %s \\\n    [string toupper value]]\n";
    // Cursor on the second physical line, inside the nested bracket word.
    // The generic substitution traversal selects that innermost command,
    // not the outer multiline `set` command.
    let ranges = selection_range(src, 1, 19, None);
    assert!(ranges.len() >= 3, "{ranges:?}");
    let command = &ranges[1].range;
    assert_eq!((command.start_line, command.end_line), (1, 1), "{ranges:?}");
    // The immediate parent is the innermost command, followed by its
    // physical line; every parent remains a true containment range.
    for link in &ranges {
        if let Some(parent) = link.parent_index {
            let parent = &ranges[parent].range;
            assert!(
                (parent.start_line, parent.start_character)
                    <= (link.range.start_line, link.range.start_character)
                    && (link.range.end_line, link.range.end_character)
                        <= (parent.end_line, parent.end_character),
                "non-nested selection chain: {ranges:?}"
            );
        }
    }
    assert!(ranges.windows(2).all(|pair| pair[0].range != pair[1].range));
}

#[test]
fn nested_proc_command_is_innermost_with_and_without_analysis() {
    super::install_surfaces();
    let src = "proc p {} {\n :::if {1} {\n  set value [string toupper \\\n    local]\n }\n}\n";
    let analysed = analyse(src);
    for analysis in [None, Some(&analysed)] {
        let ranges = selection_range(src, 3, 5, analysis);
        assert!(
            ranges.windows(2).all(|pair| {
                (pair[1].range.start_line, pair[1].range.start_character)
                    < (pair[0].range.start_line, pair[0].range.start_character)
                    || (pair[0].range.end_line, pair[0].range.end_character)
                        < (pair[1].range.end_line, pair[1].range.end_character)
            }),
            "{ranges:?}"
        );
    }
}

#[test]
fn command_substitutions_choose_the_innermost_multiline_command_once() {
    super::install_surfaces();
    let src = "set result [list [string toupper \\\n    local]]\n";
    let ranges = selection_range(src, 1, 5, None);
    assert!(ranges.windows(2).all(|pair| pair[0].range != pair[1].range));
}

#[test]
fn aliased_registry_body_and_nested_substitution_choose_inner_command() {
    super::install_surfaces();
    let src = concat!(
        "interp alias {} branch {} if\n",
        "branch {1} {\n",
        " set result [list [string toupper local]]\n",
        "}\n",
    );
    let ranges = selection_range(src, 2, 39, None);
    assert!(ranges.windows(2).all(|pair| pair[0].range != pair[1].range));
}
