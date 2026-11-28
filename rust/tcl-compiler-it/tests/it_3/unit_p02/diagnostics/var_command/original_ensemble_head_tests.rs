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

//! Moved from `tcl-compiler/src/analyser/diagnostics/var_command/original_ensemble_head_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use super::super::support::reports;
use tcl_core_types::DiagCode;

#[test]
fn ensemble_head_source_projection_refuses_stale_source_and_original_offsets() {
    crate::install_surfaces();
    // A dynamic head `${prefix}::tail` whose prefix is proven to name the
    // namespace holding `tail` is a known procedure; a tail the namespace does
    // not hold, or a prefix nothing proves, stays a non-literal command name.
    let known = "namespace eval N {proc tail {} {}}; set prefix ::N; ${prefix}::tail";
    assert!(!reports(known, "tcl8.6", DiagCode::W307));
    let unknown_tail = "namespace eval N {proc tail {} {}}; set prefix ::N; ${prefix}::taul";
    assert!(reports(unknown_tail, "tcl8.6", DiagCode::W307));
    let unproven_prefix = "namespace eval N {proc tail {} {}}; ${prefix}::tail";
    assert!(reports(unproven_prefix, "tcl8.6", DiagCode::W307));
}
