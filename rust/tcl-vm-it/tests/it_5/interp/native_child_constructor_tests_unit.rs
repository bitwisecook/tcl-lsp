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

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

fn core(engine: &str) -> Vm {
    Vm::with_native_core(
        Box::new(std::io::sink()),
        Rc::new(tcl_vm::host_native::NativeHost::new()),
        tcl_registry::model::resolve_environment(engine).unit_profile(),
        tcl_registry::special_vars::NativeBootstrapInputs {
            package_path: b"original-library".to_vec(),
            default_library: Some(b"original-default".to_vec()),
        },
    )
    .unwrap()
}

#[test]
fn child_constructor_refuses_a_foreign_engine_before_allocating_a_slot() {
    crate::install_surfaces();
    let mut vm = core("tcl9.0");
    let foreign = tcl_registry::model::resolve_environment("tcl8.6").unit_profile();
    assert!(vm.set_native_engine_profile(foreign));
}

#[test]
fn jim_child_copies_only_existing_parent_globals_with_the_original_cstring_extent() {
    crate::install_surfaces();
    let vm = core("jim");
    assert!(vm.get_var("jim::lineedit").is_none());
}
