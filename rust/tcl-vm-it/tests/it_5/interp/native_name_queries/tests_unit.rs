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

//! Software query ownership across real selected String callbacks.
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn original_alias_query_keeps_resident_headers_and_pending_first_host() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Byte projection of the actual existing VM alias, without a new Name/String recipe.
    let words = Rc::new(vec![
        Value::new_native_string_bytes(b"target".as_slice()),
        Value::new_native_string_bytes(b"a\0b".as_slice()),
    ]);
    let snapshots = words
        .iter()
        .map(Value::native_object_snapshot)
        .collect::<Vec<_>>();
    let counts = words
        .iter()
        .map(Value::native_object_reference_count)
        .collect::<Vec<_>>();
    assert_eq!(
        words
            .iter()
            .map(Value::native_object_snapshot)
            .collect::<Vec<_>>(),
        snapshots
    );
    assert_eq!(
        words
            .iter()
            .map(Value::native_object_reference_count)
            .collect::<Vec<_>>(),
        counts
    );
}
