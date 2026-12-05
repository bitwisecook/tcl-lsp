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

//! Moved from `tcl-compiler/src/source_command_observation.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::source_command_observation::*;

#[test]
fn selected_report_aliases_preserve_literal_colons_and_refuse_colliding_geometry() {
    crate::install_surfaces();
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let prototype = registry.get_exact("my").unwrap().clone();
    for label in [
        "::my",
        ":my",
        "Other::my",
        "Other:::my",
        "::::my",
        "my:::member",
        "",
        "::",
    ] {
        let mut spec = prototype.clone();
        spec.name = label;
        registry.insert(spec);
    }
    for (label, bare, rooted) in [
        ("my", "my", "::my"),
        ("::my", "my", "::my"),
        (":my", ":my", ":::my"),
        ("Other::my", "Other::my", "::Other::my"),
    ] {
        let selected = registry.get_exact(label).unwrap().descriptor_key();
        let probe = SelfDispatchSourceTableProbe::for_selected_descriptor(selected).unwrap();
        assert!(probe.any_reported_key(|name| name == bare));
        assert!(probe.any_reported_key(|name| name == rooted));
        assert!(!probe.any_reported_key(|name| name == "::Unrelated::my"));
        if label != "my" && label != "::my" {
            assert!(!probe.any_reported_key(|name| name == "::my"));
        }
    }
    for label in ["Other:::my", "::::my", "my:::member", "", "::"] {
        assert!(
            SelfDispatchSourceTableProbe::for_selected_descriptor(
                registry.get_exact(label).unwrap().descriptor_key()
            )
            .is_none()
        );
    }
}
