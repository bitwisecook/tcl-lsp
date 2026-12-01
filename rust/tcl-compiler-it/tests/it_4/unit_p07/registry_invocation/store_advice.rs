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

//! Moved from `tcl-compiler/src/registry_invocation/store_advice.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use

/// The `W220` "may be overwritten before it is read" reports for `source`, as
/// (start offset, message).
fn overwrite_reports(source: &str) -> Vec<(u32, String)> {
    crate::unit_support::builders::analyse(source, "tcl8.6")
        .diagnostics
        .iter()
        .filter(|d| d.code.to_string() == "W220" && d.message.contains("may be overwritten"))
        .map(|d| (d.span.start(), d.message.clone()))
        .collect()
}

#[test]
fn original_store_advice_keeps_actual_availability_and_literal_cell_names() {
    crate::install_surfaces();
    // The overwrite advice names the original literal cell, `$literal`, not a
    // variable read.
    let source = "proc p {} {set {$literal} FIRST; set {$literal} SECOND; puts ${$literal}}";
    let reports = overwrite_reports(source);
    let start = u32::try_from(source.find("{$literal} FIRST").unwrap()).unwrap();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].0, start);
    assert!(reports[0].1.contains("'$literal'"), "{reports:?}");
}

#[test]
fn exact_overwrite_interval_rejects_reads_callbacks_and_substituted_values() {
    crate::install_surfaces();
    let source = "proc p {} {set x FIRST; set x SECOND; puts $x}";
    let reports = overwrite_reports(source);
    let start = u32::try_from(source.find("x FIRST").unwrap()).unwrap();
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].0, start);
    assert!(reports[0].1.contains("'x'"));
    // A read between the stores, a substituted second value, an execution
    // trace on `set` and a redefined `set` each withdraw the advice.
    for source in [
        "proc p {} {set x FIRST; puts $x; set x SECOND}",
        "proc p {} {set x FIRST; set x [list SECOND]}",
        "proc watch args {}; trace add execution set enter watch; proc p {} {set x FIRST; set x SECOND}",
        "proc set args {}; proc p {} {set x FIRST; set x SECOND}",
    ] {
        assert_eq!(overwrite_reports(source), Vec::new(), "{source}");
    }
}
