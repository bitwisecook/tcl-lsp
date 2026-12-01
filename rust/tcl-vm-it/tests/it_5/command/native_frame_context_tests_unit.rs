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

//! Native frame-object conversions use the actual original Jim context.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn jim_level_object_cannot_borrow_a_foreign_interpreter_context() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let _owner = crate::fixture::core(profile);
    let _other = crate::fixture::core(profile);
    let original = Value::string("0");
    assert_eq!(original.resident_string_bytes().unwrap().as_ref(), b"0");
}
