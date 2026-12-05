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

//! Moved from `tcl-compiler/src/analyser/bounds_checks/tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;

use tcl_core_types::DiagCode;

fn codes(src: &str) -> Vec<String> {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| matches!(d.code.as_str(), "W240" | "W241"))
        .map(|d| d.code.to_string())
        .collect()
}

/// A `break` in a switch clause action runs in the loop's own frame, so
/// it ends the loop (tclsh: `while 1 {switch a {a {break}}}` returns),
/// whatever the solver decides about the constant header.
#[test]
fn w241_is_silent_when_a_switch_clause_breaks_the_loop() {
    crate::install_surfaces();
    for source in [
        "while 1 { switch -glob $x {a* {break} default {break}} }\n",
        "proc f {x} { while 1 { switch -glob $x {a* {break} default {break}} }; puts $y }\n",
        "while 1 { switch -- $x a {break} default {return} }\n",
    ] {
        assert!(codes(source).is_empty(), "{source}: {:?}", codes(source));
    }
    assert_eq!(codes("while 1 { switch $x {a {puts a}} }\n"), vec!["W241"]);
}

#[test]
fn w240_constant_false_condition() {
    crate::install_surfaces();
    assert_eq!(codes("while 0 {puts hi}\n"), vec!["W240"]);
    assert_eq!(codes("for {set i 0} 0 {incr i} {}\n"), vec!["W240"]);
}

/// #2402: a `$body` word holds no script the scan can read, and a `for`
/// init that leaves the procedure never reaches the body; tclsh 8.4.20
/// to 9.1.0 end each of these loops.
#[test]
fn w241_declines_a_variable_body_and_an_exiting_for_init() {
    crate::install_surfaces();
    for source in [
        "proc p {} { set body {return 1}; while 1 $body; return none }\n",
        "set body {break}; while 1 $body; puts after\n",
        "proc p {} { for {return 1} {1} {} {}; return none }\n",
    ] {
        assert!(codes(source).is_empty(), "{source}: {:?}", codes(source));
    }
    assert_eq!(codes("for {set i 0} {1} {} {}\n"), vec!["W241"]);
}

#[test]
fn w241_constant_true_no_exit() {
    crate::install_surfaces();
    assert_eq!(codes("while 1 {puts hi}\n"), vec!["W241"]);
    // A `break` in the body suppresses W241.
    assert_eq!(codes("while 1 {break}\n"), [] as [std::string::String; 0]);
    assert_eq!(codes("while 1 {return}\n"), [] as [std::string::String; 0]);
}

#[test]
fn w241_throw_and_tailcall_leave_the_loop() {
    crate::install_surfaces();
    // `throw` and `tailcall` both terminate the loop after one
    // iteration (verified against tclsh 9.0.4), so a `while 1` body
    // containing either is NOT provably infinite. `throw` resolves via the
    // registry's TERMINATES_BLOCK trait; `tailcall` is named explicitly.
    assert_eq!(
        codes("while 1 {throw MYERR boom}\n").len(),
        0,
        "throw must suppress W241",
    );
    assert_eq!(
        codes("while 1 {tailcall foo}\n").len(),
        0,
        "tailcall must suppress W241",
    );
    // TP controls: the other block-terminators still suppress, and a body
    // with no exit at all still fires.
    assert_eq!(
        codes("while 1 {error boom}\n"),
        [] as [std::string::String; 0]
    );
    assert_eq!(codes("while 1 {exit 1}\n"), [] as [std::string::String; 0]);
    assert_eq!(codes("while 1 {incr n}\n"), vec!["W241"]);
    // `continue` is NOT an exit — it keeps looping — so W241 still fires.
    assert_eq!(codes("while 1 {continue}\n"), vec!["W241"]);
}

/// Every loop-termination verdict (W240, W241, W242) `src` draws, in
/// source order.
fn loop_verdicts(src: &str) -> Vec<String> {
    let mut a = Analyser::new();
    let mut found: Vec<(u32, String)> = a
        .analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| matches!(d.code.as_str(), "W240" | "W241" | "W242"))
        .map(|d| (d.span.start(), d.code.to_string()))
        .collect();
    found.sort();
    found.into_iter().map(|(_, code)| code).collect()
}

/// W240 and W241 read the loop header's branch fact instead of the
/// condition's text: a header the solver decides false at entry is W240,
/// one it decides true at every test with no executable exit is W241, and
/// either suppresses W242 — where the text alone can say nothing but the
/// hint a counter nothing modifies draws. A header it does not decide keeps
/// the text's verdict, and an exit anywhere the flow graph or the body's
/// text finds keeps a true header silent.
#[test]
fn w240_and_w241_read_the_branch_fact() {
    crate::install_surfaces();
    // `n` is 0 at every test and `go` is 1: the branch fact decides.
    assert_eq!(
        loop_verdicts("set n 0\nwhile {$n} {puts \"never runs\"}\n"),
        ["W240"]
    );
    assert_eq!(loop_verdicts("set go 1\nwhile {$go} {puts x}\n"), ["W241"]);
    assert_eq!(
        loop_verdicts("proc p {} {\n set n 0\n while {$n} {puts x}\n}\n"),
        ["W240"]
    );
    assert_eq!(
        loop_verdicts("proc p {} {\n set go 1\n while {$go} {puts x}\n}\n"),
        ["W241"]
    );
    // A `for` whose counter never moves is infinite whatever its bound
    // says; one whose first test fails never runs.
    assert_eq!(
        loop_verdicts("for {set i 0} {$i < 10} {} {puts hi}\n"),
        ["W241"]
    );
    assert_eq!(
        loop_verdicts("for {set i 0} {$i < 0} {incr i} {puts hi}\n"),
        ["W240"]
    );
    // The literal forms decide too, with the text's own message.
    assert_eq!(loop_verdicts("while 0 {puts hi}\n"), ["W240"]);
    assert_eq!(loop_verdicts("while 1 {puts hi}\n"), ["W241"]);
    // An exit the flow graph finds keeps a true header silent: `break`,
    // `return`, `error`; and so does one it cannot see, inside a `catch`
    // body the graph does not lower.
    for body in ["break", "return", "error boom", "catch {break}"] {
        assert!(
            loop_verdicts(&format!(
                "proc p {{}} {{\n set go 1\n while {{$go}} {{{body}}}\n}}\n"
            ))
            .is_empty(),
            "{body}"
        );
    }
    // Nothing decides a parameter or an unset variable: the text's
    // verdict stands, W242's hint for a counter nothing modifies.
    assert_eq!(
        loop_verdicts("proc p {n} {\n while {$n} {puts x}\n}\n"),
        ["W242"]
    );
    assert_eq!(loop_verdicts("while {$x < 10} {puts hi}\n"), ["W242"]);
    // A counter the body advances is never proven either way.
    assert_eq!(
        loop_verdicts("proc p {} {\n set i 0\n while {$i < 3} {incr i}\n}\n"),
        [] as [std::string::String; 0]
    );
}

/// A loop's own test decided false names the loop in its I230, beside the
/// W240 of a body that never runs; a decided `if` keeps its own wording.
#[test]
fn a_loop_test_decided_false_names_the_loop() {
    crate::install_surfaces();
    let i230 = |src: &str| -> Vec<String> {
        Analyser::new()
            .analyse(src, "tcl8.6")
            .diagnostics
            .into_iter()
            .filter(|d| d.code == DiagCode::I230)
            .map(|d| d.diagnostic.message)
            .collect()
    };
    assert_eq!(
        i230("set n 0\nwhile {$n} {puts never}\n"),
        ["Loop condition '$n' is never true; the loop leaves at this test"]
    );
    assert_eq!(
        i230("proc p {} {\n for {set i 0} {$i < 0} {incr i} {puts never}\n}\n"),
        ["Loop condition '$i < 0' is never true; the loop leaves at this test"]
    );
    assert_eq!(
        i230("set n 0\nif {$n} {puts never}\n"),
        ["Condition '$n' is always false; the consequent branch is unreachable"]
    );
}

/// A loop inside a proc body reaches the same verdict on the per-item
/// path, which walks each body in isolation and grafts the candidates
/// back at their real positions.
#[test]
fn loop_verdicts_agree_across_the_whole_file_and_per_item_walks() {
    crate::install_surfaces();
    let src = "proc a {} {\n set n 0\n while {$n} {puts x}\n}\n\
                   proc b {} {\n set go 1\n while {$go} {puts y}\n}\n\
                   proc c {n} {\n while {$n} {puts z}\n}\n\
                   set m 0\nwhile {$m} {puts top}\n";
    let verdicts = |per_item: bool| -> Vec<(u32, String)> {
        let mut a = Analyser::new();
        let result = if per_item {
            a.analyse_per_item(src, "tcl8.6")
        } else {
            a.analyse(src, "tcl8.6")
        };
        let mut found: Vec<(u32, String)> = result
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "W240" | "W241" | "W242"))
            .map(|d| (d.span.start(), d.code.to_string()))
            .collect();
        found.sort();
        found
    };
    let whole = verdicts(false);
    let codes: Vec<&str> = whole.iter().map(|(_, code)| code.as_str()).collect();
    assert_eq!(codes, ["W240", "W241", "W242", "W240"], "{whole:?}");
    assert_eq!(verdicts(true), whole);
}

#[test]
fn w241_for_loop_throw_tailcall_suppress() {
    crate::install_surfaces();
    // Same coverage on the `for` provably-infinite counter shape: a body
    // that throws / tailcalls is not an infinite loop.
    assert_eq!(
        codes("for {set i 0} {$i < 10} {incr i 0} {throw E x}\n"),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        codes("for {set i 5} {$i > 0} {incr i} {tailcall done}\n"),
        [] as [std::string::String; 0]
    );
}

#[test]
fn dynamic_condition_is_silent() {
    crate::install_surfaces();
    assert_eq!(
        codes("while {$x < 10} {incr x}\n"),
        [] as [std::string::String; 0]
    );
}

#[test]
fn w241_for_step_provably_infinite() {
    crate::install_surfaces();
    // Step 0, wrong-direction step, increment-away, never-equal-skip.
    assert_eq!(
        codes("for {set i 0} {$i < 10} {incr i 0} {}\n"),
        vec!["W241"]
    );
    assert_eq!(
        codes("for {set i 0} {$i < 10} {incr i -1} {}\n"),
        vec!["W241"]
    );
    assert_eq!(codes("for {set i 5} {$i > 0} {incr i} {}\n"), vec!["W241"]);
    assert_eq!(
        codes("for {set i 0} {$i != 10} {incr i 3} {}\n"),
        vec!["W241"]
    );
    // A correct counting loop is silent.
    assert_eq!(
        codes("for {set i 0} {$i < 10} {incr i} {}\n"),
        [] as [std::string::String; 0]
    );
}

/// W241 seeds a loop's counter from its iteration plan's bound and step,
/// and from the integer the solver proves it starts at, so a counter
/// started from a variable is checked as one started from a literal is:
/// `set start 5` then `for {set i $start} {$i < 10} {incr i -1} {}`
/// never reaches 10, nor does the same counter in a `while` whose body's
/// one increment moves it away. A start the unit does not prove, a
/// counter that reaches its bound, a second write of the counter, an
/// increment that does not run on every pass, and a body that can leave
/// the loop — here by a `break` written bare, which the body scan reads
/// as the script it is (#2381) — each keep the loop silent; so do a
/// write a `[…]` word makes, a binder, and a call to a command the file
/// does not define, each of which the unit holding the loop knows may
/// write the counter.
/// A bound or step held in a variable is read as the integer the solver
/// proves it holds where the loop starts, when nothing in the loop may
/// write it (#2452).
#[test]
fn w241_reads_a_proven_bound_and_step() {
    crate::install_surfaces();
    for src in [
        "proc q {} { set i 0; set n 10; while {$i < $n} {incr i -1} }\n",
        "proc r {} { set i 0; set s -1; while {$i < 10} {incr i $s} }\n",
        "proc t {} { set i 0; set n 10; while {$n > $i} {incr i -1} }\n",
        "proc u {} {\n set n 10\n set s -2\n for {set i 0} {$i < $n} {incr i $s} {}\n}\n",
    ] {
        assert_verdicts(src, &["W241"]);
    }
    for src in [
        "proc q {} { set i 0; set n 10; while {$i < $n} {incr i} }\n",
        "proc q {n} { set i 0; while {$i < $n} {incr i -1} }\n",
        "proc q {} { set i 0; set n 10; while {$i < $n} {incr i -1; incr n -2} }\n",
        "proc r {s} { set i 0; while {$i < 10} {incr i $s} }\n",
        "proc r {} { set i 0; set s -1; while {$i < 10} {incr i $s; set s 1} }\n",
    ] {
        assert_verdicts(src, &[]);
    }
}

#[test]
fn w240_seeds_from_the_iteration_plan() {
    crate::install_surfaces();
    for src in [
        "set start 5\nfor {set i $start} {$i < 10} {incr i -1} {}\n",
        "set start 5\nset i $start\nwhile {$i < 10} {incr i -1}\n",
        "set i 5\nwhile {$i < 10} {puts $i; incr i -1}\n",
        "proc p {} {\n set n 3\n for {set i $n} {$i != 10} {incr i 2} {}\n}\n",
    ] {
        assert_verdicts(src, &["W241"]);
    }
    for src in [
        "proc p {start} {\n set i $start\n while {$i < 10} {incr i}\n}\n",
        "proc p {start} {\n for {set i $start} {$i < 10} {incr i -1} {}\n}\n",
        "set start 5\nset i $start\nwhile {$i < 10} {incr i}\n",
        "set i 5\nwhile {$i < 10} {incr i -1; if {$i < 0} {set i 20}}\n",
        "set i 5\nwhile {$i < 10} {incr i -1; incr i -1}\n",
        "set i 5\nwhile {$i < 10} {if {[gets stdin] eq {x}} {incr i -1}}\n",
        "set i 5\nwhile {$i < 10} {if {$i < 0} break; incr i -1}\n",
        "set i 5\nwhile {$i < 10} {incr i -1; set j [incr i 20]}\n",
        "set i 5\nwhile {$i < 10} {incr i -1; foreach i {100} {}}\n",
        "set i 5\nwhile {$i < 10} {incr i -1; foo i}\n",
    ] {
        assert_verdicts(src, &[]);
    }
    let mut analyser = Analyser::new();
    let messages: Vec<String> = analyser
        .analyse(
            "set start 5\nset i $start\nwhile {$i < 10} {incr i -1}\n",
            "tcl8.6",
        )
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str() == "W241")
        .map(|d| d.message.clone())
        .collect();
    assert_eq!(
        messages,
        [
            "while loop is provably infinite: counter $i starts at 5, moves by -1 per step, \
              and compares < 10 (never reached)"
        ]
    );
}

fn idx_codes_for(src: &str, dialect: &str) -> Vec<String> {
    // Authored source number syntax and actual catalogue availability are
    // independent of Native body entry or an executed handler.
    let selected = tcl_dialect::DialectProfile::find(dialect).expect("authored bounds grammar");
    let mut profile = tcl_dialect::DialectProfile::plain_tcl().clone();
    profile.grammar = selected.grammar;
    let profile = profile.intern();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment(dialect).default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(input.has_logical_source_name_context());
    let mut a = Analyser::new().with_resolved_input(input);
    a.analyse(src, "tcl")
        .diagnostics
        .iter()
        .filter(|d| matches!(d.code.as_str(), "W230" | "W232"))
        .map(|d| d.code.to_string())
        .collect()
}

fn idx_codes(src: &str) -> Vec<String> {
    idx_codes_for(src, "tcl8.6")
}

#[test]
fn w230_list_index_out_of_range() {
    crate::install_surfaces();
    assert_eq!(idx_codes("lindex {a b c} 5\n"), vec!["W230"]);
    assert_eq!(idx_codes("lindex {a b c} -1\n"), vec!["W230"]);
    assert_eq!(idx_codes("lindex {a b c} end-5\n"), vec!["W230"]);
    // In range and dynamic list → none.
    assert_eq!(
        idx_codes("lindex {a b c} 1\n"),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        idx_codes("lindex {a b c} end\n"),
        [] as [std::string::String; 0]
    );
    assert_eq!(idx_codes("lindex $x 5\n"), [] as [std::string::String; 0]);
}

#[test]
fn w230_single_element_nested_list_length() {
    crate::install_surfaces();
    // `{{a b c}}` is a one-element list (the inner `{a b c}` is a
    // single braced element).  The segmenter already strips the outer
    // braces, so its length is 1 — index 2 is out of range.  A
    // double brace-strip would wrongly count three words and miss it.
    assert_eq!(idx_codes("lindex {{a b c}} 2\n"), vec!["W230"]);
    // Index 0 is the lone element → in range.
    assert_eq!(
        idx_codes("lindex {{a b c}} 0\n"),
        [] as [std::string::String; 0]
    );
}

#[test]
fn w232_string_index_out_of_range() {
    crate::install_surfaces();
    assert_eq!(idx_codes("string index abc 10\n"), vec!["W232"]);
    assert_eq!(idx_codes("string index abc -1\n"), vec!["W232"]);
    assert_eq!(
        idx_codes("string index abc 1\n"),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        idx_codes("string index abc end\n"),
        [] as [std::string::String; 0]
    );
}

#[test]
fn w232_braced_literal_string_length() {
    crate::install_surfaces();
    // `{{hello}}` is a braced word whose runtime value is the literal
    // 7-char string `{hello}` (the segmenter strips only the outer
    // braces).  Index 6 is the last char — in range.  A double
    // brace-strip would count five chars and flag it spuriously.
    assert_eq!(
        idx_codes("string index {{hello}} 6\n"),
        [] as [std::string::String; 0]
    );
    // One past the end is still out of range.
    assert_eq!(idx_codes("string index {{hello}} 7\n"), vec!["W232"]);
}

#[test]
fn w230_lrange_lreplace_empty_slice() {
    crate::install_surfaces();
    assert_eq!(idx_codes("lrange {a b c} 5 7\n"), vec!["W230"]);
    assert_eq!(idx_codes("lrange {a b c} -3 -1\n"), vec!["W230"]);
    assert_eq!(idx_codes("lrange {a b c} 2 0\n"), vec!["W230"]); // clamped first>last
    assert_eq!(idx_codes("lreplace {a b c} 5 7 X\n"), vec!["W230"]);
    assert_eq!(
        idx_codes("lrange {a b c} 0 1\n"),
        [] as [std::string::String; 0]
    );
    // A first index past the end empties the slice whatever `last` is
    // (#2387); `lreplace` there appends (8.6+) or fails (8.4/8.5).
    assert_eq!(idx_codes("lrange {a b c} 5 end\n"), vec!["W230"]);
    assert_eq!(
        idx_codes("set l {a b c}\nset r [lrange $l 3 end]\n"),
        vec!["W230"]
    );
    assert_eq!(
        idx_codes("lreplace {a b c} 5 end X\n"),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        idx_codes("lrange {a b c} 2 end\n"),
        [] as [std::string::String; 0]
    );
}

/// The length W231 checks against is the list's value after every cell
/// update on it the walk can evaluate: `lappend xs a b c` after `set xs
/// {}` leaves three elements (#2054).
#[test]
fn w231_length_follows_the_cell_updates() {
    crate::install_surfaces();
    assert_eq!(
        code_msgs("set xs {}\nlappend xs a b c\nlset xs 2 X\n", "W231"),
        [] as [std::string::String; 0]
    );
    let m = code_msgs("set xs {}\nlappend xs a b c\nlset xs 5 Y\n", "W231");
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(m[0].contains("(list has 3 elements)"), "{}", m[0]);
    assert_eq!(
        code_msgs(
            "set xs {}\nlappend xs a\nlappend xs {b c} d\nlset xs 3 X\n",
            "W231"
        ),
        [] as [std::string::String; 0]
    );
    let m = code_msgs(
        "set xs {}\nlappend xs a\nlappend xs {b c} d\nlset xs 4 X\n",
        "W231",
    );
    assert!(
        m.len() == 1 && m[0].contains("(list has 3 elements)"),
        "{m:?}"
    );
    // A write the walk cannot evaluate forgets the length rather than
    // reporting against a stale one.
    assert_eq!(
        code_msgs("set xs {a b}\nlappend xs $v\nlset xs 9 X\n", "W231"),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        code_msgs("set xs {a b}\nappend xs $v\nlset xs 9 X\n", "W231"),
        [] as [std::string::String; 0]
    );
    // A string append changes the list too: `a b` then `append xs c`
    // is `a bc`, two elements.
    let m = code_msgs("set xs {a b}\nappend xs c\nlset xs 5 X\n", "W231");
    assert!(
        m.len() == 1 && m[0].contains("(list has 2 elements)"),
        "{m:?}"
    );
}

/// The walk reads a literal word as Tcl substitutes it: `append xs
/// "\tc"` appends a tab, so `a b<tab>c` has three elements (tclsh 8.6
/// to 9.1 extend it with `lset xs 3 X` and print `a b c X`). Read raw,
/// the list had two elements, and W231 reported a raise at index 3.
#[test]
fn w231_reads_an_appended_escape_as_tcl_substitutes_it() {
    crate::install_surfaces();
    assert_eq!(
        code_msgs("set xs {a b}\nappend xs \"\\tc\"\nlset xs 2 X\n", "W231"),
        [] as [std::string::String; 0]
    );
    let m = code_msgs("set xs {a b}\nappend xs \"\\tc\"\nlset xs 5 X\n", "W231");
    assert!(
        m.len() == 1 && m[0].contains("(list has 3 elements)"),
        "{m:?}"
    );
}

#[test]
fn w232_string_range_replace_empty_slice() {
    crate::install_surfaces();
    assert_eq!(idx_codes("string range abc 5 7\n"), vec!["W232"]);
    assert_eq!(idx_codes("string range abc -3 -1\n"), vec!["W232"]);
    assert_eq!(idx_codes("string replace abc 5 7 X\n"), vec!["W232"]);
    assert_eq!(
        idx_codes("string range abc 0 1\n"),
        [] as [std::string::String; 0]
    );
    assert_eq!(idx_codes("string range abc 5 end\n"), vec!["W232"]);
    assert_eq!(idx_codes("string replace abc 3 end X\n"), vec!["W232"]);
    assert_eq!(
        idx_codes("string range abc 2 end\n"),
        [] as [std::string::String; 0]
    );
}

#[test]
fn index_diagnostics_use_the_document_number_syntax() {
    crate::install_surfaces();
    let list = "lindex {a b c d e f g h i} 010\n";
    let string = "string index abcdefghi 010\n";
    // Tcl 8.x reads 010 as octal 8 (in range); Tcl 9.x reads it as
    // decimal 10 (out of range). Mutation: replacing the threaded
    // profile syntax with the ambient parser makes these pairs agree.
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6"] {
        assert_eq!(idx_codes_for(list, dialect).len(), 0, "{dialect}");
        assert_eq!(idx_codes_for(string, dialect).len(), 0, "{dialect}");
    }
    for dialect in ["tcl9.0", "tcl9.1"] {
        assert_eq!(idx_codes_for(list, dialect), vec!["W230"], "{dialect}");
        assert_eq!(idx_codes_for(string, dialect), vec!["W232"], "{dialect}");
    }
}

// W231 (lset out of range) & W242 (unprovable termination).

fn code_msgs_for(src: &str, dialect: &str, code: &str) -> Vec<String> {
    let mut a = Analyser::new();
    a.analyse(src, dialect)
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str() == code)
        .map(|d| d.message.clone())
        .collect()
}

fn code_msgs(src: &str, code: &str) -> Vec<String> {
    code_msgs_for(src, "tcl8.6", code)
}

#[test]
fn w231_lset_negative_index_always_errors() {
    crate::install_surfaces();
    let m = code_msgs("lset L -1 x\n", "W231");
    assert_eq!(m.len(), 1);
    assert!(m[0].contains("lset index '-1' is negative"), "{m:?}");
    // Negative literal fires even for nested (multi-index) forms.
    assert_eq!(code_msgs("lset L i j -1 v\n", "W231").len(), 1);
}

#[test]
fn w231_lset_index_past_append_slot() {
    crate::install_surfaces();
    // List length recovered from the recent literal `set`.
    let m = code_msgs("set L {a b c}\nlset L 5 x\n", "W231");
    assert_eq!(m.len(), 1);
    assert!(
        m[0].contains("resolves to 5 (list has 3 elements)"),
        "{m:?}"
    );
    // The append slot (index == length) and valid indices are fine.
    assert_eq!(
        code_msgs("set L {a b c}\nlset L 3 x\n", "W231"),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        code_msgs("set L {a b c}\nlset L end+1 x\n", "W231"),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        code_msgs("set L {a b c}\nlset L 2 x\n", "W231"),
        [] as [std::string::String; 0]
    );
}

#[test]
fn w231_uses_the_document_number_syntax() {
    crate::install_surfaces();
    let src = "set L {a b c d e f g h i}\nlset L 010 x\n";
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6"] {
        assert_eq!(
            code_msgs_for(src, dialect, "W231").len(),
            0,
            "{dialect} reads 010 as in-range octal 8"
        );
    }
    for dialect in ["tcl9.0", "tcl9.1"] {
        assert_eq!(
            code_msgs_for(src, dialect, "W231").len(),
            1,
            "{dialect} reads 010 as out-of-range decimal 10"
        );
    }
}

/// `lset` takes an index equal to the list's length as an append from 8.6;
/// tclsh 8.4.20 and 8.5.19 raise `list index out of range` there, as does
/// `JimTcl` (measured, with the empty list's `0`).
#[test]
fn w231_reads_the_length_as_an_append_only_from_8_6() {
    crate::install_surfaces();
    for src in [
        "set x {a b c}\nlset x 3 Z\n",
        "set x {a b c}\nlset x {3} Z\n",
        "set x {}\nlset x 0 Z\n",
    ] {
        for dialect in ["tcl8.4", "tcl8.5"] {
            let m = code_msgs_for(src, dialect, "W231");
            assert_eq!(m.len(), 1, "{dialect}: {src:?}");
            assert!(m[0].contains("does not append at the list length"), "{m:?}");
        }
        for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            assert!(
                code_msgs_for(src, dialect, "W231").is_empty(),
                "{dialect} appends: {src:?}"
            );
        }
    }
}

/// `end+1` names the length of a three-element list. 8.5 reads it and
/// raises; 8.4 does not read it as an index at all (`bad index`), so
/// W231's out-of-range claim is not made there.
#[test]
fn w231_end_plus_one_follows_the_release() {
    crate::install_surfaces();
    let src = "set x {a b c}\nlset x end+1 Z\n";
    assert_eq!(code_msgs_for(src, "tcl8.5", "W231").len(), 1);
    assert_eq!(
        code_msgs_for(src, "tcl8.4", "W231"),
        [] as [std::string::String; 0]
    );
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        assert!(code_msgs_for(src, dialect, "W231").is_empty(), "{dialect}");
    }
    let past = "set x {a b c}\nlset x end+2 Z\n";
    assert_eq!(code_msgs_for(past, "tcl8.5", "W231").len(), 1);
    assert_eq!(code_msgs_for(past, "tcl8.6", "W231").len(), 1);
}

/// A document that names no release is not told the boundary raises: the
/// releases disagree there. An index past the length still raises under
/// all of them.
#[test]
fn w231_abstains_at_the_length_when_no_release_is_selected() {
    crate::install_surfaces();
    let at = "set x {a b c}\nlset x 3 Z\n";
    let past = "set x {a b c}\nlset x 4 Z\n";
    assert_eq!(
        code_msgs_for(at, "tcl", "W231"),
        [] as [std::string::String; 0]
    );
    assert_eq!(code_msgs_for(past, "tcl", "W231").len(), 1);
}

/// Unmeasured writes invalidate an earlier list length. Tcl 9.0.4 accepts
/// index 2 after appending three elements to an initially empty list.
#[test]
fn w231_abstains_after_a_write_it_cannot_measure() {
    crate::install_surfaces();
    for src in [
        "set xs {}\nlappend xs a b c\nlset xs 2 X\n",
        // Same gap, reached by a non-literal `set` rather than `lappend`.
        "set xs {}\nset y {a b c}\nset xs $y\nlset xs 2 X\n",
        // And by a command substitution.
        "set xs {}\nset xs [list a b c]\nlset xs 2 X\n",
        // `append` is the same class of unmeasurable write.
        "set xs {}\nappend xs \"a b c\"\nlset xs 2 X\n",
    ] {
        assert_eq!(
            code_msgs(src, "W231").len(),
            0,
            "an unmeasurable write must invalidate the earlier length: {src:?}",
        );
    }
}

/// The abstention must not silence a genuine out-of-range index: with no
/// intervening write the literal length still stands.
#[test]
fn w231_still_reports_a_real_overrun() {
    crate::install_surfaces();
    assert!(
        !code_msgs("set xs {a b}\nlset xs 5 X\n", "W231").is_empty(),
        "an untouched literal list keeps its length",
    );
}

#[test]
fn w231_silent_without_recoverable_length() {
    crate::install_surfaces();
    // No prior literal `set` → only negative literals would fire.
    assert_eq!(
        code_msgs("lset L 5 x\n", "W231"),
        [] as [std::string::String; 0]
    );
    // A `set` in a deeper scope must not be trusted.
    assert_eq!(
        code_msgs("proc p {} { set L {a b c} }\nlset L 5 x\n", "W231").len(),
        0,
        "deeper-scope set should not leak its length"
    );
}

#[test]
fn w242_counter_not_modified() {
    crate::install_surfaces();
    // The counters arrive as parameters: at file level the first test reads
    // an unset name and raises (tclsh 8.6.18 / 9.0.4: can't read "x"), so the
    // loop would never iterate.
    let m = code_msgs("proc p {x} {while {$x < 10} {puts hi}}\n", "W242");
    assert_eq!(m.len(), 1);
    assert!(
        m[0].contains("variable 'x' in the condition is never modified"),
        "{m:?}"
    );
    // `for` with an empty step and a body that ignores the counter, over a
    // bound nothing proves: the condition does not decide.
    assert_eq!(
        code_msgs(
            "proc q {n} {for {set i 0} {$i < $n} {} {puts hi}}\n",
            "W242"
        )
        .len(),
        1
    );
}

#[test]
fn w242_silent_when_counter_modified() {
    crate::install_surfaces();
    // Body writes the counter via incr / set / lappend → no W242.
    assert_eq!(
        code_msgs("while {$x < 10} {incr x}\n", "W242"),
        [] as [std::string::String; 0]
    );
    assert_eq!(
        code_msgs("while {$x < 10} {set x 5}\n", "W242"),
        [] as [std::string::String; 0]
    );
    // A normal `for` whose step advances the counter is silent.
    assert_eq!(
        code_msgs("for {set i 0} {$i < 10} {incr i} {puts hi}\n", "W242"),
        [] as [std::string::String; 0]
    );
}

// Corpus shape (`tcltest.tcl`'s option-usage word-wrapper): a `[cmd $var]`
// command substitution in the condition hides the loop's real progress
// variable from the shallow scalar scan, which would then blame whichever
// *other* bare variable it finds instead.

#[test]
fn w242_silent_when_the_progress_variable_is_inside_a_command_substitution() {
    crate::install_surfaces();
    // FP: `u` shrinks every iteration via `string range`/`string trim` in
    // the body — real, provable progress — but the condition's only
    // *bare* variable is `rest` (a fixed threshold the loop never
    // touches), which a first-`Variable`-token scan would pick instead.
    // Exact corpus shape.
    assert_eq!(
        code_msgs(
            "while {[string length $u] > $rest} {\
                     set u [string trim [string range $u 1 end]]\
                 }\n",
            "W242"
        )
        .len(),
        0
    );
}

#[test]
fn w242_silent_for_a_command_substitution_condition_even_when_nothing_is_modified() {
    crate::install_surfaces();
    // FP guard, the genuinely-unprovable case: abstaining is still
    // correct here — the analyser cannot see into `[llength $l]`'s
    // argument to know whether `l` (or anything else) changes, so it
    // must not guess at a bare variable elsewhere in the condition
    // (there is none here) or fabricate a counter name.
    assert_eq!(
        code_msgs("while {[llength $l] > 0} {puts hi}\n", "W242"),
        [] as [std::string::String; 0]
    );
}

#[test]
fn w242_severity_is_hint() {
    crate::install_surfaces();
    let mut a = Analyser::new();
    let r = a.analyse("proc p {x} {while {$x < 10} {puts hi}}\n", "tcl8.6");
    let w242 = r
        .diagnostics
        .iter()
        .find(|d| d.code == DiagCode::W242)
        .unwrap();
    assert_eq!(w242.severity, tcl_diagnostics::analyser::Severity::Hint);
}

fn w231(src: &str) -> usize {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| d.code == DiagCode::W231)
        .count()
}

#[test]
fn w231_list_length_recovered_inside_proc_body() {
    crate::install_surfaces();
    // The `set l {a b c}` shares the proc body's flat scope with the
    // `lset`, so its length (3) is recovered and `99` proves OOR —
    // top-level-only segmentation would miss this.
    assert_eq!(
        w231("proc f {} {\n    set l {a b c}\n    lset l 99 X\n}\n"),
        1
    );
    // `end` on an empty list is out of range.
    assert_eq!(w231("proc f {} {\n    set l {}\n    lset l end X\n}\n"), 1);
    // Still fires at top level.
    assert_eq!(w231("set l {a b c}\nlset l 99 X\n"), 1);
    // The append slot (index == length) is accepted.
    assert_eq!(
        w231("proc f {} {\n    set l {a b c}\n    lset l 3 X\n}\n"),
        0
    );
}

fn has_code(src: &str, code: &str) -> bool {
    let mut a = Analyser::new();
    a.analyse(src, "tcl8.6")
        .diagnostics
        .iter()
        .any(|d| d.code.as_str() == code)
}

#[test]
fn bounds_checks_recurse_into_command_substitutions() {
    crate::install_surfaces();
    // Original authored nested-source geometry is queried once. This
    // positive Logical fixture grants no Native child body activation.
    assert_eq!(idx_codes("set x [lindex {a b c} 9]\n"), vec!["W230"]);
    assert_eq!(
        idx_codes("proc f {} { return [string index abc 99] }\n"),
        vec!["W232"]
    );
    assert_eq!(
        idx_codes("proc f {} { return [join [string index abc 99]] }\n"),
        vec!["W232"]
    );
}

#[test]
fn security_checks_recurse_into_command_substitutions() {
    crate::install_surfaces();
    // The full per-command dispatch — not just bounds — runs on a
    // substitution command, so `open "|$cmd"` nested in `[…]` still
    // fires the W103 pipeline-injection check.
    assert!(has_code(
        "proc f {cmd} { set fh [open \"|$cmd\" r] }\n",
        "W103"
    ));
}

#[test]
fn w231_length_not_recovered_across_scope_boundary() {
    crate::install_surfaces();
    // A `set` in a *different* proc body must not leak its length to a
    // top-level `lset` — it belongs to a script the `lset` never enters.
    assert_eq!(w231("proc other {} { set l {a b c} }\nlset l 99 X\n"), 0);
    // Descending into a body starts a fresh scope, so an outer `set` is
    // not trusted for an `lset` written inside one.
    assert_eq!(
        w231("set l {a b c}\nnamespace eval ns {\n    lset l 99 X\n}\n"),
        0
    );
    // Nor across an `oo::define` member body.
    assert_eq!(
        w231("set l {a b c}\noo::define C {\n    method m {} { lset l 99 X }\n}\n"),
        0
    );
}

#[test]
fn w231_ignores_a_set_that_is_not_a_command() {
    crate::install_surfaces();
    // The `set` inside the quoted word is text, not an assignment, so it
    // supplies no length and cannot shorten the real one.  A line-anchored
    // byte scan matches it and reports index 4 as out of range for a
    // two-element list.
    let src = "set l {a b c d e f}\nputs \"\nset l {a b}\n\"\nlset l 4 X\n";
    assert_eq!(w231(src), 0);
}

#[test]
fn w231_reports_across_a_sibling_definition() {
    crate::install_surfaces();
    // `proc` here is a *sibling* command, not a scope the `lset` is
    // inside, so the top-level `set`'s length still reaches it.  A
    // `\\b(?:proc|namespace\\s+eval|apply|try)\\b` marker scan sees the
    // word `proc` between the two and goes silent.
    assert_eq!(
        w231("set l {a b c}\nproc helper {} { return 1 }\nlset l 9 X\n"),
        1
    );
}

#[test]
fn w231_recovers_a_length_the_line_anchored_scan_missed() {
    crate::install_surfaces();
    // Not at a line start, and a literal carrying a nested sublist: both
    // are ordinary words to the segmenter, though neither matches
    // `(?:^|\\n)\\s*set\\s+(\\w+)\\s+(\\{[^{}]*\\})`.
    assert_eq!(w231("puts hi; set l {a {b c} d}\nlset l 9 X\n"), 1);
}

/// The loop-termination verdicts (W240, W241, W242) `src` draws on the
/// whole-file walk and on the per-item walk, each in source order.
fn verdicts_on_both_paths(src: &str) -> (Vec<String>, Vec<String>) {
    let verdicts = |per_item: bool| -> Vec<String> {
        let mut a = Analyser::new();
        let result = if per_item {
            a.analyse_per_item(src, "tcl8.6")
        } else {
            a.analyse(src, "tcl8.6")
        };
        let mut found: Vec<(u32, String)> = result
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "W240" | "W241" | "W242"))
            .map(|d| (d.span.start(), d.code.to_string()))
            .collect();
        found.sort();
        found.into_iter().map(|(_, code)| code).collect()
    };
    (verdicts(false), verdicts(true))
}

/// `src` draws exactly `expected` on both paths.
fn assert_verdicts(src: &str, expected: &[&str]) {
    let (whole, per_item) = verdicts_on_both_paths(src);
    assert_eq!(whole, expected, "whole file: {src}");
    assert_eq!(per_item, expected, "per item: {src}");
}

/// `src` draws neither W240 nor W241 on either path: the header is left
/// undecided, and the text may still draw W242's hint that nothing in the
/// loop modifies its counter.
fn assert_undecided(src: &str) {
    let (whole, per_item) = verdicts_on_both_paths(src);
    for (path, found) in [("whole file", &whole), ("per item", &per_item)] {
        assert!(
            found.iter().all(|code| code == "W242"),
            "{path}: {src}\n{found:?}"
        );
    }
    assert_eq!(per_item, whole, "{src}");
}

/// A `switch` the flow graph keeps as one statement — `-glob`, `-regexp`,
/// `-nocase`, a fall-through arm, `case` — defines every name its arms
/// write, so a loop an arm can end is no infinite loop. tclsh 8.4 to 9.1
/// with input `q`: `set go 1; while {$go} { switch -glob -- [gets stdin]
/// { q* { set go 0 } } }; puts done` prints `done`.
#[test]
fn a_switch_arm_that_ends_the_loop_keeps_w241_silent() {
    crate::install_surfaces();
    for src in [
        "set go 1; while {$go} { switch -glob -- [gets stdin] { q* { set go 0 } } }; puts done\n",
        "set go 1\nwhile {$go} {\n switch -nocase -- [gets stdin] {\n  q { set go 0 }\n }\n}\n",
        "set go 1\nwhile {$go} {\n switch -regexp -- [gets stdin] {\n  {^q} { set go 0 }\n }\n}\n",
        "set go 1\nwhile {$go} {\n switch -glob -- [gets stdin] {\n  x - q* { set go 0 }\n }\n}\n",
        "set go 1\nwhile {$go} {\n switch -glob -- [gets stdin] {\n  a* {}\n  default { set go 0 }\n }\n}\n",
        "set go 1\nwhile {$go} {\n case [gets stdin] in {\n  q* { set go 0 }\n }\n}\n",
        "set go 1\nfor {} {$go} {} {\n switch -glob -- [gets stdin] { q* { set go 0 } }\n}\n",
        "proc p {} {\n set go 1\n while {$go} {\n  switch -glob -- [gets stdin] { q* { set go 0 } }\n }\n}\n",
        // A write buried in a command the arm runs, and each kind of write.
        "set go 1\nwhile {$go} {\n switch -glob -- [gets stdin] { q* { if {[llength {a}]} { set go 0 } } }\n}\n",
        "set n 3\nwhile {$n} {\n switch -glob -- [gets stdin] { q* { incr n -1 } }\n}\n",
        "set l {}\nwhile {[llength $l] < 1} {\n switch -glob -- [gets stdin] { q* { lappend l x } }\n}\n",
        "set go 1\nwhile {[info exists go]} {\n switch -glob -- [gets stdin] { q* { unset go } }\n}\n",
        // A `global` binding an arm makes, then writes through.
        "proc p {} {\n set go 1\n while {$go} {\n  switch -glob -- [gets stdin] { q* { global go; set go 0 } }\n }\n}\n",
    ] {
        assert_verdicts(src, &[]);
    }
}

/// What a command an arm runs does to the frame ends the loop as a write
/// the arm makes itself would: a callee that writes the caller's name
/// through `upvar`, and a command that may write any name (`namespace
/// eval`, `dict with`). A callee that writes only a global leaves a local
/// loop alone.
#[test]
fn a_command_an_arm_runs_that_ends_the_loop_keeps_w241_silent() {
    crate::install_surfaces();
    for src in [
        "proc zero {v} {upvar 1 $v x; set x 0}\nproc p {} {\n set go 1\n while {$go} {\n  switch -glob -- [gets stdin] { q* { zero go } }\n }\n}\n",
        "proc zero {v} {upvar 1 $v x; set x 0}\nset go 1\nwhile {$go} {\n switch -glob -- [gets stdin] { q* { zero go } }\n}\n",
        "set go 1\nwhile {$go} {\n switch -glob -- [gets stdin] { q* { namespace eval :: {set go 0} } }\n}\n",
        "proc p {} {\n set go 1\n while {$go} {\n  switch -glob -- [gets stdin] { q* { dict with d { set go 0 } } }\n }\n}\n",
    ] {
        assert_undecided(src);
    }
    assert_verdicts(
        "proc hit {} {global hits; incr hits}\nproc p {} {\n set go 1\n while {$go} {\n  switch -glob -- [gets stdin] { q* { hit } }\n }\n}\n",
        &["W241"],
    );
}

/// The same statement leaves a loop no arm writes for alone: only a name
/// an arm writes stops being decided.
#[test]
fn a_switch_arm_that_writes_another_name_leaves_the_verdict() {
    crate::install_surfaces();
    assert_verdicts(
        "set go 1\nwhile {$go} {\n switch -glob -- [gets stdin] { q* { set other 0 } }\n}\n",
        &["W241"],
    );
    assert_verdicts(
        "proc p {} {\n set go 1\n while {$go} {\n  switch -glob -- [gets stdin] { q* { set other 0 } }\n }\n}\n",
        &["W241"],
    );
}

/// A loop nothing else sets is dead until an arm sets it: no W240 for
/// `set go 0; switch -glob -- [gets stdin] { q* { set go 1 } }; while
/// {$go} { … }`, which tclsh runs once for input `q`.
#[test]
fn a_switch_arm_that_starts_the_loop_keeps_w240_silent() {
    crate::install_surfaces();
    for src in [
        "set go 0\nswitch -glob -- [gets stdin] { q* { set go 1 } }\nwhile {$go} { puts x; set go 0 }\n",
        "set go 0\nswitch -glob -- [gets stdin] { q* { set go 1 } }\nfor {} {$go} {} { puts x; set go 0 }\n",
        "proc p {} {\n set go 0\n switch -glob -- [gets stdin] { q* { set go 1 } }\n while {$go} { puts x; set go 0 }\n}\n",
    ] {
        assert_verdicts(src, &[]);
    }
    assert_verdicts(
        "set n 0\nswitch -glob -- [gets stdin] { q* { set other 1 } }\nwhile {$n} {puts x}\n",
        &["W240"],
    );
}

/// A callback script the module stores writes the loop's variable
/// without any statement of the loop saying so: `after`, `after idle`, a
/// variable trace, `fileevent`, `chan event`, `bind`, and a callback that
/// names a procedure writing the name through `::`.
#[test]
fn a_callback_that_writes_the_loop_variable_keeps_w241_silent() {
    crate::install_surfaces();
    for src in [
        "set done 0\nafter 100 { set done 1 }\nwhile {!$done} { update }\n",
        "set go 1\nafter idle {set ::go 0}\nwhile {$go} {update}\n",
        "set go 1\ntrace add variable x write { set ::go 0 ;# }\nwhile {$go} { set x 1 }\nputs done\n",
        "set go 1\nfileevent stdin readable { set go 0 }\nwhile {$go} { update }\n",
        "set go 1\nchan event stdin readable { set go 0 }\nwhile {$go} { update }\n",
        "set go 1\nbind . <Key> { set go 0 }\nwhile {$go} { update }\n",
        "proc tick {} { set ::done 1 }\nset done 0\nafter 100 tick\nwhile {!$done} { update }\n",
        // A quoted script, and a command prefix built with `list`.
        "set done 0\nafter 100 \"set done 1\"\nwhile {!$done} { update }\n",
        "set done 0\nafter 100 [list set done 1]\nwhile {!$done} { update }\n",
        "proc tick {n} { set ::done $n }\nset done 0\nafter 100 [list tick 1]\nwhile {!$done} { update }\n",
    ] {
        assert_undecided(src);
    }
}

/// A plain top-level name is the global name, so a call to a command the
/// module cannot see may end the loop as it may one over `::go`, and so may
/// such a call over a procedure's local, which an autoloaded or
/// unknown-handled callee reaches with `upvar 1` (tclsh 8.4 to 9.1 end
/// `while {$go} {stopper}` where `auto_index(stopper)` defines `stopper`
/// as `upvar 1 go go; set go 0`). A procedure the module defines writes no
/// global.
#[test]
fn a_call_the_module_cannot_see_keeps_a_loop_silent() {
    crate::install_surfaces();
    assert_undecided("set go 1\nwhile {$go} { foo }\n");
    assert_undecided("set ::go 1\nwhile {$::go} { foo }\n");
    assert_undecided("proc p {} {\n set go 1\n while {$go} { foo }\n}\n");
    // A sourced file runs in the frame of the call, a procedure's too.
    assert_undecided("set go 1\nwhile {$go} { source other.tcl }\n");
    assert_undecided("proc p {} {\n set go 1\n while {$go} { source other.tcl }\n}\n");
    assert_verdicts(
        "proc foo {} { puts hi }\nset go 1\nwhile {$go} { foo }\n",
        &["W241"],
    );
}

/// A command the module cannot see inside the body of a `catch` the flow
/// graph keeps as one statement runs as one outside it does, and a
/// computed head is a command the module cannot see: either may end the
/// loop as a write to `::go` does, or to a procedure's local through
/// `upvar 1`. A procedure the module defines is seen, and a body that
/// writes another name leaves the verdict.
#[test]
fn a_catch_body_or_a_computed_head_the_module_cannot_see_keeps_a_loop_silent() {
    crate::install_surfaces();
    for src in [
        "set go 1\ncatch {foo}\nwhile {$go} {puts x}\n",
        "set go 1\ncatch {foo} msg\nwhile {$go} {puts x}\n",
        "set go 1\ncatch {if {1} {foo}}\nwhile {$go} {puts x}\n",
        "set go 1\ncatch {puts [foo]}\nwhile {$go} {puts x}\n",
        "set go 1\ncatch {source other.tcl}\nwhile {$go} {puts x}\n",
        "set go 1\nif {[catch {foo}]} {puts bad}\nwhile {$go} {puts x}\n",
        "set go 1\nset rc [catch {foo} msg]\nwhile {$go} {puts x}\n",
        "set go 1\nwhile {$go} { if {[catch {foo}]} {puts bad} }\n",
        "set go 1\ncatch { namespace eval :: {set go 0} }\nwhile {$go} {puts x}\n",
        "set go 1\ncatch { if {[gets stdin] eq {q}} { set go 0 } }\nwhile {$go} {puts x}\n",
        "set go 1\n$cmd\nwhile {$go} {puts x}\n",
        "set go 1\nputs [$cmd]\nwhile {$go} {puts x}\n",
        "set go 1\nwhile {$go} { $cmd }\n",
        "proc p {} {\n set go 1\n catch { if {1} { source other.tcl } }\n while {$go} {puts x}\n}\n",
        "proc p {} {\n set go 1\n catch { if {1} { foo } }\n while {$go} {puts x}\n}\n",
        "proc p {} {\n set go 1\n $cmd\n while {$go} {puts x}\n}\n",
        "proc p {} {\n set go 1\n if {[catch {foo}]} {puts bad}\n while {$go} {puts x}\n}\n",
    ] {
        assert_undecided(src);
    }
    for src in [
        "proc foo {} { puts hi }\nset go 1\ncatch { if {1} { foo } }\nwhile {$go} {puts x}\n",
        "set go 1\ncatch { if {[gets stdin] eq {q}} { set other 0 } }\nwhile {$go} {puts x}\n",
    ] {
        assert_verdicts(src, &["W241"]);
    }
}

/// A callback the scan cannot read may write the loop's variable, so it
/// ends no verdict it could have drawn: a script spelled as several words
/// is read as the one they make, and a word the run time computes, a
/// substitution of any other command, an expansion and a command the module
/// cannot see are not. A callback that is only cancelled, or stores a
/// script that writes another name, leaves the loop alone.
#[test]
fn a_callback_the_scan_cannot_read_keeps_w241_silent() {
    crate::install_surfaces();
    for src in [
        "set done 0\nafter 100 set done 1\nwhile {!$done} { update }\n",
        "set done 0\nafter idle set done 1\nwhile {!$done} { update }\n",
        "set done 0\nafter 100 incr done\nwhile {!$done} { update }\n",
        "set done 0\nafter 100 $script\nwhile {!$done} { update }\n",
        "set done 0\nafter 100 finish\nwhile {!$done} { update }\n",
        "set done 0\ninterp alias {} fin {} set done 1\nafter 100 fin\nwhile {!$done} { update }\n",
        "set done 0\nafter 100 {*}[list set done 1]\nwhile {!$done} { update }\n",
        "set done 0\nafter 100 [build]\nwhile {!$done} { update }\n",
        "set done 0\nafter 100 {finish now}\nwhile {!$done} { update }\n",
        "proc p {} {\n set done 0\n after 100 $script\n while {!$done} { update }\n}\n",
    ] {
        assert_undecided(src);
    }
    for src in [
        "set done 0\nafter cancel {set done 1}\nwhile {!$done} { update }\n",
        "set id after#0\nset done 0\nafter cancel $id\nwhile {!$done} { update }\n",
        "set done 0\nafter 100 {puts hi}\nwhile {!$done} { update }\n",
        "set done 0\nafter 100 set other 1\nwhile {!$done} { update }\n",
        "proc tick {} { puts hi }\nset done 0\nafter 100 tick\nwhile {!$done} { update }\n",
    ] {
        assert_verdicts(src, &["W241"]);
    }
}

/// The W240 / W241 codes `src` draws under the one `stub` declaration the
/// document states (the registry's loop question, answered by the document).
fn declared_loop_codes(stub: &str, src: &str) -> Vec<String> {
    codes(&format!(
        "# tcl-lsp: stubs-begin\n# tcl-lsp: stub {stub}\n# tcl-lsp: stubs-end\n{src}\n"
    ))
}

/// A command carrying `-loop` reaches W240 / W241 with no name written in
/// the analyser, which is what lets a spec pack ship its own loop
/// construct; the same argument shape without it runs its body once.
/// (Rewritten from `a_declared_loop_is_analysed_under_whatever_name_it_has`
/// and `a_document_declaration_answers_the_loop_question_for_its_name`,
/// which hand-built the registry and called the private candidate query.)
#[test]
fn a_document_declaration_answers_the_loop_question_for_its_name() {
    crate::install_surfaces();
    let spin = "spin {cond:expr body:body}";
    assert_eq!(
        declared_loop_codes(&format!("{spin} -loop"), "spin 1 {puts hi}"),
        ["W241"]
    );
    assert_eq!(
        declared_loop_codes(&format!("{spin} -loop"), "spin 0 {puts hi}"),
        ["W240"]
    );
    assert_eq!(
        declared_loop_codes(&format!("{spin} -loop"), "spin 1 {break}"),
        [] as [String; 0]
    );
    assert_eq!(
        declared_loop_codes(spin, "spin 1 {puts hi}"),
        [] as [String; 0]
    );
    // Nearest wins: a document that redeclares `while` answers for it, so
    // a declaration stating no loop body is not a loop, and one stating
    // it is.
    let redeclared = "while {cond:expr body:body}";
    assert_eq!(
        declared_loop_codes(redeclared, "while 1 {puts hi}"),
        [] as [String; 0]
    );
    assert_eq!(
        declared_loop_codes(&format!("{redeclared} -loop"), "while 1 {puts hi}"),
        ["W241"]
    );
}

/// The step an increment contributes is read through the registry's route
/// over literal words, so no command is read by its spelling. Observed
/// through W241: a counter stepping away from its bound never reaches it.
/// (Rewritten from `the_step_runs_its_route`, which called the private
/// `command_increment`.)
#[test]
fn the_step_runs_its_route() {
    crate::install_surfaces();
    let fires = |step: &str| {
        codes(&format!(
            "proc p {{}} {{ set i 0; while {{$i < 10}} {{ {step} }} }}\n"
        )) == ["W241"]
    };
    assert!(fires("incr i -2"));
    assert!(fires("::incr i -3"));
    assert!(!fires("incr i"));
    assert!(!fires("incr i 3"));
    assert!(!fires("set i 3"));
    // A step on another variable never moves the counter: the loop is infinite.
    assert!(fires("incr j -1"));
    assert!(!fires("incr i $n"));
    assert!(!fires("append i 1"));
}

/// A write or an exit counts only in command position: observed through
/// W241 on `while 1 {BODY}`, which fires exactly when the body cannot
/// leave the loop. (Rewritten from `body_scans_are_command_structural`,
/// which called the private `body_may_exit` and `body_writes_var`; the
/// `body_writes_var` assertions are not kept: the loop-counter write the
/// scan feeds has no separate public observation.)
#[test]
fn body_scans_are_command_structural() {
    crate::install_surfaces();
    let infinite = |body: &str| codes(&format!("while 1 {{{body}}}\n")) == ["W241"];
    // Exits count only as commands.
    for exits in [
        "break",
        "if {$c} {return}",
        "throw MYERR boom",
        "tailcall foo",
        "if {$c} break",
        "if {$c} \"break\"",
        "if {$c} {puts x} else return",
    ] {
        assert!(!infinite(exits), "{exits}");
    }
    for stays in ["puts breakfast", "puts break", "puts \"set i now\""] {
        assert!(infinite(stays), "{stays}");
    }
}

/// `tailcall` leaves a loop only where the dialect's catalogue has it, and
/// `break` everywhere. (Rewritten from
/// `shallow_bounds_metadata_retains_availability_without_default_catalogue_fallback`,
/// which called the private `is_loop_exit_command` and `loop_shape` over
/// hand-built contexts.)
#[test]
fn a_loop_exit_command_follows_the_dialects_availability() {
    crate::install_surfaces();
    let w241 = |body: &str, dialect: &str| {
        analyse(&format!("while 1 {{{body}}}\n"), dialect)
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::W241)
    };
    assert!(!w241("tailcall foo", "tcl9.0"));
    assert!(w241("tailcall foo", "tcl8.4"));
    assert!(!w241("break", "tcl8.4"));
    assert!(!w241("break", "tcl9.0"));
}

fn analyse(src: &str, dialect: &str) -> tcl_diagnostics::analyser::AnalysisResult {
    Analyser::new().analyse(src, dialect)
}

/// A command substitution runs in the loop's frame, so a `break`, `error` or
/// `return` it holds leaves the loop, wherever the substitution sits: a
/// word, a quoted word, an array index or an expression operand. A computed
/// head may name any of them. tclsh 8.5–9.1 leave every loop below (#2639).
#[test]
fn w241_is_silent_when_a_substitution_or_computed_command_leaves_the_loop_2639() {
    crate::install_surfaces();
    for src in [
        "while {1} {set x [error stop]}\n",
        "proc p {} {break}\nset head p\nwhile {1} {$head}\n",
        "while {1} {{*}$h}\n",
        "while 1 {puts \"[break]\"}\n",
        "while 1 {if {[break]} {}}\n",
        "while 1 {set x $::y([break])}\n",
        "for {} {1} {} {set x [error stop]}\n",
        "proc p {} {while 1 {set x [expr {[return 1]}]}}\n",
    ] {
        assert!(codes(src).is_empty(), "{src}");
    }
    for src in [
        "while 1 {incr i}\n",
        "while 1 {puts [string length x]}\n",
        "while 1 {puts {[break]}}\n",
    ] {
        assert_eq!(codes(src), ["W241"], "{src}");
    }
}

/// `lreplace` with its first index past a non-empty list raises on 8.4 and
/// 8.5 and appends from 8.6 (TIP 505); an empty list takes the append
/// everywhere. Measured on tclsh 8.4.20–9.1.0 (#2655).
#[test]
fn w230_lreplace_first_past_nonempty_raises_2655() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5"] {
        let m = code_msgs_for("lreplace {a b} 4 5 x\n", dialect, "W230");
        assert_eq!(m.len(), 1, "{dialect}: {m:?}");
        assert!(
            m[0].contains("raises 'list doesn't contain element 4'"),
            "{m:?}"
        );
        let m = code_msgs_for("lreplace {a b c} 5 end X\n", dialect, "W230");
        assert_eq!(m.len(), 1, "{dialect}: {m:?}");
        assert!(m[0].contains("raises"), "{m:?}");
    }
    for dialect in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let m = code_msgs_for("lreplace {a b} 4 5 x\n", dialect, "W230");
        assert_eq!(m.len(), 1, "{dialect}: {m:?}");
        assert!(m[0].contains("appends"), "{m:?}");
        assert!(!m[0].contains("raise"), "{m:?}");
        assert!(
            code_msgs_for("lreplace {a b c} 5 end X\n", dialect, "W230").is_empty(),
            "{dialect}"
        );
    }
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        let m = code_msgs_for("lreplace {} 3 4 x\n", dialect, "W230");
        assert_eq!(m.len(), 1, "{dialect}: {m:?}");
        assert!(m[0].contains("appends"), "{m:?}");
    }
}

/// Tcl 8.4–8.6 decode a script in the system encoding, so a non-ASCII
/// literal's length is unknown there; 9.x reads UTF-8. Under `LC_ALL=C`
/// tclsh 8.4–8.6 give `string length é` 2, under UTF-8 1 (#2653).
#[test]
fn w232_declines_a_non_ascii_literal_where_the_encoding_decides_2653() {
    crate::install_surfaces();
    let w232 = |src: &str, dialect: &str| code_msgs_for(src, dialect, "W232").len();
    for dialect in ["tcl8.4", "tcl8.6"] {
        assert_eq!(w232("string index é 1\n", dialect), 0, "{dialect}");
        assert_eq!(w232("string index 😀 1\n", dialect), 0, "{dialect}");
        assert_eq!(w232("string index abc 5\n", dialect), 1, "{dialect}");
    }
    for src in [
        "string index é 1\n",
        "string index 😀 1\n",
        "string index abc 5\n",
    ] {
        assert_eq!(w232(src, "tcl9.0"), 1, "{src}");
    }
}

/// W231 belongs to the builtin `lset`: a procedure of that name runs
/// instead, and tclsh 8.4–9.1 print `CUSTOM` for both calls.
#[test]
fn w231_follows_the_command_the_call_resolves_to() {
    crate::install_surfaces();
    let shadowed = "proc lset args {puts CUSTOM}\nset xs {a b c}\nlset xs 9 X\nlset xs -1 X\n";
    let builtin = "set xs {a b c}\nlset xs 9 X\nlset xs -1 X\n";
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        assert!(
            code_msgs_for(shadowed, dialect, "W231").is_empty(),
            "{dialect}"
        );
        assert_eq!(
            code_msgs_for(builtin, dialect, "W231").len(),
            2,
            "{dialect}"
        );
    }
}

/// Each `lindex` path index reads the list the previous index selected.
/// tclsh 8.4–9.1 print `c`, `{}` and `a` for the three literal paths and
/// `c` for the procedure (#2648).
#[test]
fn w230_checks_each_nested_lindex_index_against_its_own_list_2648() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        for src in [
            "puts [lindex {{a b c}} 0 2]\n",
            "puts [lindex {{a b c} z} 0 end-2]\n",
            "proc p {} {\n set xs {{a b c}}\n set idx 2\n puts [lindex $xs 0 $idx]\n}\np\n",
        ] {
            assert!(
                code_msgs_for(src, dialect, "W230").is_empty(),
                "{dialect}: {src}"
            );
        }
        let m = code_msgs_for("puts [list [lindex {{a} b c} 0 2]]\n", dialect, "W230");
        assert_eq!(m.len(), 1, "{dialect}: {m:?}");
        assert!(m[0].contains("list has 1 element"), "{m:?}");
    }
}

/// W230 counts the list value, not its source spelling: tclsh 8.4–9.1 print
/// `c` for both escaped forms and an empty line for index 3 (#2650).
#[test]
fn w230_counts_the_elements_of_an_escaped_list_word_2650() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.6", "tcl9.0"] {
        for src in ["puts [lindex a\\ b\\ c 2]\n", "puts [lindex a\\tb\\nc 2]\n"] {
            assert!(
                code_msgs_for(src, dialect, "W230").is_empty(),
                "{dialect}: {src}"
            );
        }
        let m = code_msgs_for("puts [lindex a\\ b\\ c 3]\n", dialect, "W230");
        assert_eq!(m.len(), 1, "{dialect}: {m:?}");
        assert!(m[0].contains("list has 3 elements"), "{m:?}");
    }
}

/// Tcl 8.4 compiles the namespace body's `lindex` as the builtin before the
/// procedure exists and prints an empty line; 8.5–9.1 run the procedure and
/// print `CUSTOM` (#2651).
#[test]
fn w230_follows_a_namespace_procedure_that_shadows_lindex_2651() {
    crate::install_surfaces();
    let src =
        "namespace eval N {\n proc lindex {args} {return CUSTOM}\n puts [lindex {a b} 100]\n}\n";
    assert_eq!(code_msgs_for(src, "tcl8.4", "W230").len(), 1);
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        assert!(code_msgs_for(src, dialect, "W230").is_empty(), "{dialect}");
        assert_eq!(
            code_msgs_for(
                "namespace eval N {\n puts [lindex {a b} 100]\n}\n",
                dialect,
                "W230"
            )
            .len(),
            1,
            "{dialect}"
        );
    }
}

/// tclsh 9.0 and 9.1 give `xabc` for a negative `string insert` position and
/// `abcx` past the end; 8.x has no `string insert` (#2652).
#[test]
fn w232_says_a_negative_string_insert_clamps_to_the_beginning_2652() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl9.1"] {
        let m = code_msgs_for("puts [string insert abc -1 x]\n", dialect, "W232");
        assert_eq!(m.len(), 1, "{dialect}: {m:?}");
        assert!(m[0].contains("clamped to the beginning"), "{m:?}");
        assert!(!m[0].contains("empty"), "{m:?}");
        assert!(
            code_msgs_for("puts [string insert abc 10 x]\n", dialect, "W232").is_empty(),
            "{dialect}"
        );
    }
}
