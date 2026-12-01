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

//! Actual Jim tuple consumer owners; software lifetime controls are independent of Native chronology.

use crate::Value;

#[test]
fn original_dictionary_cursor_borrows_members_without_native_holds_and_detects_changed_epoch() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let root = Value::from_native_dictionary_cache(vec![(
        Value::new_native_string_bytes(b"KEY".as_slice()),
        Value::new_native_string_bytes(b"BEFORE".as_slice()),
    )]);
    let cursor = root.original_dictionary_cursor().unwrap();
    let (key, value) = cursor.member(&root, 0).unwrap().unwrap();
    assert_eq!(root.native_object_reference_count(), 1);
    assert_eq!(key.value().native_object_reference_count(), 1);
    assert_eq!(value.value().native_object_reference_count(), 1);
    assert_eq!(
        key.value().resident_string_bytes().unwrap().as_ref(),
        b"KEY"
    );
    assert_eq!(
        value.value().resident_string_bytes().unwrap().as_ref(),
        b"BEFORE"
    );
    assert!(cursor.member(&root, 1).unwrap().is_none());
    let updated = root
        .native_dictionary_set_member(
            Value::new_native_string_bytes(b"KEY".as_slice()),
            Value::new_native_string_bytes(b"AFTER".as_slice()),
            tcl_syntax::native_string::NativeStringProtocol::Jim084,
        )
        .unwrap();
    assert!(updated.is_same_object(&root));
    drop(updated);
    assert_eq!(root.native_object_reference_count(), 1);
    assert_eq!(
        cursor.check(&root).unwrap_err(),
        tcl_syntax::value::ValueError::CommandProtocolUnavailable(
            "original Dictionary lookup table"
        )
    );
    assert!(!value.value().native_object_is_live());
    assert_eq!(value.value().native_object_reference_count(), 0);
    let current = root.original_dictionary_cursor().unwrap();
    let (_, now) = current.member(&root, 0).unwrap().unwrap();
    assert_eq!(
        now.value().resident_string_bytes().unwrap().as_ref(),
        b"AFTER"
    );
    assert_eq!(now.value().native_object_reference_count(), 1);
    let original_root = root.native_lifetime_lease();
    drop(root);
    assert_eq!(
        current.check(original_root.value()).unwrap_err(),
        tcl_syntax::value::ValueError::CommandProtocolUnavailable("retired native object header")
    );
    assert!(!key.value().native_object_is_live());
    assert!(!now.value().native_object_is_live());
}
