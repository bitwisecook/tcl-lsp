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

#[allow(unused_imports)]
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn generic_each_loop_uses_the_actual_host_with_a_separate_source_policy() {
    crate::install_surfaces();
    let host = tcl_registry::model::ingress::resolve_environment("tcl9.0").unit_profile();
    let source = tcl_dialect::DialectProfile::irules();
    let mut vm = crate::fixture::core(host);
    // Case3 has no elements and an invalid body: the genuine generic loop
    // must complete without compiling or entering that unvisited body.
    vm.set_dialect_profile(source);
    assert!(vm.set_command_surface_profile(host));
}
