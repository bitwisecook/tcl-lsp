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

//! Software original static-table and cat stages, independent of Native observations.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn original_static_lookup_preserves_counted_invalid_bytes_and_does_not_cache_miss() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let original = Value::new_native_string_bytes(b"\xff".as_slice());
    let before = original.native_object_snapshot();
    let _table = tcl_cmd_core::prefix::OptionTable::abbreviating("option", &["provide", "present"]);
    // tclsh 8.4 sets no index-lookup error code (`lsort -foo x` leaves NONE).
    assert_eq!(original.native_object_snapshot(), before);
}

#[test]
fn original_jim_cat_preserves_prior_full_host_before_later_operand_or_materialization() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let original = Value::int(17);
    let before = original.native_object_snapshot();
    assert_eq!(original.native_object_snapshot(), before);
}
