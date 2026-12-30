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

//! #3109: a call to a qualified import keeps its navigation when the import
//! is renamed or deleted later. On tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
//! 9.1.0 the first `dst::p` runs `::src::p`, the call after the deletion is
//! `invalid command name`, and `::src::p` itself stays live.

use serde_json::Value;

use crate::common::helpers::{hover_text, locations};
use crate::common::{Lsp, unique_uri};

fn reference_lines(lsp: &mut Lsp, uri: &str, line: u32, col: u32) -> Vec<u64> {
    let mut lines: Vec<u64> = locations(&lsp.references(uri, line, col, true))
        .iter()
        .filter_map(|loc| loc.range["start"]["line"].as_u64())
        .filter(|&l| l <= 2)
        .collect();
    lines.sort_unstable();
    lines.dedup();
    lines
}

fn definition_line(lsp: &mut Lsp, uri: &str, line: u32, col: u32) -> Option<Value> {
    locations(&lsp.definition(uri, line, col))
        .first()
        .map(|loc| loc.range["start"]["line"].clone())
}

#[test]
fn a_qualified_import_call_before_its_deletion_keeps_navigation_issue_3109() {
    for retire in [
        "rename dst::p {}",
        "rename ::dst::p {}",
        "rename dst::p dst::q",
    ] {
        let src = format!(
            "namespace eval src {{proc p {{}} {{return 1}}; namespace export p}}\n\
             namespace eval dst {{namespace import ::src::p}}\n\
             puts [dst::p]\n\
             {retire}\n\
             puts [::src::p]\n\
             puts [catch {{dst::p}}]\n"
        );
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, &src);
        let diags = lsp.await_diagnostics(&uri);
        assert!(
            !diags.iter().any(|d| {
                d.get("code").and_then(Value::as_str) == Some("W123")
                    && d["range"]["start"]["line"].as_u64() != Some(5)
            }),
            "{retire}: no live call is unknown: {diags:?}"
        );
        assert_eq!(
            definition_line(&mut lsp, &uri, 2, 8),
            Some(Value::from(0)),
            "{retire}: the live import call reaches `proc p`"
        );
        assert!(
            hover_text(&lsp.hover(&uri, 2, 8)).contains("proc ::src::p"),
            "{retire}: the live import call hovers as `::src::p`"
        );
        assert_eq!(
            reference_lines(&mut lsp, &uri, 2, 8),
            vec![0, 1, 2],
            "{retire}: the live import call lists `proc p`, the import word and itself"
        );
        assert_eq!(
            definition_line(&mut lsp, &uri, 4, 9),
            Some(Value::from(0)),
            "{retire}: retiring the import leaves `::src::p`"
        );
        assert!(
            locations(&lsp.definition(&uri, 5, 14)).is_empty(),
            "{retire}: the retired import has no definition"
        );
    }
}

#[test]
fn a_qualified_import_call_lists_its_import_and_itself_issue_3109() {
    // Control without a later deletion: tclsh runs `dst::p` as `::src::p`.
    let src = "namespace eval src {proc p {} {return 1}; namespace export p}\n\
               namespace eval dst {namespace import ::src::p}\n\
               puts [dst::p]\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    lsp.await_diagnostics(&uri);
    assert_eq!(definition_line(&mut lsp, &uri, 2, 8), Some(Value::from(0)));
    assert_eq!(reference_lines(&mut lsp, &uri, 2, 8), vec![0, 1, 2]);
}

#[test]
fn a_nearer_procedure_keeps_its_qualified_call_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: in `::n`, `dst::p` runs `::n::dst::p`
    // (`local`); at global level it runs the import (`src`).
    let src = "namespace eval src {proc p {} {return src}; namespace export p}\n\
               namespace eval dst {namespace import ::src::p}\n\
               namespace eval n::dst {proc p {} {return local}}\n\
               namespace eval n {puts [dst::p]}\n\
               puts [dst::p]\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    lsp.await_diagnostics(&uri);
    let lines: Vec<u64> = locations(&lsp.references(&uri, 0, 25, true))
        .iter()
        .filter_map(|loc| loc.range["start"]["line"].as_u64())
        .collect();
    assert!(
        lines.contains(&4),
        "the global call reaches the import: {lines:?}"
    );
    assert!(
        !lines.contains(&3),
        "the call in `n` runs `::n::dst::p`: {lines:?}"
    );
    assert_eq!(definition_line(&mut lsp, &uri, 3, 25), Some(Value::from(2)));
}

#[test]
fn an_alias_over_the_import_takes_its_later_calls_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: `dst::p` returns `src`, then `other` once the
    // alias replaces the imported command.
    let src = "namespace eval src {proc p {} {return src}; namespace export p}\n\
               proc other {} {return other}\n\
               namespace eval dst {namespace import ::src::p}\n\
               puts [dst::p]\n\
               interp alias {} ::dst::p {} ::other\n\
               puts [dst::p]\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    lsp.await_diagnostics(&uri);
    let lines: Vec<u64> = locations(&lsp.references(&uri, 0, 25, true))
        .iter()
        .filter_map(|loc| loc.range["start"]["line"].as_u64())
        .collect();
    assert!(
        lines.contains(&3),
        "the call before the alias runs `::src::p`: {lines:?}"
    );
    assert!(
        !lines.contains(&5),
        "the call after the alias runs `::other`: {lines:?}"
    );
}

fn reference_lines_from_source(src: &str) -> Vec<u64> {
    reference_lines_at(src, 0, 25)
}

/// References to the procedure declared on `line`:`col`, by line.
fn reference_lines_at(src: &str, line: u32, col: u32) -> Vec<u64> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    lsp.await_diagnostics(&uri);
    locations(&lsp.references(&uri, line, col, true))
        .iter()
        .filter_map(|loc| loc.range["start"]["line"].as_u64())
        .collect()
}

#[test]
fn a_nearer_rename_destination_keeps_its_qualified_call_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: in `n`, `dst::p` runs the renamed `::other`.
    let lines = reference_lines_from_source(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         namespace eval dst {namespace import ::src::p}\n\
         namespace eval n::dst {}\n\
         rename ::other ::n::dst::p\n\
         namespace eval n {puts [dst::p]}\n",
    );
    assert!(
        !lines.contains(&5),
        "the call in `n` runs `::other`: {lines:?}"
    );
}

#[test]
fn a_namespace_path_candidate_keeps_its_qualified_call_issue_3109() {
    // tclsh 8.5.19 to 9.1.0: in `n`, `dst::p` runs `::pathns::dst::p`.
    let lines = reference_lines_from_source(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         namespace eval dst {namespace import ::src::p}\n\
         namespace eval pathns::dst {proc p {} {return pathns}}\n\
         namespace eval n {namespace path ::pathns; puts [dst::p]}\n",
    );
    assert!(
        !lines.contains(&3),
        "the call in `n` runs `::pathns::dst::p`: {lines:?}"
    );
}

#[test]
fn an_alias_over_an_intermediate_import_takes_its_later_calls_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: `dst::p` follows `::mid::p` to `src`, then runs
    // `other` once the alias replaces the re-exported `::mid::p`.
    let lines = reference_lines_from_source(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         namespace eval mid {namespace import ::src::p; namespace export p}\n\
         namespace eval dst {namespace import ::mid::p}\n\
         puts [dst::p]\n\
         interp alias {} ::mid::p {} ::other\n\
         puts [dst::p]\n",
    );
    assert!(
        lines.contains(&4),
        "the call before the alias runs `::src::p`: {lines:?}"
    );
    assert!(
        !lines.contains(&6),
        "the call after the alias runs `::other`: {lines:?}"
    );
}

#[test]
fn an_alias_over_the_import_source_takes_its_later_calls_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: `dst::p` returns `src`, then `other` once the
    // alias replaces `::src::p` itself; the import follows the new command.
    let lines = reference_lines_from_source(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         namespace eval dst {namespace import ::src::p}\n\
         puts [dst::p]\n\
         interp alias {} ::src::p {} ::other\n\
         puts [dst::p]\n",
    );
    assert!(
        lines.contains(&3),
        "the call before the alias runs `::src::p`: {lines:?}"
    );
    assert!(
        !lines.contains(&5),
        "the call after the alias runs `::other`: {lines:?}"
    );
}

#[test]
fn an_alias_into_a_vacated_source_slot_leaves_the_import_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: the rename moves `::src::p`, and the import with
    // it, so the later alias fills an empty slot and `dst::p` still returns
    // `src`.
    let lines = reference_lines_from_source(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         namespace eval dst {namespace import ::src::p}\n\
         rename ::src::p ::src::pp\n\
         interp alias {} ::src::p {} ::other\n\
         puts [dst::p]\n",
    );
    assert!(
        lines.contains(&5),
        "the call still runs the moved procedure: {lines:?}"
    );
}

#[test]
fn an_alias_over_the_moved_import_source_takes_its_later_calls_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: the import follows `::src::p` to `::src::pp`,
    // and the alias that replaces it there takes `dst::p` to `other`.
    let lines = reference_lines_from_source(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         namespace eval dst {namespace import ::src::p}\n\
         puts [dst::p]\n\
         rename ::src::p ::src::pp\n\
         interp alias {} ::src::pp {} ::other\n\
         puts [dst::p]\n",
    );
    assert!(
        lines.contains(&3),
        "the call before the move runs `::src::p`: {lines:?}"
    );
    assert!(
        !lines.contains(&6),
        "the call after the alias runs `::other`: {lines:?}"
    );
}

#[test]
fn a_procedure_over_an_earlier_alias_keeps_its_import_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: `proc ::src::p` replaces the earlier alias, so
    // `dst::p` returns `src` before the import is deleted.
    let src = "proc other {} {return other}\n\
               interp alias {} ::src::p {} ::other\n\
               namespace eval src {proc p {} {return src}; namespace export p}\n\
               namespace eval dst {namespace import ::src::p}\n\
               puts [dst::p]\n\
               rename dst::p {}\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    lsp.await_diagnostics(&uri);
    let lines: Vec<u64> = locations(&lsp.references(&uri, 2, 25, true))
        .iter()
        .filter_map(|loc| loc.range["start"]["line"].as_u64())
        .collect();
    assert!(lines.contains(&4), "the call runs `::src::p`: {lines:?}");
}

#[test]
fn a_forced_import_over_an_earlier_alias_keeps_the_chain_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: the forced import replaces the alias on
    // `::mid::p`, so `dst::p` follows it to `src`.
    let lines = reference_lines_at(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         interp alias {} ::mid::p {} ::other\n\
         namespace eval mid {namespace import -force ::src::p; namespace export p}\n\
         namespace eval dst {namespace import ::mid::p}\n\
         puts [dst::p]\n\
         rename dst::p {}\n",
        0,
        25,
    );
    assert!(lines.contains(&5), "the call runs `::src::p`: {lines:?}");
}

#[test]
fn an_alias_over_a_command_moved_before_the_import_leaves_it_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: the import captures the second `::src::p`, so the
    // alias over the first one's new name leaves `dst::p` returning `new`.
    let lines = reference_lines_at(
        "namespace eval src {proc p {} {return old}; namespace export p}\n\
         rename ::src::p ::src::pp\n\
         namespace eval src {proc p {} {return new}}\n\
         namespace eval dst {namespace import ::src::p}\n\
         proc other {} {return other}\n\
         interp alias {} ::src::pp {} ::other\n\
         puts [dst::p]\n\
         rename dst::p {}\n",
        2,
        25,
    );
    assert!(
        lines.contains(&6),
        "the call runs the new `::src::p`: {lines:?}"
    );
}

#[test]
fn a_procedure_over_a_later_alias_takes_the_import_back_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: the import follows `::src::p` through the alias
    // to the procedure declared over it, so `dst::p` returns `new`.
    let lines = reference_lines_at(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         namespace eval dst {namespace import ::src::p}\n\
         interp alias {} ::src::p {} ::other\n\
         proc ::src::p {} {return new}\n\
         puts [dst::p]\n\
         rename dst::p {}\n",
        4,
        12,
    );
    assert!(
        lines.contains(&5),
        "the call runs the new `::src::p`: {lines:?}"
    );
}

#[test]
fn a_forced_import_over_an_alias_on_the_call_slot_keeps_it_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: the forced import replaces the alias on
    // `::dst::p`, so `dst::p` returns `src`.
    let lines = reference_lines_at(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         interp alias {} ::dst::p {} ::other\n\
         namespace eval dst {namespace import -force ::src::p}\n\
         puts [dst::p]\n\
         rename dst::p {}\n",
        0,
        25,
    );
    assert!(lines.contains(&4), "the call runs `::src::p`: {lines:?}");
}

fn definition_line_in(src: &str, line: u32, col: u32) -> Option<Value> {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    lsp.await_diagnostics(&uri);
    definition_line(&mut lsp, &uri, line, col)
}

#[test]
fn an_alias_in_a_procedure_that_may_never_run_leaves_the_import_issue_3109() {
    // tclsh 8.4.20 to 9.1.0 print `src`: neither `mock` nor `setup` runs.
    for src in [
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         namespace eval dst {namespace import ::src::p}\n\
         proc mock {} {interp alias {} ::src::p {} ::other}\n\
         namespace eval dst {puts [p]}\n",
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         proc setup {} {interp alias {} ::src::p {} ::other}\n\
         namespace eval dst {namespace import ::src::p}\n\
         namespace eval dst {puts [p]}\n",
    ] {
        assert_eq!(
            definition_line_in(src, 4, 26),
            Some(Value::from(0)),
            "{src}"
        );
    }
}

#[test]
fn an_import_made_after_its_source_was_deleted_reaches_nothing_issue_3109() {
    // tclsh 8.4.20 to 9.1.0: `1invalid command name "b::p"`.
    let src = "namespace eval a {proc p {} {return a}; namespace export p}\n\
               rename a::p {}\n\
               namespace eval b {namespace import ::a::p}\n\
               puts [catch {b::p} m]$m\n";
    assert_eq!(definition_line_in(src, 3, 14), None);
    assert!(
        !reference_lines_at(src, 0, 23).contains(&3),
        "the call reaches no procedure"
    );
}

#[test]
fn a_declaration_after_the_call_leaves_the_alias_in_place_issue_3109() {
    // tclsh 8.4.20 to 9.1.0 print `other`.
    let src = "namespace eval src {proc p {} {return src}; namespace export p}\n\
               proc other {} {return other}\n\
               namespace eval dst {namespace import ::src::p}\n\
               interp alias {} ::dst::p {} ::other\n\
               puts [dst::p]\n\
               proc ::dst::p {} {return new}\n";
    assert!(!reference_lines_at(src, 0, 25).contains(&4), "{src}");
}

#[test]
fn each_alias_over_the_import_takes_the_calls_after_it_issue_3196() {
    // tclsh 8.4.20 to 9.1.0 print `other`.
    let lines = reference_lines_from_source(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         proc other {} {return other}\n\
         proc third {} {return third}\n\
         namespace eval dst {namespace import ::src::p}\n\
         interp alias {} ::dst::p {} ::other\n\
         puts [dst::p]\n\
         interp alias {} ::dst::p {} ::third\n",
    );
    assert!(
        !lines.contains(&5),
        "the call between the aliases runs `::other`: {lines:?}"
    );
}

#[test]
fn a_forced_import_over_the_source_takes_its_later_calls_issue_3196() {
    // tclsh 8.4.20 to 9.1.0 print `src`, then `other`.
    let source = "namespace eval src {proc p {} {return src}; namespace export p}\n\
         namespace eval other {proc p {} {return other}; namespace export p}\n\
         namespace eval dst {namespace import ::src::p}\n\
         puts [dst::p]\n\
         namespace eval src {namespace import -force ::other::p}\n\
         puts [dst::p]\n";
    let replaced = reference_lines_from_source(source);
    assert!(
        replaced.contains(&3) && !replaced.contains(&5),
        "only the first call runs `::src::p`: {replaced:?}"
    );
    let imported = reference_lines_at(source, 1, 27);
    assert!(
        imported.contains(&5) && !imported.contains(&3),
        "only the second call runs `::other::p`: {imported:?}"
    );
}

#[test]
fn a_forced_import_into_a_vacated_source_slot_leaves_the_import_issue_3196() {
    // tclsh 8.4.20 to 9.1.0 print `src`: the rename moved the import's command.
    let lines = reference_lines_from_source(
        "namespace eval src {proc p {} {return src}; namespace export p}\n\
         namespace eval other {proc p {} {return other}; namespace export p}\n\
         namespace eval dst {namespace import ::src::p}\n\
         rename ::src::p ::src::pp\n\
         namespace eval src {namespace import -force ::other::p}\n\
         puts [dst::p]\n",
    );
    assert!(
        lines.contains(&5),
        "the call still runs the moved procedure: {lines:?}"
    );
}
