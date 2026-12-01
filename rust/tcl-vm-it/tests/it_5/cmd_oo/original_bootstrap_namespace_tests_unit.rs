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
use tcl_runtime_api::{Namespaces, ROOT_NS};

#[test]
fn original_c91_bootstrap_objects_publish_their_actual_private_namespaces() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.1"));
    let absent = vm
        .try_invoke_command(
            "namespace",
            &[
                Value::string("exists"),
                Value::string("::missing_original_oo_private_namespace"),
            ],
        )
        .expect("actual absent namespace observation");
    assert_eq!(absent.code, Code::Ok);
    assert_eq!(absent.result.string_bytes().as_ref(), b"0");
    assert_eq!(
        Namespaces::find_namespace_bytes(&vm, ROOT_NS, b"::missing_original_oo_private_namespace"),
        None
    );
}
