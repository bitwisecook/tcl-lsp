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

use super::{analyse, references};

#[test]
fn references_reach_my_dispatch_inside_a_static_switch_alias() {
    super::super::install_surfaces();
    let source = concat!(
        "interp alias {} pick {} switch\n",
        "oo::class create C {\n",
        "    method target {} {}\n",
        "    method caller {} {\n",
        "        pick subject {default {my target}}\n",
        "    }\n",
        "}\n",
    );
    let analysis = analyse(source);
    // `target` begins after the four-space indent plus `method `.
    let refs = references(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        2,
        11,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|range| range.start_line).collect();
    assert!(lines.contains(&2), "declaration missing: {refs:?}");
    assert!(
        lines.contains(&4),
        "`my target` inside the resolved alias case body is missing: {refs:?}"
    );
}

#[test]
fn switch_braced_body_references_reach_nested_command() {
    super::super::install_surfaces();
    // tclsh 8.4.20-9.1.0: an unset `$state` raises before `switch` runs;
    // with `set state ready` the `ready` arm calls the procedure.
    let source =
        "proc ready {} {}\nset state ready; switch $state { ready {ready} default {set x 1}}\n";
    let analysis = analyse(source);
    let refs = references(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        5,
        &analysis,
        true,
    );
    assert!(
        refs.iter().any(|r| r.start_line == 0) && refs.iter().any(|r| r.start_line == 1),
        "switch braced body reference missing: {refs:?}"
    );
}
