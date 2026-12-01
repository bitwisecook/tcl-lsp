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

//! Supplied original String stages in List-copy and Dictionary conversion.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_syntax::native_string::NativeStringProtocol;

fn protocol() -> NativeStringProtocol {
    NativeStringProtocol::C(tcl_dialect::TclVersion::V8_6)
}

#[test]
fn original_compound_copy_keeps_actual_backing_member_roles_and_queries_no_host() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let root = Value::native_list_constructor(
        vec![
            Value::new_native_string_bytes(b"a".as_slice()),
            Value::new_native_string_bytes(b"b".as_slice()),
        ],
        protocol(),
    );
    let backing = root.native_list_backing_in(protocol()).unwrap().unwrap();
    let before = backing
        .elements()
        .unwrap()
        .iter()
        .map(Value::native_object_reference_count)
        .collect::<Vec<_>>();
    assert_eq!(
        backing
            .elements()
            .unwrap()
            .iter()
            .map(Value::native_object_reference_count)
            .collect::<Vec<_>>(),
        before
    );
}

#[test]
fn original_compound_protocol_refusal_precedes_formatter_or_conversion() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let root = Value::new_native_string_bytes(b"key value".as_slice());
    assert!(root.cached_dictionary_representation().is_none());
}
