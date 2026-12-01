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

//! The recursive body scan: calls in condition position and deeply nested bodies.

use super::*;

#[test]
fn call_in_if_condition_is_recorded() {
    crate::install_surfaces();
    // Calls embedded in an `if {[q]} ...` predicate are call-graph edges:
    // ::q must appear in ::a's direct calls.
    let ia = build(
        "proc ::q {} { return 1 }\n\
             proc ::a {} { if {[::q]} { puts hi } }",
    );
    let a = fixture_proc(&ia, "::a").expect("::a recorded");
    assert!(
        edge_labels(&ia, &a.calls).contains(&"::q".to_string()),
        "expected ::q in ::a's call graph, got {:?}",
        a.calls
    );
}

#[test]
fn call_inside_catch_in_if_condition_is_recorded() {
    crate::install_surfaces();
    // `if {[catch {p}]} ...` — ::p is reached via BODY-role
    // recursion into the `catch` argument.
    let ia = build(
        "proc ::p {} { return 1 }\n\
             proc ::a {} { if {[catch {::p}]} { puts hi } }",
    );
    let a = fixture_proc(&ia, "::a").expect("::a recorded");
    assert!(
        edge_labels(&ia, &a.calls).contains(&"::p".to_string()),
        "expected ::p in ::a's call graph via BODY recursion, got {:?}",
        a.calls
    );
}

#[test]
fn call_in_while_condition_is_recorded() {
    crate::install_surfaces();
    let ia = build(
        "proc ::q {} { return 1 }\n\
             proc ::a {} { while {[::q]} { break } }",
    );
    let a = fixture_proc(&ia, "::a").expect("::a recorded");
    assert!(
        edge_labels(&ia, &a.calls).contains(&"::q".to_string()),
        "expected ::q via while-condition expr scan, got {:?}",
        a.calls
    );
}

/// `collect_instance_var_writes`
/// and the mutually-recursive `scan_script`/`scan_statement`/
/// `scan_control_flow_statement` trio recurse once per nested
/// `if`/`for`/`while`/`foreach`/`catch`/`try`/`switch` body, with no
/// depth cap of their own before this fix. Transitively bounded to
/// `MAX_LOWER_NEST_DEPTH` (256) by the lowering pass today, so this is
/// defence-in-depth / consistency with every other full-tree walker in
/// this crate, not a currently-reproducible crash. 1000 levels of
/// *source* nesting is comfortably past this new cap; the assertion is
/// that `build_interprocedural_analysis` returns at all, not what it
/// returns. Spawns its own big-stack thread since the lexer/CST/
/// segmenter stages upstream of this walker's own new cap still walk
/// the full un-truncated source nesting before lowering's cap trims
/// it — same rationale as
/// `structured::tests::deeply_nested_if_survives_structured_walk`.
#[test]
pub(super) fn deeply_nested_if_survives_interprocedural_scan() {
    const DEPTH: usize = 1000;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    crate::install_surfaces();
    let mut src = "proc ::p {} {\n".to_owned();
    for _ in 0..DEPTH {
        src.push_str("if {1} {\n");
    }
    src.push_str("set done 1\n");
    for _ in 0..DEPTH {
        src.push_str("}\n");
    }
    src.push_str("}\n");
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let _ = build(&src);
        })
        .unwrap()
        .join()
        .unwrap();
}
