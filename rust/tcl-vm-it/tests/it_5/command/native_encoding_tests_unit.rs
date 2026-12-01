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

//! Original external UTF-8 object-vector observation controls.

#[allow(unused_imports)]
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn external_utf8_binary_result_refuses_foreign_or_jim_issuer() {
    // Authored API negative control, separate from original native availability.
    use tcl_syntax::value::ValueOps;
    crate::install_surfaces();
    for engine in ["tcl8.4", "jim"] {
        let mut vm = crate::fixture::core(
            tcl_registry::model::ingress::resolve_environment(engine).unit_profile(),
        );
        assert!(
            ValueOps::native_external_utf8_result(&mut vm, b"DATA", tcl_dialect::TclVersion::V9_1)
                .is_err()
        );
    }
}
