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

use std::rc::Rc;

use super::recover_dictionary_children;
use tcl_engine_api::{EngineError, Value};

#[test]
fn native_callback_view_does_not_materialize_original_scalar_storage() {
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0);
    let original = tcl_vm::Value::from_native_scalar_cache(
        tcl_syntax::scalar_getter::NativeScalarCache::Number(tcl_syntax::number::Number::Double(
            1.5,
        )),
        None,
        dialect,
    )
    .unwrap();
    let carrier = super::from_vm_object_value(&original).unwrap();
    assert!(
        matches!(carrier,tcl_engine_api::Value::NativeScalar(tcl_engine_api::NativeScalarCache::Double(value)) if value.to_bits() == 1.5_f64.to_bits())
    );
    assert!(original.resident_string_bytes().is_none());
    let copied = super::to_vm_value(&carrier, dialect).unwrap();
    assert!(copied.resident_string_bytes().is_none());
    assert!(
        matches!(copied.native_scalar_cache(),Some(tcl_syntax::scalar_getter::NativeScalarCache::Number(tcl_syntax::number::Number::Double(value))) if value.to_bits() == 1.5_f64.to_bits())
    );
}

#[test]
fn checked_dictionary_import_materializes_original_keys_with_the_actual_issuer() {
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0);
    let protocol = dialect.native_string_protocol().unwrap();
    let key = tcl_vm::Value::from_native_byte_array(Rc::from(&b"\0\xff"[..]), dialect).unwrap();
    let identity = key.native_object_identity();
    let mut children = vec![key.clone(), tcl_vm::Value::string("member")];
    let dictionary = recover_dictionary_children(&mut children, 1, Some(4), protocol).unwrap();
    assert!(children.is_empty());
    assert_eq!(
        key.resident_string_bytes().unwrap().as_ref(),
        b"\xc0\x80\xc3\xbf"
    );
    let members = dictionary.cached_dictionary_representation().unwrap();
    assert_eq!(dictionary.cached_dictionary_bucket_count(), Some(4));
    assert_eq!(members[0].0.native_object_identity(), identity);
    assert_eq!(
        members[0].0.byte_array_representation().unwrap().as_ref(),
        b"\0\xff"
    );
}

#[test]
fn c84_long_carrier_retains_original_descriptor_and_refuses_foreign_release() {
    use tcl_engine_api::{NativeScalarCache, NativeStringStorageIdentity};
    let original = Value::NativeScalar(NativeScalarCache::Tcl84Long(17))
        .with_resident_string_storage(&b"17\0suffix"[..], NativeStringStorageIdentity::Allocated);
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_4);
    let native = super::to_vm_value(&original, dialect).unwrap();
    assert_eq!(
        native.native_scalar_cache(),
        Some(tcl_syntax::scalar_getter::NativeScalarCache::Tcl84Long(17))
    );
    let exported = super::from_vm_value(&native, dialect).unwrap();
    assert_eq!(exported.as_bytes(), original.as_bytes());
    let Value::Resident { value, storage, .. } = exported else {
        panic!("resident native long")
    };
    assert_eq!(storage, NativeStringStorageIdentity::Allocated);
    assert!(matches!(
        value.as_ref(),
        Value::NativeScalar(NativeScalarCache::Tcl84Long(17))
    ));
    let foreign = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0);
    assert!(super::to_vm_value(&original, foreign).is_err());
}

#[test]
fn binary_bridge_seals_actual_constructor_and_validates_recorded_resident_storage() {
    // Software contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    use tcl_engine_api::NativeStringStorageIdentity;
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    let binary = Value::byte_array(b"\xff\0A".as_slice());
    let original = super::to_vm_value(&binary, dialect).unwrap();
    let recipe = original.byte_array_origin().unwrap();
    assert_eq!(recipe.logical_provider(), None);
    assert_eq!(
        recipe.protocol(),
        tcl_syntax::native_string::NativeStringProtocol::C(tcl_dialect::TclVersion::V8_6)
    );
    assert!(original.resident_string_bytes().is_none());
    assert_eq!(
        original.byte_array_representation().unwrap().as_ref(),
        b"\xff\0A"
    );
    assert_eq!(
        original
            .native_string_bytes(recipe.protocol())
            .unwrap()
            .as_ref(),
        b"\xc3\xbf\xc0\x80A"
    );
    assert_eq!(original.byte_array_origin(), Some(recipe));
    let resident = binary.clone().with_resident_string_storage(
        b"RECORDED\0\xff".as_slice(),
        NativeStringStorageIdentity::Allocated,
    );
    let imported = super::to_vm_value(&resident, dialect).unwrap();
    assert_eq!(
        imported.resident_string_bytes().unwrap().as_ref(),
        b"RECORDED\0\xff"
    );
    assert_eq!(
        imported.byte_array_representation().unwrap().as_ref(),
        b"\xff\0A"
    );
    assert_eq!(imported.byte_array_origin().unwrap(), recipe);
    for bad in [
        NativeStringStorageIdentity::Unknown,
        NativeStringStorageIdentity::CanonicalEmpty,
    ] {
        let invalid = binary
            .clone()
            .with_resident_string_storage(b"NONEMPTY".as_slice(), bad);
        assert!(matches!(
            super::to_vm_value(&invalid, dialect),
            Err(EngineError::ExecutionRefusal(_))
        ));
    }
    let jim = tcl_native_model::InvocationDialect::of_profile(
        tcl_registry::model::ingress::resolve_environment("jim").analyser_profile(),
    );
    assert!(super::to_vm_value(&binary, jim).is_err());
    let authored =
        tcl_native_model::InvocationDialect::of_profile(tcl_dialect::DialectProfile::irules());
    assert!(super::to_vm_value(&binary, authored).is_err());
}
