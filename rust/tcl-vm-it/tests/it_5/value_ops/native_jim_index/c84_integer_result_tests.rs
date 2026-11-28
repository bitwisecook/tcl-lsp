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

//! Actual Index result construction borrows the already entered original operation.
use crate::prelude::*;
use tcl_syntax::{scalar_getter::NativeScalarCache, value::ValueOps};
fn actual() -> Vm {
    crate::fixture::core(tcl_vm::test_support::profile("tcl8.4"))
}
#[test]
fn original_c84_search_long_results_preserve_wide_operands_and_true_list_member_roles() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Native descriptor facts and software receiver counts are independent observations.
    // A genuine Wide42 operand fits C84 search Int; the recorded Wide4294967296
    // IntWidthOverflow remains its independent unchanged primitive outcome.
    let mut vm = actual();
    let ingress = vm.capture_original_scalar_ingress().unwrap();
    let operand = vm
        .import_original_native_scalar(
            &ingress,
            &tcl_core_types::NativeScalarCache::Tcl84Wide(42),
            None,
        )
        .unwrap();
    vm.finish_original_scalar_ingress(ingress).unwrap();
    let list = ValueOps::new_list(&mut vm, vec![operand.clone()]);
    let exact = Value::new_native_string_bytes(b"-exact".as_slice());
    let integer = Value::new_native_string_bytes(b"-integer".as_slice());
    let args = [&exact, &integer, &list, &operand].map(|v| v.native_lifetime_lease().into_value());
    let searched = crate::fixture::call(&mut vm, "lsearch", &args).result;
    assert_eq!(
        searched.native_scalar_cache(),
        Some(NativeScalarCache::Tcl84Long(0))
    );
    assert!(searched.resident_string_bytes().is_none());
    assert_eq!(searched.native_object_reference_count(), 1);
    assert!(operand.resident_string_bytes().is_none());
    assert_eq!(operand.native_object_reference_count(), 2);
    let all = Value::new_native_string_bytes(b"-all".as_slice());
    let args =
        [&all, &exact, &integer, &list, &operand].map(|v| v.native_lifetime_lease().into_value());
    let searched = crate::fixture::call(&mut vm, "lsearch", &args).result;
    let members = searched
        .native_object_list_elements(crate::fixture::strings(&vm))
        .unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(
        members[0].native_scalar_cache(),
        Some(NativeScalarCache::Tcl84Long(0))
    );
    assert!(members[0].resident_string_bytes().is_none());
    assert_eq!(members[0].native_object_reference_count(), 1);
}
