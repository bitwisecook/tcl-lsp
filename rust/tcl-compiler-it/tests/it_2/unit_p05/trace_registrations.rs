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

//! Moved from `tcl-compiler/src/command_binding/trace_registrations.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::BTreeSet;

use tcl_compiler::command_binding::trace_registrations::*;
use tcl_registry::Traits;

fn names(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn trace_registration_traits_come_from_the_registry_trace_subcommands() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6")
        .commands()
        .clone();
    let trace = registry.get("trace").expect("trace is core");
    for sub in ["add", "remove", "variable", "vdelete"] {
        let sub = trace
            .subcommands
            .iter()
            .find(|candidate| candidate.name == sub)
            .expect("trace subcommand");
        assert!(traits_may_register_trace(sub.traits), "{}", sub.name);
    }
    assert!(!traits_may_register_trace(Traits::empty()));
}
