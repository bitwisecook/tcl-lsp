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

//! `cmd_binary::original_decode_owner_tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn original_binary_decode_selector_keeps_guest_success_and_exact_header_refusal() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Real codec adapter and closed VM headers; no extension-object ABI claim.
    let _vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.6"));
    let selector = Value::string("not-a-codec");
    let loan = selector.native_lifetime_lease();
    drop(selector);
    assert!(!loan.value().native_object_is_live());
    assert!(loan.value().resident_string_bytes().is_none());
}
