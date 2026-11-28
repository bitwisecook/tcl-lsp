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

//! `value_ops::native_jim_index::parsed_empty_duplicate_control`, through the VM's public value and command operations.

use crate::prelude::*;
#[test]
fn omitted_zero_count_without_in_place_uses_original_duplicate_constructor() {
    crate::install_surfaces();
    // naming.string.original-binary-replacement-direct-helper-sharing
    // docs/design/analysis/name-resolution-proofs/string-original-binary-replacement-direct-helper-sharing.md
    // The pinned helper source includes this early duplicate branch. This
    // direct software constructor control is not one of the16 native rows.
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    let subject = Value::new_native_string_bytes(b"a\0b".as_slice());
    let duplicate =
        tcl_cmd_core::string::replace_c_parsed_range(&mut vm, &subject, 1, 0, None, false).unwrap();
    assert_ne!(
        duplicate.native_object_identity(),
        subject.native_object_identity()
    );
    assert_eq!(subject.native_object_reference_count(), 1);
    assert_eq!(duplicate.resident_string_bytes().unwrap().as_ref(), b"a\0b");
}
