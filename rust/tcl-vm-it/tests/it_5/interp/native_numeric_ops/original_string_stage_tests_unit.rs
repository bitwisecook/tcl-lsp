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

//! Software formatter callback boundaries, with actual original VM and Value owners.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_runtime_api::Code;

#[test]
fn original_math_classification_boolean_and_big_workers_preserve_selected_guest_purposes() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    let classification = vm
        .try_invoke_command("fpclassify", &[Value::string("NaN")])
        .unwrap();
    assert_eq!(classification.code, Code::Ok);
    assert_eq!(
        classification
            .result
            .resident_string_bytes()
            .unwrap()
            .as_ref(),
        b"nan"
    );
    let boolean = vm
        .try_invoke_command("::tcl::mathfunc::bool", &[Value::string("tru")])
        .unwrap();
    assert_eq!(boolean.code, Code::Ok);
    let absolute = vm
        .try_invoke_command(
            "::tcl::mathfunc::abs",
            &[Value::string("-18446744073709551617")],
        )
        .unwrap();
    assert_eq!(absolute.code, Code::Ok);
    assert_eq!(
        absolute.result.resident_string_bytes().unwrap().as_ref(),
        b"18446744073709551617"
    );
    let failed = vm
        .try_invoke_command("::tcl::mathfunc::double", &[Value::string("not_a_number")])
        .unwrap();
    assert_eq!(failed.code, Code::Error);
}

#[test]
fn original_binary_maxlen_retired_header_refuses_before_guest_line_length_and_data_conversion() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Genuine entered VM/header refusal; no arbitrary binary extension chronology.
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.6"));
    let count = Value::int(2);
    let held = count.native_lifetime_lease();
    drop(count);
    let data = Value::byte_array(b"abc".to_vec());
    let before = data.native_object_snapshot();
    let arguments = [
        Value::string("encode"),
        Value::string("base64"),
        Value::string("-maxlen"),
        held.value().native_lifetime_lease().into_value(),
        data.native_lifetime_lease().into_value(),
    ];
    let first = vm.try_invoke_command("binary", &arguments).unwrap_err();
    assert_eq!(data.native_object_snapshot(), before);
    assert!(held.value().resident_string_bytes().is_none());
    assert_eq!(
        first,
        tcl_runtime_api::NativeExecutionError::ValueAccessRefusal(
            tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable(
                "retired native object header"
            )
        )
    );
}

fn original_numeric_public_error(
    vm: &mut Vm,
    completion: tcl_runtime_api::Completion<Value>,
) -> (Rc<[u8]>, Rc<[u8]>) {
    assert_eq!(completion.code, Code::Error);
    let error = tcl_vm::TclError::from_completion(completion);
    (
        error.message_bytes().unwrap(),
        error.error_code_bytes_in(vm).unwrap().unwrap(),
    )
}

#[test]
fn original_open_channel_retains_the_actual_checked_path_for_jim_seek_error() {
    crate::install_surfaces();
    // naming.numeric.io-debug-public-conversion-and-side-effect-order
    // docs/design/analysis/name-resolution-proofs/numeric-io-debug-public-conversion-and-side-effect-order.md
    // Software channel integration with an actual owned file, not opaque I/O callbacks.
    let path = std::env::temp_dir().join(format!(
        "tcl-vm-original-open-seek-{}.txt",
        std::process::id()
    ));
    std::fs::write(&path, b"abcdef").unwrap();
    let written = path.to_str().unwrap();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("jim"));
    let opened = vm
        .try_invoke_command("open", &[Value::string(written)])
        .unwrap();
    assert_eq!(opened.code, Code::Ok);
    let id = opened.result.try_to_str().unwrap();
    let failed = vm
        .try_invoke_command("seek", &[Value::string(id.as_ref()), Value::int(-1)])
        .unwrap();
    let (message, code) = original_numeric_public_error(&mut vm, failed);
    let mut expected = written.as_bytes().to_vec();
    expected.extend_from_slice(b": Invalid argument");
    assert_eq!(message.as_ref(), expected.as_slice());
    assert_eq!(code.as_ref(), b"NONE");
    assert_eq!(
        vm.try_invoke_command("close", &[Value::string(id.as_ref())])
            .unwrap()
            .code,
        Code::Ok
    );
    std::fs::remove_file(&path).unwrap();
}
