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

use super::*;

#[test]
fn counted_class_inventory_alone_requires_original_owner() {
    let source = "oo::class create C\\uD800 {}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let counted = analysis
        .original_counted_class_metadata
        .first()
        .unwrap()
        .clone();
    let mut shell = Analyser::new();
    let commands = shell.per_item_setup("proc f {} {}", "tcl8.6");
    shell.defer_proc_bodies = true;
    shell.walk_commands_top_level(&commands, false);
    let body = shell.deferred_bodies.pop().unwrap();
    let mut fragment = analyse_proc_body_isolated(
        &body,
        "tcl8.6",
        &std::collections::HashSet::<String>::new(),
        super::super::state::NonAsciiMode::Off,
        None,
        None,
        None,
    );
    assert!(!fragment_needs_original_source_owner(&fragment));
    fragment
        .result
        .original_counted_class_metadata
        .push(counted);
    assert!(fragment_needs_original_source_owner(&fragment));
}

fn eq(src: &str) {
    let want = Analyser::new().analyse(src, "tcl8.6");
    let got = Analyser::new().analyse_per_item(src, "tcl8.6");
    crate::analyser::types::assert_analysis_results_eq(
        &got,
        &want,
        &format!("per_item != analyse for:\n{src}"),
    );
}

/// One `analyse_per_item` run, reported as *both* the gate it tripped and
/// the result it produced.
///
/// The gate and the result come from the same pass deliberately.  Asking
/// for them separately — one `analyse_per_item` for the gate, a second for
/// the result — analysed every fixture twice for no extra coverage: the two
/// runs are the same pure function of `(src, dialect)`, so the second can
/// only ever agree with the first.  On the oversized-body fixtures below
/// that redundancy was minutes per test.
fn gate_and_result(src: &str, dialect: &str) -> (Option<PerItemFallback>, AnalysisResult) {
    let mut a = Analyser::new();
    let got = a.analyse_per_item(src, dialect);
    (a.per_item_fallback, got)
}

/// Assert that `src` reaches the incremental fast path — i.e. no gate
/// fired.  Also asserts byte-identity with the whole-file walk, so a
/// widened gate can never buy speed with a wrong answer.
fn fast_path(src: &str) {
    let (gate, got) = gate_and_result(src, "tcl8.6");
    assert_eq!(gate, None, "expected fast path for:\n{src}");
    let want = Analyser::new().analyse(src, "tcl8.6");
    crate::analyser::types::assert_analysis_results_eq(
        &got,
        &want,
        &format!("per_item != analyse for:\n{src}"),
    );
}

/// Assert that `src` hands off to a full walk with `reason`, and that the
/// handed-off result still matches the whole-file walk exactly.
fn falls_back(src: &str, dialect: &str, reason: PerItemFallback) {
    let (gate, got) = gate_and_result(src, dialect);
    assert_eq!(gate, Some(reason), "gate for:\n{src}");
    let want = Analyser::new().analyse(src, dialect);
    crate::analyser::types::assert_analysis_results_eq(
        &got,
        &want,
        &format!("per_item != analyse for:\n{src}"),
    );
}

// Oversized-body guard.  Analysing a body in isolation costs far more
// than analysing the same content in place, so a generated single-body
// document must not be handed to the decomposition just because it is
// Tk-clean.

#[test]
fn oversized_body_hands_off_to_the_whole_file_walk() {
    // The guard measures body *bytes* (`db.body_text.len()`), not command
    // count, so the fixture only has to be large — it does not also have to
    // be 26,000 separate commands.  Two real commands keep the body a body,
    // and one long comment carries it past the threshold: same gate, same
    // fallback, but the whole-file walk the fallback pays for then costs
    // seconds instead of minutes at `opt-level = 0`.
    let filler = "x".repeat(OVERSIZED_BODY_BYTES);
    let src = format!("proc generated {{}} {{\n    set x 1\n    set y 2\n    # {filler}\n}}\n");
    assert!(
        src.len() > OVERSIZED_BODY_BYTES,
        "fixture must be oversized"
    );
    falls_back(&src, "tcl8.6", PerItemFallback::OversizedBody);
}

#[test]
fn ordinary_large_body_stays_on_the_fast_path() {
    // Well under the threshold: a big hand-written proc keeps its
    // memoisation. The guard exists for generated files, not large ones.
    let body = "    set x 1\n".repeat(1000);
    let src = format!("proc big {{}} {{\n{body}}}\nproc other {{}} {{ set y 2 }}\n");
    assert!(src.len() < OVERSIZED_BODY_BYTES, "fixture must be ordinary");
    fast_path(&src);
}

#[test]
fn many_small_bodies_totalling_over_the_threshold_stay_fast() {
    // The guard is per body, not per document: a document made of many
    // ordinary procs is exactly the case per-body memoisation pays off
    // for, however large the file gets.
    //
    // As above, the threshold is byte-based, so each body reaches its size
    // with a comment rather than with 80 more commands — what this test
    // pins is that 400 under-threshold bodies summing to over the threshold
    // keep the fast path, not how many commands each one holds.
    // Each body reaches its size with a comment rather than with 80 more
    // commands, and the document clears the threshold with 100 bodies
    // rather than 400.  Isolated-body analysis carries a large *per body*
    // constant — that cliff is the whole reason the guard above exists — so
    // body count, not body content, is what costs time here.  What the test
    // pins: every body is under the per-body guard, their sum is over it,
    // and the fast path still holds.
    use std::fmt::Write as _;
    let pad = "y".repeat(3000);
    let body = format!("    set x 1\n    set y 2\n    # {pad}\n");
    assert!(
        body.len() < OVERSIZED_BODY_BYTES,
        "each body must stay under the per-body guard"
    );
    let mut src = String::new();
    for i in 0..100 {
        let _ = write!(src, "proc p{i} {{}} {{\n{body}}}\n");
    }
    assert!(src.len() > OVERSIZED_BODY_BYTES, "fixture must be large");
    fast_path(&src);
}

#[test]
fn isolated_global_reads_retain_selected_literal_name_and_element_data() {
    let source = "set {::$literal} VALUE; set {::arr($literal)} ARRAY; set {::arr()} EMPTY_INDEX; set {::} EMPTY; proc read_names {} {puts ${::$literal}; puts ${::arr($literal)}; puts ${::arr()}; puts ${::}}";
    let mut shell = Analyser::new();
    let commands = shell.per_item_setup(source, "tcl8.6");
    shell.defer_proc_bodies = true;
    shell.walk_commands_top_level(&commands, false);
    shell.defer_proc_bodies = false;
    assert_eq!(shell.deferred_bodies.len(), 1);
    let body = shell.deferred_bodies.pop().unwrap();
    let fragment = analyse_proc_body_isolated(
        &body,
        "tcl8.6",
        &std::collections::HashSet::<String>::new(),
        super::super::state::NonAsciiMode::Off,
        None,
        None,
        None,
    );
    let scalar = fragment
        .global_reads
        .iter()
        .find(|read| read.base_name == "::$literal")
        .expect("original scalar source read");
    assert!(scalar.element.is_none());
    let element = fragment
        .global_reads
        .iter()
        .find(|read| read.base_name == "::arr")
        .expect("original array source read");
    assert_eq!(element.element.as_deref(), Some("$literal"));
    assert!(
        fragment
            .global_reads
            .iter()
            .all(|read| read.base_name != "::literal")
    );
    let empty = fragment
        .global_reads
        .iter()
        .find(|read| read.base_name == "::")
        .expect("original absolute empty-name source read");
    assert!(empty.element.is_none());
    let empty_element = fragment
        .global_reads
        .iter()
        .find(|read| read.base_name == "::arr" && read.element.as_deref() == Some(""))
        .expect("original empty-index array source read");
    assert_eq!(empty_element.element.as_deref(), Some(""));
    eq(source);
}

#[test]
fn isolated_method_seed_names_keep_literal_sigils_from_the_original_class() {
    let source = "oo::class create C {variable {$literal} {${braced}}; method m {} {}}";
    let mut shell = Analyser::new();
    let commands = shell.per_item_setup(source, "tcl8.6");
    shell.defer_proc_bodies = true;
    shell.walk_commands_top_level(&commands, false);
    shell.defer_proc_bodies = false;
    assert_eq!(shell.deferred_bodies.len(), 1);
    let body = shell.deferred_bodies.pop().unwrap();
    assert!(body.is_method);
    assert!(body.seeded_variables.contains(&"$literal".to_owned()));
    assert!(body.seeded_variables.contains(&"${braced}".to_owned()));
    let fragment = analyse_proc_body_isolated(
        &body,
        "tcl8.6",
        &std::collections::HashSet::<String>::new(),
        super::super::state::NonAsciiMode::Off,
        None,
        None,
        None,
    );
    assert!(fragment.proc_scope.variables.contains_key("$literal"));
    assert!(fragment.proc_scope.variables.contains_key("${braced}"));
    assert!(
        !fragment.proc_scope.variables.contains_key("literal")
            && !fragment.proc_scope.variables.contains_key("braced")
    );
}
