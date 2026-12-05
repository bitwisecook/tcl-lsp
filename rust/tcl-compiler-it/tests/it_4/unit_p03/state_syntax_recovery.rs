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

//! Moved from `tcl-compiler/src/analyser/state/syntax_recovery.rs` (item 264a):
//! rewritten against `Analyser::analyse`, since `segment_with_recovery` is private.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;

fn recovery_codes(src: &str) -> (Vec<DiagCode>, Vec<String>) {
    let result = Analyser::new().analyse(src, "tcl");
    let codes = result.diagnostics.iter().map(|d| d.code).collect();
    let names = result
        .command_invocations
        .iter()
        .map(|i| i.name.clone())
        .collect();
    (codes, names)
}

#[test]
fn recovery_splits_swallowed_following_command() {
    crate::install_surfaces();
    // An unterminated `[` whose next line is a known command re-lexes into
    // a clean two-command stream and yields an E201 diagnostic.
    let (codes, names) = recovery_codes("set x [foo bar\nputs done\n");
    assert_eq!(
        codes.iter().filter(|c| **c == DiagCode::E201).count(),
        1,
        "{codes:?}"
    );
    assert!(names.iter().any(|n| n == "set"), "{names:?}");
    assert!(names.iter().any(|n| n == "puts"), "{names:?}");
}

#[test]
fn recovery_is_a_noop_on_clean_input() {
    crate::install_surfaces();
    // No recoverable imbalance: no E201 and both commands are walked.
    let (codes, names) = recovery_codes("set ok [foo]\nputs hi\n");
    assert!(!codes.contains(&DiagCode::E201), "{codes:?}");
    assert!(names.iter().any(|n| n == "set"), "{names:?}");
    assert!(names.iter().any(|n| n == "puts"), "{names:?}");
}
