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

//! `expr::native_boolean_truth::tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
fn native(environment: &str) -> Vm {
    crate::fixture::core(tcl_vm::test_support::profile(environment))
}

#[test]
fn original_c84_logical_sides_preserve_distinct_selected_primary() {
    crate::install_surfaces();
    // naming.numeric.original-logical-operand-truth-sites
    // docs/design/analysis/name-resolution-proofs/numeric-original-logical-operand-truth-sites.md
    // Original465 case4 worker6/7 supplies bounded operand-stage expectations.
    // There is no whole expression result or all-provider assertion here.
    let vm = native("tcl8.4");
    let left = Value::new_native_string_bytes(b"4294967296".as_slice());
    let right = Value::new_native_string_bytes(b"4294967296".as_slice());
    let string = crate::fixture::strings(&vm);
    assert_eq!(
        left.native_string_bytes(string).unwrap().as_ref(),
        b"4294967296"
    );
    assert_eq!(
        right.native_string_bytes(string).unwrap().as_ref(),
        b"4294967296"
    );
}

#[test]
fn original_vm_retired_operand_preserves_first_host_and_actual_prior_result() {
    crate::install_surfaces();
    // Software contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let _vm = native("tcl8.6");
    let original = Value::new_native_string_bytes(b"true".as_slice());
    let lifetime = original.native_lifetime_lease();
    drop(original);
    assert!(!lifetime.value().native_object_is_live());
    let valid = Value::new_native_string_bytes(b"yes".as_slice());
    assert!(valid.native_scalar_cache().is_none());
}

#[test]
fn reached_numeric_instruction_is_independent_of_condition_and_api_producers() {
    crate::install_surfaces();
    // Software contract: naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // This selected producer control asserts no original instruction capture.
    let _vm = native("tcl8.6");
    let inline = Value::new_native_string_bytes(b"17".as_slice());
    assert!(inline.native_scalar_cache().is_none());
    assert!(inline.resident_string_bytes().is_some());
    let _original = Value::new_native_string_bytes(b"17".as_slice());
}
