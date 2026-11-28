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

//! Moved from `tcl-compiler/src/analyser/diagnostics/var_command/self_dispatch_observation_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use super::super::support::reports;
use tcl_core_types::DiagCode;

#[test]
fn source_table_disturbance_retains_alias_and_rename_withdrawal_without_tail_matching() {
    crate::install_surfaces();
    // An unknown `my` method is reported until the source disturbs the `my`
    // keyword itself; a same-tail command elsewhere does not disturb it.
    let class =
        "oo::class create Dog {\n method bark {} { return woof }\n method go {} { my bork }\n}";
    let reported = |prefix: &str| reports(&format!("{prefix}{class}"), "tcl8.6", DiagCode::W308);
    assert!(reported(""));
    assert!(reported("interp alias {} ::Other::my {} puts; "));
    for disturbing in [
        "interp alias {} ::my {} puts; ",
        "rename my moved; ",
        "proc my args {}; ",
        "rename ::my {}; ",
    ] {
        assert!(!reported(disturbing), "{disturbing}");
    }
}
