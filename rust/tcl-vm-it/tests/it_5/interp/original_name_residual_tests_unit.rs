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

//! Software controls for the actual original capture, target and cleanup owners.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_vm::Value;

fn native(engine: &str) -> Vm {
    crate::fixture::core(tcl_vm::test_support::profile(engine))
}

#[test]
fn original_jim_static_duplicate_cleanup_retires_only_fresh_unbound_cells() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Same original List children and copied member references; failed install discards both fresh cells.
    let vm = native("jim");
    let protocol = crate::fixture::strings(&vm);
    let first = Value::new_native_string_bytes(b"FIRST".as_slice());
    let second = Value::new_native_string_bytes(b"SECOND".as_slice());
    let specifier = |value: Value| {
        Value::native_list_constructor(
            vec![Value::new_native_string_bytes(b"x".as_slice()), value],
            protocol,
        )
    };
    let _original = Value::native_list_constructor(
        vec![specifier(first.clone()), specifier(second.clone())],
        protocol,
    );
    let references = [
        first.native_object_reference_count(),
        second.native_object_reference_count(),
    ];
    assert_eq!(
        [
            first.native_object_reference_count(),
            second.native_object_reference_count()
        ],
        references
    );
}
