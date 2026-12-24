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

use tcl_ide_edit::refactor::{Refactoring, extract_variable};
use tcl_lexer::LineIndex;

fn run_with_dialect(
    source: &str,
    start: u32,
    end: u32,
    name: &str,
    dialect: &str,
) -> Option<Refactoring> {
    let analysis = tcl_irules::analyser().analyse(source, dialect);
    extract_variable(
        source,
        (start, end),
        name,
        &analysis,
        &LineIndex::new(source),
    )
}

fn run(source: &str, start: u32, end: u32, name: &str) -> Option<Refactoring> {
    run_with_dialect(source, start, end, name, "f5-irules")
}

fn run_logical(source: &str, start: u32, end: u32, name: &str) -> Option<Refactoring> {
    run_with_dialect(source, start, end, name, "tcl")
}

fn proposal(source: &str, selected: &str, name: &str) -> Option<Refactoring> {
    let start = u32::try_from(source.find(selected)?).ok()?;
    run_logical(
        source,
        start,
        start + u32::try_from(selected.len()).ok()?,
        name,
    )
}

#[test]
fn logical_complete_value_words_keep_explicit_compatibility_behaviour() {
    crate::install_surfaces();
    // Implementation contract: naming.refactor.logical-single-word-extraction
    // docs/design/analysis/name-resolution-proofs/refactor-logical-single-word-extraction.md
    let source = "puts {salt and pepper}";
    let action = run_logical(source, 5, u32::try_from(source.len()).unwrap(), "seasoning").unwrap();
    assert!(action.disabled.is_none());
    assert_eq!(
        action.try_apply(source).unwrap(),
        "set seasoning {salt and pepper}\nputs $seasoning"
    );
    let source = "puts [string length $name]";
    let action = run_logical(source, 5, u32::try_from(source.len()).unwrap(), "length").unwrap();
    assert!(
        action
            .try_apply(source)
            .unwrap()
            .contains("set length [string length $name]")
    );
}

#[test]
fn logical_invalid_multiword_value_never_becomes_a_four_argument_set() {
    crate::install_surfaces();
    // Implementation contract: naming.refactor.logical-single-word-extraction
    // docs/design/analysis/name-resolution-proofs/refactor-logical-single-word-extraction.md
    let source = "puts helper {a and b} $x";
    assert!(run(source, 5, u32::try_from(source.len()).unwrap(), "result").is_none());
    assert!(
        run("puts $a + $b", 5, 12, "result").is_none(),
        "an absent independently selected logical expression parser is not operator advice"
    );
    assert!(run("puts literal", 5, 12, "a b").is_none());
    assert!(run("puts literal", 5, 12, "arr(k)").is_none());
    assert!(run("puts a; puts b", 5, 14, "result").is_none());
    assert!(run("puts literal", 0, 0, "result").is_none());
}

#[test]
fn logical_one_line_body_insertion_remains_inside_the_original_body() {
    crate::install_surfaces();
    // Implementation contract: naming.refactor.logical-single-word-extraction
    // docs/design/analysis/name-resolution-proofs/refactor-logical-single-word-extraction.md
    let source = "proc p {} {puts literal}";
    let start = u32::try_from(source.find("literal").unwrap()).unwrap();
    let action = run_logical(source, start, start + 7, "result").unwrap();
    assert_eq!(
        action.try_apply(source).unwrap(),
        "proc p {} {set result literal; puts $result}"
    );
}

#[test]
fn original_source_recipe_keeps_supported_edits_and_declines_capture_or_reordering() {
    crate::install_surfaces();
    let source = "puts [string length $name]";
    let action = proposal(source, "[string length $name]", "length").unwrap();
    assert!(action.disabled.is_none());
    assert_eq!(
        action.try_apply(source).unwrap(),
        "set length [string length $name]\nputs $length"
    );
    assert!(proposal("puts $value; puts literal", "literal", "value").is_none());
    assert!(proposal("proc p {value} {puts literal}", "literal", "value").is_none());
    assert!(
        proposal(
            "puts $channel [string length $name]",
            "[string length $name]",
            "length"
        )
        .is_none()
    );
    assert!(proposal("info locals; puts literal", "literal", "value").is_none());
}

#[test]
fn logical_scalar_value_closers_are_preserved_and_stale_sources_decline() {
    crate::install_surfaces();
    let source = "puts ${source}\nputs done\n";
    let end = u32::try_from("puts ${source}".len()).unwrap();
    let action = run_logical(source, 5, end, "value").expect("complete original scalar value word");
    assert!(action.disabled.is_none());
    assert_eq!(
        action.try_apply(source).unwrap(),
        "set value ${source}\nputs $value\nputs done\n"
    );
    assert!(run_logical("puts ${changed}\nputs done\n", 5, end, "value").is_none());
}

#[test]
fn unlicensed_extraction_rejects_invalid_names_and_incomplete_words() {
    crate::install_surfaces();
    let source = "proc p {} {puts literal}; p";
    let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
    let index = LineIndex::new(source);
    let start = u32::try_from(source.find("literal").unwrap()).unwrap();
    let valid = extract_variable(source, (start, start + 7), "result", &analysis, &index).unwrap();
    assert!(valid.disabled.is_some());
    assert_eq!(valid.edits, [] as [tcl_ide_edit::refactor::RefactorEdit; 0]);
    for name in ["a b", "arr(k)", "ns::result", "::result", "", "a; puts x"] {
        assert!(extract_variable(source, (start, start + 7), name, &analysis, &index).is_none());
    }
    let unicode = extract_variable(source, (start, start + 7), "café", &analysis, &index).unwrap();
    assert!(unicode.disabled.is_some());
    assert_eq!(
        unicode.edits,
        [] as [tcl_ide_edit::refactor::RefactorEdit; 0]
    );
    assert!(extract_variable(source, (start, start + 6), "result", &analysis, &index).is_none());
    let multiword = "puts helper {a and b} $x";
    let analysis = tcl_irules::analyser().analyse(multiword, "tcl8.6");
    assert!(
        extract_variable(
            multiword,
            (5, u32::try_from(multiword.len()).unwrap()),
            "result",
            &analysis,
            &LineIndex::new(multiword)
        )
        .is_none()
    );
}

#[test]
fn extraction_rechecks_that_the_inserted_store_and_read_share_a_name() {
    crate::install_surfaces();
    let source = "puts 123";
    for name in ["value", "other"] {
        let action = run_logical(source, 5, 8, name).unwrap();
        assert_eq!(
            action.try_apply(source).unwrap(),
            format!("set {name} 123\nputs ${name}")
        );
    }

    let occupied = "set value 456\nputs 123";
    assert!(run_logical(occupied, 19, 22, "value").is_none());
    assert!(run_logical(source, 5, 8, "other$").is_none());
    let rebound = "proc set args {}\nputs 123";
    assert!(run_logical(rebound, 22, 25, "value").is_none());
}

fn edits_offered(action: Option<&Refactoring>) -> bool {
    action.is_some_and(|action| !action.edits.is_empty())
}

fn selection(source: &str, selected: &str) -> (u32, u32) {
    let start = u32::try_from(source.find(selected).unwrap()).unwrap();
    (start, start + u32::try_from(selected.len()).unwrap())
}

/// The new `set` goes inside the `foreach` body, in front of the command it
/// feeds: tclsh 8.4–9.1 print `1 2 2` before and after (#2630).
#[test]
fn extraction_stays_inside_the_loop_body_2630() {
    crate::install_surfaces();
    let source = "set i 0\nforeach n {a b} { puts [incr i] }\nputs $i\n";
    let (start, end) = selection(source, "[incr i]");
    for dialect in ["tcl", "tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        let action = run_with_dialect(source, start, end, "result", dialect).unwrap();
        assert_eq!(
            action.try_apply(source).unwrap(),
            "set i 0\nforeach n {a b} { set result [incr i]; puts $result }\nputs $i\n",
            "{dialect}"
        );
    }
}

/// The new variable takes a name nothing in the source uses, and the value
/// does not move over a word that evaluates something (#2635).
#[test]
fn extraction_keeps_other_variables_and_evaluation_order_2635() {
    crate::install_surfaces();
    let source = "set result old\nputs [string length abc]\nputs $result\n";
    let (start, end) = selection(source, "[string length abc]");
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        let action = run_with_dialect(source, start, end, "result", dialect).unwrap();
        assert_eq!(
            action.try_apply(source).unwrap(),
            "set result old\nset result_2 [string length abc]\nputs $result_2\nputs $result\n",
            "{dialect}"
        );
        let source = "list [incr i] [incr j]\n";
        let (start, end) = selection(source, "[incr j]");
        assert!(
            !edits_offered(run_with_dialect(source, start, end, "result", dialect).as_ref()),
            "{dialect}"
        );
    }
}

/// Braces keep `$result` literal, so only the whole word `{hello}` may be
/// extracted: tclsh 8.4–9.1 print `hello` for the original and the control
/// (#2631).
#[test]
fn extraction_refuses_the_inside_of_a_braced_word_2631() {
    crate::install_surfaces();
    let source = "puts {hello}\n";
    let (start, end) = selection(source, "hello");
    for dialect in ["tcl", "tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        assert!(
            !edits_offered(run_with_dialect(source, start, end, "result", dialect).as_ref()),
            "{dialect}"
        );
    }
    let (start, end) = selection(source, "{hello}");
    assert_eq!(
        run_logical(source, start, end, "result")
            .unwrap()
            .try_apply(source)
            .unwrap(),
        "set result {hello}\nputs $result\n"
    );
}

/// Two argument words are not one value: `set result a b` raises `wrong #
/// args` on tclsh 8.4–9.1. One word still extracts (#2635).
#[test]
fn extraction_refuses_two_argument_words_2635() {
    crate::install_surfaces();
    let source = "list a b\n";
    let (start, end) = selection(source, "a b");
    for dialect in ["tcl", "tcl8.4", "tcl8.6", "tcl9.0", "jim"] {
        assert!(
            !edits_offered(run_with_dialect(source, start, end, "result", dialect).as_ref()),
            "{dialect}"
        );
    }
    let (start, end) = selection(source, "b");
    assert_eq!(
        run_logical(source, start, end, "result")
            .unwrap()
            .try_apply(source)
            .unwrap(),
        "set result b\nlist a $result\n"
    );
}
