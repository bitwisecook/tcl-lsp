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

//! Original namespace Tail compiler and direct-worker counted-input controls.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_syntax::value::ValueOps;

#[test]
// Native proof: naming.namespace.original-counted-qualifiers-compiler-and-runtime
// docs/design/analysis/name-resolution-proofs/original-counted-qualifiers-compiler-and-runtime.md
fn original_compiled_index_preserves_counted_single_bytes_and_native_units() {
    // naming.namespace.original-counted-qualifiers-compiler-and-runtime
    // docs/design/analysis/name-resolution-proofs/original-counted-qualifiers-compiler-and-runtime.md
    let mut vm = crate::fixture::core(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let needle = Value::new_native_string_bytes(b"::".as_slice());
    let index = Value::new_native_string_bytes(b"0".as_slice());
    for bytes in [b"\xff".as_slice(), b"\0", b"\xed\xa0\x80", b"\xed\xa0\x81"] {
        let subject = Value::new_native_string_bytes(bytes);
        assert_eq!(
            tcl_cmd_core::string::compiled_find(
                &mut vm,
                &needle,
                &subject,
                tcl_dialect::TclVersion::V8_6,
                true
            )
            .unwrap(),
            -1
        );
        let result = tcl_cmd_core::string::compiled_index(
            &mut vm,
            &subject,
            &index,
            tcl_dialect::TclVersion::V8_6,
        )
        .unwrap();
        assert_ne!(
            result.native_object_identity(),
            subject.native_object_identity()
        );
        assert_eq!(vm.native_string_bytes(&result).unwrap().as_ref(), bytes);
        assert_eq!(vm.native_string_bytes(&subject).unwrap().as_ref(), bytes);
    }
    let unreached = Value::new_native_string_bytes(b"x".as_slice());
    assert!(
        tcl_cmd_core::string::compiled_index(
            &mut vm,
            &unreached,
            &index,
            tcl_dialect::TclVersion::V8_6
        )
        .is_err()
    );
    assert!(
        tcl_cmd_core::string::compiled_index(
            &mut vm,
            &unreached,
            &index,
            tcl_dialect::TclVersion::V9_0
        )
        .is_err()
    );
}

#[test]
fn original_compiled_tail_declines_foreign_policy_and_unreached_unicode_range() {
    crate::install_surfaces();
    // naming.namespace.original-counted-tail-compiler-and-runtime
    // docs/design/analysis/name-resolution-proofs/original-counted-tail-compiler-and-runtime.md
    let mut vm = crate::fixture::core(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let subject = Value::new_native_string_bytes(b"a::tail".as_slice());
    let separator = Value::new_native_string_bytes(b"::".as_slice());
    assert!(
        tcl_cmd_core::string::compiled_tail(
            &mut vm,
            &subject,
            &separator,
            tcl_dialect::TclVersion::V9_0
        )
        .is_err()
    );
    let first = Value::new_native_string_bytes(b"0".as_slice());
    let last = Value::new_native_string_bytes(b"end".as_slice());
    assert!(
        tcl_cmd_core::string::compiled_range(
            &mut vm,
            &subject,
            &first,
            &last,
            tcl_dialect::TclVersion::V8_6
        )
        .is_err()
    );
}

// Native proof: naming.namespace.original-counted-tail-compiler-and-runtime
// docs/design/analysis/name-resolution-proofs/original-counted-tail-compiler-and-runtime.md

#[test]
fn registered_string_index_reaches_original_storage_without_namespace_search() {
    use tcl_cmd_core::index::NativeIndexOps;
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(profile).unwrap();
        let version = profile.vm_runtime_version;
        let mut vm = crate::fixture::core(profile);
        for (input, expected) in [
            (b"abc".as_slice(), b"a".as_slice()),
            (b"\xff", b"\xff"),
            (b"\0", b"\0"),
            (b"\xc3\xa9", b"\xc3\xa9"),
        ] {
            let subject = Value::new_native_string_bytes(input);
            let index = Value::new_native_string_bytes(b"0".as_slice());
            let result = tcl_cmd_core::string::registered_index_instruction(
                &mut vm, &subject, &index, version,
            )
            .unwrap();
            assert_ne!(
                result.native_object_identity(),
                subject.native_object_identity()
            );
            assert_eq!(vm.native_string_bytes(&result).unwrap().as_ref(), expected);
        }
        let binary = Value::from_native_byte_array(
            std::rc::Rc::from(&b"\xff\0"[..]),
            tcl_native_model::InvocationDialect::of_profile(profile),
        )
        .unwrap();
        let index = Value::new_native_string_bytes(b"0".as_slice());
        let result =
            tcl_cmd_core::string::registered_index_instruction(&mut vm, &binary, &index, version)
                .unwrap();
        assert_eq!(vm.index_c_binary_bytes(&result).unwrap().as_ref(), b"\xff");
        let subject = Value::new_native_string_bytes(b"abc".as_slice());
        let out = Value::new_native_string_bytes(b"99".as_slice());
        let result =
            tcl_cmd_core::string::registered_index_instruction(&mut vm, &subject, &out, version)
                .unwrap();
        assert_eq!(vm.native_string_bytes(&result).unwrap().as_ref(), b"");
        let bad = Value::new_native_string_bytes(b"bad-index".as_slice());
        assert!(
            tcl_cmd_core::string::registered_index_instruction(&mut vm, &subject, &bad, version)
                .is_err()
        );
    }
}

#[test]
fn registered_string_index_keeps_aliased_getter_primary_and_foreign_release_refusal() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let subject = Value::new_native_string_bytes(b"abc".as_slice());
    let original = subject.native_object_snapshot();
    let index = Value::new_native_string_bytes(b"0".as_slice());
    assert!(
        tcl_cmd_core::string::registered_index_instruction(
            &mut vm,
            &subject,
            &index,
            tcl_dialect::TclVersion::V9_0
        )
        .is_err()
    );
    assert_eq!(subject.native_object_snapshot(), original);
}

#[test]
fn registered_string_index_keeps_c86_reached_surrogate_pair_instruction_behavior() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let source = b"\xed\xa0\xbd\xed\xb8\x80";
    let subject = Value::new_native_string_bytes(source.as_slice());
    for (index, expected) in [(b"0".as_slice(), source.as_slice()), (b"1", b"".as_slice())] {
        let index = Value::new_native_string_bytes(index);
        let result = tcl_cmd_core::string::registered_index_instruction(
            &mut vm,
            &subject,
            &index,
            tcl_dialect::TclVersion::V8_6,
        )
        .unwrap();
        assert_eq!(vm.native_string_bytes(&result).unwrap().as_ref(), expected);
    }
}
