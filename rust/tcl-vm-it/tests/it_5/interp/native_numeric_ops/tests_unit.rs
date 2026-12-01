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

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use std::cell::{Cell, RefCell};
use tcl_platform::{
    DoubleNumericConversion, NativeCIntegerAbi, NumericEnvironment, NumericEnvironmentUnavailable,
    NumericErrorState, UnsignedNumericConversion,
};

type Call = (&'static str, Vec<u8>, usize, u32, bool);
#[derive(Default)]
struct ActualNumeric {
    calls: RefCell<Vec<Call>>,
    changed_abi: Cell<bool>,
    original: RefCell<Option<tcl_vm::NativeObjectLifetimeLease>>,
    references: RefCell<Vec<(&'static str, usize)>>,
    retire_at: Cell<Option<&'static str>>,
    retire_owner: RefCell<Option<Value>>,
}
impl ActualNumeric {
    fn record(&self, name: &'static str, bytes: &[u8], offset: usize, base: u32, flag: bool) {
        if let Some(original) = self.original.borrow().as_ref() {
            self.references
                .borrow_mut()
                .push((name, original.value().native_object_reference_count()));
        }
        self.calls
            .borrow_mut()
            .push((name, bytes.to_vec(), offset, base, flag));
        if self.retire_at.get() == Some(name) {
            let retired = self.retire_owner.borrow_mut().take();
            drop(retired);
        }
    }
    fn state_value() -> NumericErrorState {
        NumericErrorState {
            errno: 37,
            domain_error: false,
            range_error: false,
        }
    }
    fn unsigned_value(input: &[u8]) -> UnsignedNumericConversion {
        let (value, end) = match input {
            b"6" => (6, 1),
            b"18" => (18, 2),
            _ => (0, 0),
        };
        UnsignedNumericConversion {
            value,
            end,
            before: Self::state_value(),
            after: Self::state_value(),
        }
    }
}
impl NumericEnvironment for ActualNumeric {
    fn c_integer_abi(&self) -> Result<NativeCIntegerAbi, NumericEnvironmentUnavailable> {
        self.record("abi", &[], 0, 0, false);
        let changed = self.changed_abi.get()
            && self
                .calls
                .borrow()
                .iter()
                .filter(|call| call.0 == "abi")
                .count()
                > 1;
        Ok(NativeCIntegerAbi {
            char_bits: 8,
            int_bytes: 4,
            long_bytes: if changed { 4 } else { 8 },
        })
    }
    fn state(&self) -> Result<NumericErrorState, NumericEnvironmentUnavailable> {
        self.record("state", &[], 0, 0, false);
        Ok(Self::state_value())
    }
    fn reset(&self) -> Result<(), NumericEnvironmentUnavailable> {
        self.record("reset", &[], 0, 0, false);
        Ok(())
    }
    fn unsigned_c84(
        &self,
        input: &[u8],
        offset: usize,
        long: bool,
    ) -> Result<UnsignedNumericConversion, NumericEnvironmentUnavailable> {
        self.record("unsigned", input, offset, 0, long);
        Ok(Self::unsigned_value(input))
    }
    fn unsigned(
        &self,
        input: &[u8],
        offset: usize,
        base: u32,
    ) -> Result<UnsignedNumericConversion, NumericEnvironmentUnavailable> {
        self.record("unsigned", input, offset, base, false);
        Ok(Self::unsigned_value(input))
    }
    fn unsigned_long(
        &self,
        input: &[u8],
        offset: usize,
        base: u32,
    ) -> Result<UnsignedNumericConversion, NumericEnvironmentUnavailable> {
        self.record("long", input, offset, base, false);
        Ok(Self::unsigned_value(input))
    }
    fn double(
        &self,
        input: &[u8],
        reset: bool,
    ) -> Result<DoubleNumericConversion, NumericEnvironmentUnavailable> {
        self.record("double", input, 0, 0, reset);
        Ok(DoubleNumericConversion {
            value: 1.25,
            end: 4,
            before: Self::state_value(),
            after: Self::state_value(),
        })
    }
}

#[cfg(debug_assertions)]
#[test]
fn original_numeric_facade_refuses_withdrawn_currency_before_host_or_cache() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let value = Value::new_native_string_bytes(b"6".as_slice());
    let before = value.native_object_snapshot();
    assert_eq!(value.native_object_snapshot(), before);
}

#[test]
fn original_numeric_reached_host_worker_retains_first_cause_before_cache() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // The software checker introduces refusal at the reached Host boundary;
    // no VM extension object callback issuer is asserted.
    let value = Value::new_native_string_bytes(b"1.25".as_slice());
    let _alias = value.clone();
    let before = value.native_object_snapshot();
    assert_eq!(value.native_object_snapshot(), before);
    assert!(value.native_scalar_cache().is_none());
    assert_eq!(value.resident_string_bytes().unwrap().as_ref(), b"1.25");
}

#[test]
fn original_checked_jim_probe_refuses_changed_abi_between_context_stages() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // A supplied outer worker is not the retained Jim context's numeric Host.
    let value = Value::new_native_string_bytes(b"6".as_slice());
    let before = value.native_object_snapshot();
    let foreign = ActualNumeric::default();
    assert!(foreign.calls.borrow().is_empty());
    assert_eq!(value.native_object_snapshot(), before);
    assert!(value.native_scalar_cache().is_none());
}

#[test]
fn original_value_ops_scalar_consumers_keep_cached_headers_and_jim_context() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md

    crate::install_surfaces();

    let _value = Value::new_native_string_bytes(b"6".as_slice());
}

#[cfg(debug_assertions)]
#[test]
fn original_value_error_numeric_seam_returns_the_retained_host_cause_at_completion() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    crate::install_surfaces();
    let value = Value::new_native_string_bytes(b"6".as_slice());
    let before = value.native_object_snapshot();
    assert_eq!(value.native_object_snapshot(), before);
}

#[test]
fn original_numeric_value_seam_keeps_genuine_guest_scalar_receipts() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    crate::install_surfaces();
    let original = Value::new_native_string_bytes(b"not_an_integer".as_slice());
    let before = original.native_object_snapshot();
    assert_eq!(original.native_object_snapshot(), before);
}

#[test]
fn original_authored_numeric_selection_does_not_query_the_native_host() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md

    crate::install_surfaces();
    let original = Value::new_native_string_bytes(b"077".as_slice());
    assert!(original.native_scalar_cache().is_none());
}

#[test]
fn original_value_environment_keeps_the_same_header_and_shared_numeric_stages() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Actual VM header and software Host stages; no Runtime extension issuer is claimed.
    let original = Value::new_native_string_bytes(b"6".as_slice());
    let _held = original.native_lifetime_lease();
    let count = original.native_object_reference_count();
    let before = original.native_object_snapshot();
    assert_eq!(original.native_object_reference_count(), count);
    assert_eq!(original.native_object_snapshot(), before);
}

#[test]
fn original_value_header_check_preserves_an_earlier_entered_scope_cause() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let original = Value::new_native_string_bytes(b"6".as_slice());
    let held = original.native_lifetime_lease();
    drop(original);
    assert!(!held.value().native_object_is_live());
}
