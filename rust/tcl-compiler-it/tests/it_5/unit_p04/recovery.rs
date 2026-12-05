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

//! Moved from `tcl-compiler/src/analyser/recovery.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;

fn diagnostics(source: &str) -> Vec<(DiagCode, String)> {
    Analyser::new()
        .analyse(source, "tcl8.6")
        .diagnostics
        .iter()
        .map(|d| (d.code, source[d.span.as_range()].to_owned()))
        .collect()
}

fn has(source: &str, code: DiagCode) -> bool {
    diagnostics(source).iter().any(|(c, _)| *c == code)
}

// The five tests below were written against the private
// `recover_stray_close_bracket` and `recover_missing_open_brace`; they now
// observe the diagnostics those recoveries produce through `Analyser::analyse`.
// The merged argv words (`[string]` at index 2, the spliced switch cases) are
// private and no longer asserted.

#[test]
fn recover_stray_close_bracket_repairs_typo_with_known_command() {
    crate::install_surfaces();
    // ``set x string]`` — the stray ``]`` after a known command name is
    // reported on that word.
    assert!(diagnostics("set x string]").contains(&(DiagCode::E100, "string]".to_owned())));
}

#[test]
fn recover_stray_close_bracket_does_not_merge_command_name() {
    crate::install_surfaces();
    // The recovery only touches argv[1..]: the ``set`` command name is
    // never part of the reported word.
    let found = diagnostics("set string]");
    assert!(
        found.contains(&(DiagCode::E100, "string]".to_owned())),
        "{found:?}"
    );
    assert!(
        found.iter().all(|(_, text)| !text.starts_with("set")),
        "{found:?}"
    );
}

#[test]
fn recover_missing_open_brace_emits_e101_and_consumes_orphans() {
    crate::install_surfaces();
    // Both ``foo`` and ``bar`` are orphaned switch cases: one E101, and the
    // orphan bodies are not analysed as stray commands.
    let source = "switch $x\nfoo { puts hi }\nbar { puts bye }";
    assert!(has(source, DiagCode::E101));
    assert!(!has(source, DiagCode::E002));
    assert!(!has(source, DiagCode::E003));
}

#[test]
fn recover_missing_open_brace_no_op_for_form_2_switch() {
    crate::install_surfaces();
    assert!(!has("switch $x { a {b} c {d} }", DiagCode::E101));
}

#[test]
fn recover_missing_open_brace_no_op_when_no_orphans() {
    crate::install_surfaces();
    // ``puts hi`` is a known command so it cannot be a switch-case orphan.
    assert!(!has("switch $x\nputs hi", DiagCode::E101));
}

#[test]
fn recover_missing_open_brace_stops_at_known_user_proc() {
    crate::install_surfaces();
    // A call to an already-declared user proc with one braced argument is
    // not swallowed as an extra orphaned case: it is analysed as the call it
    // is (E003, the proc takes no argument), while the genuine case is
    // consumed (E101).
    let source = "proc renderReport {} {}\nswitch $x\na { puts hi }\nrenderReport { prose text }";
    let found = diagnostics(source);
    assert!(found.iter().any(|(c, _)| *c == DiagCode::E101), "{found:?}");
    assert!(
        found.contains(&(DiagCode::E003, "{ prose text }".to_owned())),
        "{found:?}"
    );
}
