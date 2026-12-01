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

//! `value_ops::raw_value_tests`, through the VM's public API.

use crate::prelude::*;

#[test]
fn selected_jim_byte_values_keep_native_units_list_objects_and_numeric_errors() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("jim"));
    let value = Value::from_string_bytes(vec![0xff, 0xed, 0xa0, 0x80]);
    assert_eq!(vm.native_char_len(&value), Ok(2));
    assert!(vm.try_as_str(&value).is_err());
    let list = Value::list(vec![value.clone()]);
    assert_eq!(
        vm.list_elements(&list).unwrap()[0].string_bytes(),
        value.string_bytes()
    );
    let source = Value::from_string_bytes(vec![b'{', 0xff]);
    assert_eq!(
        vm.list_elements(&source).unwrap()[0]
            .string_bytes()
            .as_ref(),
        &[0xff]
    );
    let dictionary = vm.new_dict(vec![(value.clone(), Value::int(1))]);
    assert_eq!(
        <Vm as ValueOps>::dict_pairs(&mut vm, &dictionary).unwrap()[0]
            .0
            .string_bytes(),
        value.string_bytes()
    );
}

#[test]
fn portable_error_adapter_separates_raw_guest_result_from_unicode_refusal() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let _error = tcl_cmd_core::CmdError::new_bytes(vec![0xff]);
    let value = Value::from_string_bytes(vec![0xff]);
    let error = tcl_cmd_core::CmdError::from(value.try_to_str().unwrap_err());
    let original = error
        .native_access_refusal()
        .expect("original Unicode refusal");
    assert_eq!(value.string_bytes().as_ref(), &[0xff]);
    let later_value = Value::from_string_bytes(vec![b'A', 0xff]);
    let later_error = tcl_cmd_core::CmdError::from(later_value.try_to_str().unwrap_err());
    assert_ne!(later_error.native_access_refusal(), Some(original));
    let _ = vm.refuse_host_command("later host callback refusal".into());
    assert_eq!(later_value.string_bytes().as_ref(), &[b'A', 0xff]);
}

#[test]
fn selected_jim_string_operations_match_original_native_byte_extents() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("jim"));
    // Pinned Jim084 observations: FF, ASCII A, surrogate D800, scalar é.
    let raw = vec![0xff, b'A', 0xed, 0xa0, 0x80, 0xc3, 0xa9];
    let value = Value::from_string_bytes(raw.clone());
    assert_eq!(
        tcl_cmd_core::string::index(
            &mut vm,
            &value,
            &Value::int(0),
            tcl_syntax::number::runtime_syntax()
        )
        .unwrap()
        .string_bytes()
        .as_ref(),
        &[0xff]
    );
    assert_eq!(
        tcl_cmd_core::string::index(
            &mut vm,
            &value,
            &Value::int(2),
            tcl_syntax::number::runtime_syntax()
        )
        .unwrap()
        .string_bytes()
        .as_ref(),
        &[0xed, 0xa0, 0x80]
    );
    assert_eq!(
        tcl_cmd_core::string::range(
            &mut vm,
            &value,
            &Value::int(1),
            &Value::string("end"),
            tcl_syntax::number::runtime_syntax()
        )
        .unwrap()
        .string_bytes()
        .as_ref(),
        &[b'A', 0xed, 0xa0, 0x80, 0xc3, 0xa9]
    );
    assert_eq!(
        tcl_cmd_core::string::reverse(&mut vm, &value)
            .unwrap()
            .string_bytes()
            .as_ref(),
        &[0xc3, 0xa9, 0xed, 0xa0, 0x80, b'A', 0xff]
    );
    assert_eq!(
        tcl_cmd_core::string::repeat(&mut vm, &value, &Value::int(2))
            .unwrap()
            .string_bytes()
            .as_ref(),
        raw.repeat(2)
    );
    assert_eq!(
        tcl_cmd_core::string::repeat(&mut vm, &value, &Value::string("1+1"))
            .unwrap()
            .string_bytes()
            .as_ref(),
        raw.repeat(2)
    );
    let error =
        tcl_cmd_core::string::repeat(&mut vm, &value, &Value::string("[set x 1]")).unwrap_err();
    assert_eq!(
        error.message_bytes(),
        b"expected integer expression but got \"[set x 1]\""
    );
    assert!(error.native_access_refusal().is_none());
    let error =
        tcl_cmd_core::string::repeat(&mut vm, &value, &Value::from_string_bytes(vec![0xff]))
            .unwrap_err();
    let mut expected = b"expected integer expression but got \"".to_vec();
    expected.extend_from_slice(&[0xff, b'"']);
    assert_eq!(error.message_bytes(), expected);
    assert!(error.native_access_refusal().is_none());
    assert_eq!(value.string_bytes().as_ref(), raw);

    let unicode = Value::string("ÿ");
    assert_eq!(vm.native_char_len(&unicode), Ok(1));
    assert_ne!(unicode.string_bytes().as_ref(), &[0xff]);
}

#[test]
fn jim_range_retains_native_seek_and_cached_count_until_conversion() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("jim"));
    let source = Value::from_string_bytes(vec![0xc3, b'A', 0xc3, 0xa9]);
    assert_eq!(vm.native_char_len(&source), Ok(3));
    assert_eq!(
        tcl_cmd_core::string::index(
            &mut vm,
            &source,
            &Value::int(1),
            tcl_syntax::number::runtime_syntax()
        )
        .unwrap()
        .string_bytes()
        .as_ref(),
        &[0xc3, 0xa9],
    );
    assert_eq!(
        tcl_cmd_core::string::index(
            &mut vm,
            &source,
            &Value::int(2),
            tcl_syntax::number::runtime_syntax()
        )
        .unwrap()
        .string_bytes()
        .as_ref(),
        &[0],
    );
    let range = tcl_cmd_core::string::range(
        &mut vm,
        &source,
        &Value::int(0),
        &Value::int(1),
        tcl_syntax::number::runtime_syntax(),
    )
    .unwrap();
    assert_eq!(range.string_bytes(), source.string_bytes());
    assert_eq!(vm.native_char_len(&range), Ok(2));
    let reconstruction = Value::from_string_bytes(range.string_bytes());
    assert_eq!(vm.native_char_len(&reconstruction), Ok(3));
    assert_eq!(vm.list_elements(&range).unwrap().len(), 1);
    assert_eq!(vm.native_char_len(&range), Ok(3));
    let suffix = tcl_cmd_core::string::range(
        &mut vm,
        &source,
        &Value::int(1),
        &Value::string("end"),
        tcl_syntax::number::runtime_syntax(),
    )
    .unwrap();
    assert_eq!(suffix.string_bytes().as_ref(), &[0xc3, 0xa9, 0]);
    assert_eq!(vm.native_char_len(&suffix), Ok(2));

    let unowned = Value::from_string_bytes(vec![0xe0, 0xe0, 0xe0, 0xc3, 0xa9]);
    assert_eq!(
        tcl_cmd_core::string::index(
            &mut vm,
            &unowned,
            &Value::int(2),
            tcl_syntax::number::runtime_syntax()
        )
        .unwrap()
        .string_bytes()
        .as_ref(),
        &[0]
    );
    let error = tcl_cmd_core::string::index(
        &mut vm,
        &unowned,
        &Value::int(3),
        tcl_syntax::number::runtime_syntax(),
    )
    .unwrap_err();
    let original = error
        .native_access_refusal()
        .expect("original string-access refusal");
    assert!(matches!(
        original,
        tcl_syntax::raw_string::NativeValueAccessRefusal::StringAccess(_)
    ));
}
