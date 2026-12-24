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

//! Navigation and rename for variable words the analysis can only relate by
//! the rules of their frame: after a loop, under an alias of the caller's
//! frame, or in a list of loop variables.

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_edit::rename::{RenameAnalysis, rename_with_diagnosis};
use tcl_ide_model::positions::byte_offset_at;
use tcl_lexer::LineIndex;
use tcl_model::input::ResolvedAnalysisInput;

struct Marked {
    source: String,
    line: u32,
    character: u32,
    analysis: AnalysisResult,
}

/// `marked` without its first `|`, which is the cursor.
fn open(marked: &str, dialect: &str) -> Marked {
    crate::install_surfaces();
    let at = marked.find('|').expect("a cursor");
    let source = marked.replacen('|', "", 1);
    let before = &source[..at];
    let start = before.rfind('\n').map_or(0, |newline| newline + 1);
    Marked {
        line: u32::try_from(before.matches('\n').count()).unwrap(),
        character: u32::try_from(at - start).unwrap(),
        analysis: Analyser::new().analyse(&source, dialect),
        source,
    }
}

/// The source with every reference and the declaration written in `<>`.
fn references(marked: &str) -> String {
    let Marked {
        source,
        line,
        character,
        analysis,
    } = open(marked, "tcl9.0");
    let found = tcl_ide_nav::references::references(
        &source,
        analysis.resolved_profile().unwrap(),
        line,
        character,
        &analysis,
        true,
    );
    let index = LineIndex::new(&source);
    let offset = |line, character| byte_offset_at(&index, &source, line, character) as usize;
    let mut spans: Vec<_> = found
        .iter()
        .map(|range| {
            (
                offset(range.start_line, range.start_character),
                offset(range.end_line, range.end_character),
            )
        })
        .collect();
    spans.sort_unstable();
    let mut shown = source.clone();
    for &(start, end) in spans.iter().rev() {
        shown.insert(end, '>');
        shown.insert(start, '<');
    }
    shown
}

/// The source after the rename to `renamed`, or why it was refused.
fn renamed(marked: &str, dialect: &str) -> Result<String, String> {
    let Marked {
        source,
        line,
        character,
        analysis,
    } = open(marked, dialect);
    let context = analysis.resolved_input.as_ref().unwrap().context_registry();
    let analyse = |source: &str, input: &ResolvedAnalysisInput| {
        Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, input.analyser_profile().name)
    };
    let mut edits = rename_with_diagnosis(
        &source,
        analysis.resolved_profile().unwrap(),
        line,
        character,
        "renamed",
        RenameAnalysis {
            current: &analysis,
            analyse: &analyse,
        },
        Some(context.commands().facts()),
    )
    .map_err(|refusal| refusal.reason)?;
    edits.sort_by_key(|edit| (edit.range.start_line, edit.range.start_character));
    let index = LineIndex::new(&source);
    let mut after = source.clone();
    for edit in edits.iter().rev() {
        let range = edit.range;
        after.replace_range(
            byte_offset_at(&index, &source, range.start_line, range.start_character) as usize
                ..byte_offset_at(&index, &source, range.end_line, range.end_character) as usize,
            &edit.new_text,
        );
    }
    Ok(after)
}

#[test]
fn references_reach_every_read_after_a_loop() {
    for (marked, expected) in [
        (
            "proc p {} { set |d 1; foreach x [f] {puts $d}; info exists d; return $d }",
            "proc p {} { set <d> 1; foreach x [f] {puts <$d>}; info exists <d>; return <$d> }",
        ),
        (
            "proc p {|x} { upvar 1 $x z; return $z }",
            "proc p {<x>} { upvar 1 <$x> z; return $z }",
        ),
        (
            "proc p {a |k} { foreach i [f] {puts $a($k)} }",
            "proc p {a <k>} { foreach i [f] {puts $a(<$k>)} }",
        ),
        (
            "proc p {} { foreach {k v} [f] {puts $|k$v}; return $v }",
            "proc p {} { foreach {<k> v} [f] {puts <$k>$v}; return $v }",
        ),
        (
            "foreach cmd {a b} {\n    puts \"cmd is $|cmd\"\n}\n",
            "foreach <cmd> {a b} {\n    puts \"cmd is <$cmd>\"\n}\n",
        ),
        (
            "proc p {} { upvar 1 v w; incr w; return $|w }",
            "proc p {} { upvar 1 v <w>; incr <w>; return <$w> }",
        ),
        (
            "proc p {} { set |a 1; eval \"set a 2\"; return $a }",
            "proc p {} { set <a> 1; eval \"set <a> 2\"; return <$a> }",
        ),
    ] {
        assert_eq!(references(marked), expected, "{marked}");
    }
}

#[test]
fn an_alias_word_is_not_a_local_of_its_name() {
    assert_eq!(
        references("proc p {} { set |v 1; foreach x [f] {}; upvar 1 v w; return $v$w }"),
        "proc p {} { set <v> 1; foreach x [f] {}; upvar 1 v w; return <$v>$w }",
    );
}

#[test]
fn rename_edits_every_word_after_a_loop() {
    for (marked, expected) in [
        (
            "proc p {} { array set |a {b 1}; foreach {k v} [array get a] {puts $a($k)}; info exists a(b); unset a }",
            "proc p {} { array set renamed {b 1}; foreach {k v} [array get renamed] {puts $renamed($k)}; info exists renamed(b); unset renamed }",
        ),
        (
            "proc p {|n} { upvar 1 $n z; foreach a {1 2} { incr z $n }; return $n }",
            "proc p {renamed} { upvar 1 $renamed z; foreach a {1 2} { incr z $renamed }; return $renamed }",
        ),
        (
            "proc p {} { foreach {|k v} [f] { puts $k$v }; return $k }",
            "proc p {} { foreach {renamed v} [f] { puts $renamed$v }; return $renamed }",
        ),
        (
            "proc p {} { upvar 1 v |w; incr w; return $w }",
            "proc p {} { upvar 1 v renamed; incr renamed; return $renamed }",
        ),
        (
            "proc p {} { set |a 1; eval \"set a 2\"; return $a }",
            "proc p {} { set renamed 1; eval \"set renamed 2\"; return $renamed }",
        ),
        (
            "namespace eval ::a { variable x ns }\nproc ::a::p {} { variable x; return $|x }\nputs $::a::x\n",
            "namespace eval ::a { variable renamed ns }\nproc ::a::p {} { variable renamed; return $renamed }\nputs $::a::renamed\n",
        ),
        (
            "set |g 1\nproc p {} { global g; incr g; return $g }\nproc q {} { return $::g }\n",
            "set renamed 1\nproc p {} { global renamed; incr renamed; return $renamed }\nproc q {} { return $::renamed }\n",
        ),
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            assert_eq!(
                renamed(marked, dialect).as_deref(),
                Ok(expected),
                "{dialect}: {marked}"
            );
        }
    }
}

#[test]
fn rename_refuses_a_name_that_a_local_already_has() {
    for marked in [
        "proc p {} { set |t 1; set renamed 2; return $t$renamed }",
        "proc p {|t renamed} { return $t$renamed }",
        "namespace eval ::a { variable |x ns }\nproc ::a::p {} { variable x; set renamed 1; return $x$renamed }\n",
        "namespace eval ::n { variable |t 1 }\nproc ::n::p {} { global renamed; variable t; return $t$renamed }\n",
    ] {
        for dialect in ["tcl8.6", "tcl9.0"] {
            assert_eq!(
                renamed(marked, dialect),
                Err("the replacement names another variable in this document".to_owned()),
                "{dialect}: {marked}",
            );
        }
    }
}

#[test]
fn rename_refuses_where_a_computed_name_may_be_the_variable() {
    for marked in [
        "proc p {n} { set |t 1; set $n 2; return $t }",
        "proc p {n} { set |t 1; upvar 0 $n z; return $t }",
        "proc p {} { set |t 1; q; return $t }\nproc q {} { upvar 1 t z; return $z }",
        "namespace eval ::a { variable |x ns }\nproc ::a::p {n} { variable x; set $n 2 }\n",
    ] {
        assert!(renamed(marked, "tcl9.0").is_err(), "{marked}");
    }
}
