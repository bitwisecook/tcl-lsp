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

//! The declaration-flow read and overwrite facts of
//! `tcl-compiler/src/command_binding/declaration_flow/tests/evaluation.rs`,
//! observed through the analyser's W210 (read before set) and W220
//! (overwritten before read) diagnostics.

/// Whether the analyser reports `code` on an occurrence of variable `name`
/// (`$name`, `$name(...)` or the bare name) in `source` under Tcl 8.6.
fn flagged(source: &str, code: &str, name: &str) -> bool {
    tcl_diagnostics::analyser::Analyser::new()
        .analyse(source, "tcl8.6")
        .diagnostics
        .iter()
        .any(|diagnostic| {
            diagnostic.code.to_string() == code
                && source
                    .get(diagnostic.span.start() as usize..diagnostic.span.end() as usize)
                    .is_some_and(|text| {
                        text.trim_start_matches('$').split('(').next() == Some(name)
                    })
        })
}

#[test]
fn original_diagnostic_frame_keeps_root_values_and_expanded_loop_bindings() {
    crate::install_surfaces();
    let source = "set spec {{1}}; set names {x}; foreach $names {*}$spec {puts $x}";
    assert!(!flagged(source, "W210", "x"));
}

#[test]
fn original_declaration_graph_preserves_nested_missing_local_reads() {
    crate::install_surfaces();
    for (source, name) in [
        (
            "proc f {n} {set anchor 1; switch -- $n a {for {set j 0} {$j < 3} {incr j} {puts $missing}}}",
            "missing",
        ),
        (
            "proc f {dict} {set anchor 1; ::foreach {k v} $dict {puts \"$k=$missing\"}}",
            "missing",
        ),
        (
            "proc f {items} {set anchor 1; foreach x $items {puts $y; set y $x}}",
            "y",
        ),
    ] {
        assert!(flagged(source, "W210", name), "{source}");
    }
}

#[test]
fn conditional_missing_read_warning_keeps_first_entry_and_rejects_unknown_prefixes() {
    crate::install_surfaces();
    assert!(flagged(
        "proc p {flag} {set anchor 1; while {$flag} {puts $missing; operation}}",
        "W210",
        "missing"
    ));
    assert!(!flagged(
        "proc p {name} {set anchor 1; set $name 1; puts $missing}",
        "W210",
        "missing"
    ));
}

#[test]
fn original_declaration_overwrite_advice_is_conditional_and_ordered() {
    crate::install_surfaces();
    assert!(flagged(
        "proc p {target} {set anchor 1; set b [set {$target}]; set a 1; set a 2; return \"$a$b\"}",
        "W220",
        "a"
    ));
    for source in [
        "proc p {target} {set anchor 1; set b [set $target]; set a 1; set a 2; return \"$a$b\"}",
        "proc p {} {set anchor 1; set a 1; puts $a; set a 2; return $a}",
        "proc p {} {set anchor 1; upvar 1 remote a; set a 1; set a 2; return $a}",
        "proc p {} {set anchor 1; set ::a 1; set ::a 2; return $::a}",
    ] {
        assert!(!flagged(source, "W220", "a"), "{source}");
        assert!(!flagged(source, "W220", "::a"), "{source}");
    }
}

#[test]
fn original_procedure_store_graph_survives_abrupt_reads_without_unknown_writer_grants() {
    crate::install_surfaces();
    for (source, expected) in [
        (
            "proc f {p} {set b [set {$p}]; set a 1; set a 2; return \"$a$b\"}",
            true,
        ),
        (
            "proc f {p} {set b [set $p]; set a 1; set a 2; return \"$a$b\"}",
            false,
        ),
        (
            "proc f {p} {unknown_host; set b [set {$p}]; set a 1; set a 2; return \"$a$b\"}",
            false,
        ),
        (
            "proc f {p} {set b [set {$p}]; rename set saved; set a 1; set a 2; return $a}",
            false,
        ),
        (
            "proc f {p} {set b [set {$p}]; operation; set a 1; set a 2; return $a}",
            false,
        ),
        (
            "proc f {p} {set b [set {$p}]; set other [operation]; set a 1; set a 2; return $a}",
            false,
        ),
    ] {
        assert_eq!(flagged(source, "W220", "a"), expected, "{source}");
    }
}

#[test]
fn original_declaration_graph_keeps_zero_trip_and_no_match_successors() {
    crate::install_surfaces();
    for (source, missing) in [
        (
            "proc p {mode} {set anchor 1; switch -- $mode {a {set x 1}}; puts $x}",
            true,
        ),
        (
            "proc p {mode} {set anchor 1; switch -- $mode {a {set x 1} default {set x 2}}; puts $x}",
            false,
        ),
        (
            "proc p {mode} {set anchor 1; switch -- $mode {a {return} default {error STOP}}; puts $x}",
            false,
        ),
        (
            "proc p {rows} {set anchor 1; foreach i $rows {set x 1}; puts $x}",
            true,
        ),
        (
            "proc p {} {set anchor 1; while {0} {set x 1}; puts $x}",
            true,
        ),
        (
            "proc p {} {set anchor 1; if {0} {puts $x}; set x 1; puts $x}",
            false,
        ),
    ] {
        assert_eq!(flagged(source, "W210", "x"), missing, "{source}");
    }
}

#[test]
fn declared_loop_first_entry_does_not_supply_runtime_zero_trip_proof() {
    crate::install_surfaces();
    for (source, missing) in [
        (
            "proc p {n} {set anchor 1; while {$n > 0} {set x 1; incr n -1}; puts $x}",
            false,
        ),
        (
            "proc p {} {set anchor 1; foreach i {a b} {set x $i}; puts $x}",
            false,
        ),
        (
            "proc p {} {set anchor 1; foreach i {} {set x $i}; puts $x}",
            true,
        ),
        (
            "proc p {rows} {set anchor 1; foreach i $rows {set x $i}; puts $x}",
            true,
        ),
        (
            "proc p {} {set anchor 1; for {set i 0} {$i < 3} {incr i} {set x $i}; puts $x}",
            false,
        ),
        (
            "proc p {n} {set anchor 1; for {set i 0; set i $n} {$i < 3} {incr i} {set x $i}; puts $x}",
            false,
        ),
        (
            "proc p {} {set anchor 1; foreach i {1} {continue; set x 1}; puts $x}",
            true,
        ),
        (
            "proc p {rows} {set anchor 1; foreach i $rows {puts $x; set x $i}}",
            true,
        ),
        (
            "proc p {rows cols} {set anchor 1; foreach r $rows {foreach c $cols {lappend x [list $r $c]}}; puts $x}",
            false,
        ),
        (
            "proc p {rows} {set anchor 1; foreach r $rows {puts $x; lappend x $r}}",
            true,
        ),
    ] {
        assert_eq!(flagged(source, "W210", "x"), missing, "{source}");
    }
}

#[test]
fn indexed_conditions_preserve_declared_zero_trip_reads() {
    crate::install_surfaces();
    let source = "proc p {key} {set anchor 1; while {$a($key)} {set x 1}; puts $x}";
    assert!(flagged(source, "W210", "a"));
    assert!(flagged(source, "W210", "x"));
    assert!(!flagged(source, "W210", "key"));
}

#[test]
fn c86_indexed_conditions_preserve_original_terminal_scripts() {
    crate::install_surfaces();
    let source = "proc p {} {set anchor 1; while {$a([return DONE])} {set x 1}; puts $x}";
    assert!(!flagged(source, "W210", "x"));
}

#[test]
fn conditional_output_candidates_do_not_become_physical_stores() {
    crate::install_surfaces();
    for pattern in ["[a-z]", "^"] {
        let source = format!("proc p {{}} {{set anchor 1; regexp {{{pattern}}} x v; puts $v}}");
        assert!(!flagged(&source, "W210", "v"), "{source}");
    }
    assert!(flagged(
        "proc p {} {set anchor 1; regexp x y v; puts $v}",
        "W210",
        "v"
    ));
    assert!(!flagged(
        "proc p {} {set anchor 1; error stop; puts $other}",
        "W210",
        "other"
    ));
}

#[test]
fn quoted_data_mentions_do_not_supply_executed_reads() {
    crate::install_surfaces();
    for body in [
        "puts {$literal}",
        "foreach item {$literal} {puts $item}",
        "switch -- mode {$literal {puts ARM} default {puts DEFAULT}}",
    ] {
        let source = format!("proc p {{}} {{set anchor 1; {body}}}");
        assert!(!flagged(&source, "W210", "literal"), "{body}");
    }
    assert!(flagged(
        "proc p {} {set anchor 1; puts $live}",
        "W210",
        "live"
    ));
}

#[test]
fn declared_aliases_and_terminal_paths_keep_distinct_read_occurrences() {
    crate::install_surfaces();
    let source = "proc p {} {set anchor 1; variable ::ns::children; puts $children; puts $other; return; puts $dead}";
    assert!(!flagged(source, "W210", "children"));
    assert!(flagged(source, "W210", "other"));
    assert!(!flagged(source, "W210", "dead"));
}
