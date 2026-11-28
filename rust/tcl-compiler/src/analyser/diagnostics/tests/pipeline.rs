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

//! The diagnostics pipeline itself: the per-unit dispatcher and its memo, de-duplication and disabled codes.

use super::*;

#[test]
fn emit_variable_usage_diagnostics_is_a_noop() {
    // Hook is intentionally empty — running it must leave
    // the diagnostics list untouched.
    let mut a = Analyser::new();
    a.result
        .diagnostics
        .push(diag(DiagCode::W113, Span::new(0, 3), "x"));
    a.emit_variable_usage_diagnostics();
    assert_eq!(a.result.diagnostics.len(), 1);
}

#[test]
fn dedupe_drops_exact_duplicates() {
    // Same code + span + message + severity → kept once.
    let mut a = Analyser::new();
    a.source = "set x 1".to_string().into();
    a.result
        .diagnostics
        .push(diag(DiagCode::W210, Span::new(4, 5), "x not set"));
    a.result
        .diagnostics
        .push(diag(DiagCode::W210, Span::new(4, 5), "x not set"));
    a.dedupe_diagnostics();
    assert_eq!(a.result.diagnostics.len(), 1);
}
#[test]
fn dedupe_keeps_distinct_diagnostics_at_different_spans() {
    let mut a = Analyser::new();
    a.source = "set x 1\nset y 2".to_string().into();
    a.result
        .diagnostics
        .push(diag(DiagCode::W210, Span::new(4, 5), "x"));
    a.result
        .diagnostics
        .push(diag(DiagCode::W210, Span::new(12, 13), "y"));
    a.dedupe_diagnostics();
    assert_eq!(a.result.diagnostics.len(), 2);
}
#[test]
fn dedupe_drops_e002_on_e101_line() {
    // E101 fires on a line; any E002 on the same line is
    // a false positive (arity check confused by the
    // recovered switch) and gets dropped.
    let mut a = Analyser::new();
    a.source = "switch $x { foo {puts foo}".to_string().into();
    let switch_span = Span::new(0, 6);
    a.result
        .diagnostics
        .push(diag(DiagCode::E101, switch_span, "missing open brace"));
    a.result
        .diagnostics
        .push(diag(DiagCode::E002, switch_span, "too few args"));
    a.dedupe_diagnostics();
    assert!(
        a.result
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::E101)
    );
    assert!(
        !a.result
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::E002)
    );
}
#[test]
fn dedupe_keeps_e002_on_unrelated_line() {
    // E101 on line 0, E002 on line 1 — different lines, so
    // the suppression rule doesn't fire.
    let mut a = Analyser::new();
    a.source = "switch $x {\nset y 1".to_string().into();
    a.result
        .diagnostics
        .push(diag(DiagCode::E101, Span::new(0, 6), "missing brace"));
    a.result
        .diagnostics
        .push(diag(DiagCode::E002, Span::new(12, 15), "too few args"));
    a.dedupe_diagnostics();
    assert!(
        a.result
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::E002)
    );
}
#[test]
fn apply_disabled_diagnostics_removes_listed_codes() {
    let mut a =
        Analyser::with_disabled_diagnostics(["W113"].iter().map(|s| (*s).to_string()).collect());
    a.result
        .diagnostics
        .push(diag(DiagCode::W113, Span::new(0, 3), "shadows"));
    a.result
        .diagnostics
        .push(diag(DiagCode::W210, Span::new(0, 3), "unset"));
    a.apply_disabled_diagnostics();
    assert!(
        !a.result
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::W113)
    );
    assert!(
        a.result
            .diagnostics
            .iter()
            .any(|d| d.code == DiagCode::W210)
    );
}
#[test]
fn apply_disabled_diagnostics_no_op_when_empty() {
    let mut a = Analyser::new();
    a.result
        .diagnostics
        .push(diag(DiagCode::W113, Span::new(0, 3), "x"));
    a.apply_disabled_diagnostics();
    assert_eq!(a.result.diagnostics.len(), 1);
}
