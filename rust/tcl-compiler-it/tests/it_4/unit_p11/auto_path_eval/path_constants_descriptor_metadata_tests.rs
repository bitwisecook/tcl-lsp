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

//! Moved from `tcl-compiler/src/auto_path_eval/path_constants.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::auto_path_eval::*;
use tcl_dialect::DialectProfile;

#[test]
fn authored_path_metadata_keeps_rooted_selection_and_declines_extra_root_projection() {
    crate::install_surfaces();
    let profile = DialectProfile::plain_tcl();
    let plain = constant_path_assignments("set paths {/opt/lib}", profile);
    let rooted = constant_path_assignments("::set paths {/opt/lib}", profile);
    assert_eq!(
        plain
            .iter()
            .map(|write| (&write.name, &write.value))
            .collect::<Vec<_>>(),
        rooted
            .iter()
            .map(|write| (&write.name, &write.value))
            .collect::<Vec<_>>()
    );
    assert_eq!(plain.len(), 1);
    // An unread command runs after its words are substituted, so its
    // barrier is its end (see `an_unread_command_reads_the_constant_in_
    // its_own_words` for the tclsh evidence).
    for head in ["::::set", "set::", "set:::member", ":set", "missing"] {
        let source = format!("{head} paths {{/opt/lib}}");
        let inventory = constant_path_assignments(&source, profile);
        assert!(inventory.is_empty());
    }
}
