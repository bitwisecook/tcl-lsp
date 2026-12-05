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

//! Moved from `tcl-compiler/src/analyser/snapshot.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::state::Analyser;

#[test]
fn restoring_an_empty_snapshot_withdraws_the_previous_temporal_world() {
    crate::install_surfaces();
    let empty = Analyser::new().snapshot();
    let mut restored = Analyser::new();
    restored.analyse("proc decoy {} {}", "tcl9.0");
    assert_ne!(
        restored.head_identities,
        tcl_binding::realm::CommandBindingRealm::default()
    );
    restored.restore(empty);
    assert_eq!(
        restored.head_identities,
        tcl_binding::realm::CommandBindingRealm::default()
    );
    assert!(restored.result.retained_command_realm().is_none());
}
