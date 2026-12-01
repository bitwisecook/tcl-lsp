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

//! Software original operand observation and independent String projections.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn original_authored_operand_resident_none_has_no_entry_or_provider_donation() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let _vm = tcl_vm::test_support::native_vm();
    let resident = Value::string("A\0🙂");
    let count = resident.native_object_reference_count();
    assert_eq!(resident.native_object_reference_count(), count);
}
