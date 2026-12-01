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
use tcl_native_model::native_string_materialization::LogicalStringProvider;

#[test]
fn unsupported_declared_binary_purpose_refuses_without_native_fallback() {
    crate::install_surfaces();
    // Software contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_runtime_version(tcl_dialect::TclVersion::V8_6);
    let payload: Rc<[u8]> = Rc::from(b"\xff\0A".as_slice());
    assert!(vm.byte_array_result(Rc::clone(&payload), None).is_ok());
    assert_eq!(
        vm.byte_array_result(payload, Some(LogicalStringProvider::Tcl84CoreSimulation))
            .unwrap_err()
            .native_access_refusal(),
        Some(
            tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                "byte-array result producer"
            )
        )
    );
}
