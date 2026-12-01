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

//! Fixed original-object observations from actual C Tcl and pinned Jim.

#[allow(unused_imports)]
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

use tcl_vm::Value;

#[test]
fn native_cache_carriers_preserve_original_aliases_and_owned_table_lifetime() {
    struct Table(std::cell::RefCell<std::rc::Rc<[u8]>>);
    impl tcl_core_types::NativeIndexTable for Table {
        fn identity(&self) -> usize {
            std::ptr::from_ref(self) as usize
        }
        fn word(
            &self,
            index: usize,
            stride: usize,
        ) -> Result<std::rc::Rc<[u8]>, tcl_core_types::NativeIndexUnavailable> {
            if index == 1 && stride == 8 {
                Ok(self.0.borrow().clone())
            } else {
                Err(tcl_core_types::NativeIndexUnavailable)
            }
        }
    }
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_dialect_profile(
        tcl_registry::model::ingress::resolve_environment("tcl9.0").unit_profile(),
    );
    let dialect = vm.native_scalar_carrier_dialect();
    let table = std::rc::Rc::new(Table(std::cell::RefCell::new(std::rc::Rc::from(
        &[0, 0xc0, 0x80, 0xff][..],
    ))));
    let cache = tcl_core_types::NativeIndexCache::new(table.clone(), 8, 1);
    let index = Value::from_native_index_cache(cache, tcl_dialect::TclVersion::V9_0, dialect, None)
        .unwrap();
    let original = Value::new_native_string_bytes(&b"old"[..]);
    let alias = original.clone();
    original
        .adopt_native_object_representation(&index, dialect)
        .unwrap();
    assert_eq!(alias.native_index_cache().unwrap().0.index(), 1);
    *table.0.borrow_mut() = std::rc::Rc::from(&[0xff, 0, 0xc0, 0x80][..]);
    drop(table);
    assert_eq!(
        &*alias
            .native_string_bytes(dialect.native_string_protocol().unwrap())
            .unwrap(),
        &[0xff, 0, 0xc0, 0x80]
    );
    assert_eq!(
        original.native_object_identity(),
        alias.native_object_identity()
    );
    let jim = crate::fixture::core(
        tcl_registry::model::ingress::resolve_environment("jim").unit_profile(),
    );
    assert!(
        original
            .adopt_native_object_representation(&index, jim.native_scalar_carrier_dialect())
            .is_err()
    );
}

#[test]
fn authenticated_string_mutation_retains_only_the_preserved_allocation() {
    use tcl_core_types::ResidentStringMutation as Mutation;
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_dialect_profile(
        tcl_registry::model::ingress::resolve_environment("tcl9.0").unit_profile(),
    );
    let dialect = vm.native_scalar_carrier_dialect();
    let original = Value::new_native_string_bytes(&[b'1', 0, 0xc0, 0x80, 0xff][..]);
    let old_bytes = original.resident_string_bytes().unwrap();
    let donor = Value::int(1).with_resident_string_bytes(old_bytes.as_ref().into());
    // Imported storage is unknown, so use an imported original with the same receipt.
    let original = original.with_resident_string_bytes(old_bytes.clone());
    let alias = original.clone();
    original
        .adopt_native_object_representation_with_string_mutation(
            &donor,
            dialect,
            Mutation::Preserve,
        )
        .unwrap();
    assert!(std::rc::Rc::ptr_eq(
        &old_bytes,
        &alias.resident_string_bytes().unwrap()
    ));
    assert_eq!(alias.native_scalar_cache(), donor.native_scalar_cache());
    let equal_replacement = Value::int(2).with_resident_string_bytes(old_bytes.as_ref().into());
    let replacement_bytes = equal_replacement.resident_string_bytes().unwrap();
    assert!(!std::rc::Rc::ptr_eq(&old_bytes, &replacement_bytes));
    original
        .adopt_native_object_representation_with_string_mutation(
            &equal_replacement,
            dialect,
            Mutation::Replace,
        )
        .unwrap();
    assert!(std::rc::Rc::ptr_eq(
        &replacement_bytes,
        &alias.resident_string_bytes().unwrap()
    ));
    let invalid = Value::new_native_string_bytes(&b"different"[..]);
    let prior_cache = original.native_scalar_cache();
    assert!(
        original
            .adopt_native_object_representation_with_string_mutation(
                &invalid,
                dialect,
                Mutation::Preserve,
            )
            .is_err()
    );
    assert_eq!(original.native_scalar_cache(), prior_cache);
    assert!(std::rc::Rc::ptr_eq(
        &replacement_bytes,
        &alias.resident_string_bytes().unwrap()
    ));
    assert!(
        original
            .adopt_native_object_representation_with_string_mutation(
                &equal_replacement,
                dialect,
                Mutation::Discard,
            )
            .is_err()
    );
    original
        .adopt_native_object_representation_with_string_mutation(
            &Value::int(3),
            dialect,
            Mutation::Discard,
        )
        .unwrap();
    assert!(alias.resident_string_bytes().is_none());
}
