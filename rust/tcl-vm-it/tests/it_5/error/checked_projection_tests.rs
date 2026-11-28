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
//! A guest error's message and code read back through `TclError`'s checked projections.

use crate::prelude::*;
use tcl_runtime_api::NativeExecutionError;
use tcl_syntax::raw_string::{NativeValueAccessRefusal, UnicodeAccessError};
use tcl_vm::{TclError, TclHostFailure};
fn native() -> Vm {
    crate::fixture::core(tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile())
}
#[test]
fn borrowed_projection_refuses_conversion_and_actual_context_reads_original_values() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Software getter/transport control, not a new original-provider receipt.
    let mut vm = native();
    let result = Value::int(7);
    let code = Value::int(17);
    let error = TclError::from_completion(Completion::new_error_metadata(
        Code::Error,
        result.clone(),
        Value::list(vec![Value::string("-errorcode"), code.clone()]),
    ));
    assert!(matches!(
        error.message_bytes(),
        Err(TclHostFailure::ValueAccess(
            NativeValueAccessRefusal::CommandProtocolUnavailable("borrowed guest message")
        ))
    ));
    assert!(matches!(
        error.error_code_bytes(),
        Err(TclHostFailure::ValueAccess(
            NativeValueAccessRefusal::CommandProtocolUnavailable("borrowed error-code bytes")
        ))
    ));
    assert!(result.resident_string_bytes().is_none());
    assert!(code.resident_string_bytes().is_none());
    assert_eq!(error.message_bytes_in(&mut vm).unwrap().as_ref(), b"7");
    assert_eq!(
        error
            .error_code_bytes_in(&mut vm)
            .unwrap()
            .unwrap()
            .as_ref(),
        b"17"
    );
    assert_eq!(
        error.guest_completion().unwrap().result.string_bytes(),
        result.string_bytes()
    );
}
#[test]
fn checked_guest_projection_preserves_first_host_cause_without_materialising() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut vm = native();
    let cause = NativeValueAccessRefusal::ExpressionEngineUnavailable;
    vm.refuse_tcl_host_failure(TclHostFailure::ValueAccess(cause));
    let original = Value::int(42);
    let error = TclError::from_completion(Completion::new(
        Code::Error,
        original.clone(),
        Value::empty(),
    ));
    assert!(
        matches!(error.message_bytes_in(&mut vm), Err(TclError::Host(TclHostFailure::Execution(NativeExecutionError::ValueAccessRefusal(retained)))) if retained == cause)
    );
    assert!(original.resident_string_bytes().is_none());
    assert!(
        matches!(error.message_unicode_in(&mut vm), Err(TclError::Host(TclHostFailure::Execution(NativeExecutionError::ValueAccessRefusal(retained)))) if retained == cause)
    );
    assert!(original.resident_string_bytes().is_none());
}

#[test]
fn original_completion_unicode_keeps_counted_nul_and_refuses_non_utf8() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Actual getter and host display controls, independent of Native source admission.
    for code in [Code::Ok, Code::Error] {
        let mut vm = native();
        let original = Value::from_string_bytes(b"DISPLAY\0TAIL".as_slice());
        let completion =
            TclError::from_completion(Completion::new(code, original.clone(), Value::empty()));
        assert_eq!(
            completion.message_unicode_in(&mut vm).unwrap().as_ref(),
            "DISPLAY\0TAIL"
        );
        assert_eq!(
            completion.guest_completion().unwrap().result.string_bytes(),
            original.string_bytes()
        );

        let original = Value::from_string_bytes(b"DISPLAY\xffTAIL".as_slice());
        let completion =
            TclError::from_completion(Completion::new(code, original.clone(), Value::empty()));
        let expected = NativeValueAccessRefusal::from(UnicodeAccessError {
            valid_up_to: 7,
            error_len: Some(1),
        });
        assert!(
            matches!(completion.message_unicode_in(&mut vm), Err(TclError::Host(TclHostFailure::Execution(NativeExecutionError::ValueAccessRefusal(cause)))) if cause == expected)
        );
        assert_eq!(
            original.resident_string_bytes().unwrap().as_ref(),
            b"DISPLAY\xffTAIL"
        );
        assert_eq!(
            completion.guest_completion().unwrap().result.string_bytes(),
            original.string_bytes()
        );
        assert!(
            matches!(completion.message_unicode_in(&mut vm), Err(TclError::Host(TclHostFailure::Execution(NativeExecutionError::ValueAccessRefusal(cause)))) if cause == expected)
        );
    }
}
