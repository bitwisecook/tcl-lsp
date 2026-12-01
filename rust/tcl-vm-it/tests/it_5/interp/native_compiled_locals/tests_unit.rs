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

//! `interp::native_compiled_locals::tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn confined_capture_retains_the_selected_duplicate_slot_and_checks_rebinding() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_dialect::DialectProfile::find("tcl9.0").unwrap());
    vm.set_stores_confined(true);
    vm.set_stores_confined(false);
    vm.set_var("::outside", Value::string("GLOBAL")).unwrap();
    vm.set_stores_confined(true);
    assert_eq!(vm.get_var("::outside").unwrap().to_str().as_ref(), "GLOBAL");
}
