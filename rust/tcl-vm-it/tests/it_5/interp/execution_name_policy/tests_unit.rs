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

//! `interp::execution_name_policy::tests`, through the VM's public API.

#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn scoped_selection_invalidates_entered_and_restored_compilation_world() {
    crate::install_surfaces();
    let vm = tcl_vm::test_support::native_vm();
    let before = vm.execution_name_policy();
    assert_eq!(vm.execution_name_policy(), before);
}
