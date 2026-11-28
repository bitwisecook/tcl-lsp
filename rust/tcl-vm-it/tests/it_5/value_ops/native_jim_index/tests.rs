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

//! `value_ops::native_jim_index::tests`, through the VM's public value and command operations.

use crate::prelude::*;
fn actual() -> Vm {
    crate::fixture::core(tcl_vm::test_support::profile("jim"))
}

#[test]
fn original_jim_container_indices_reuse_the_original_safe_expression_primary() {
    crate::install_surfaces();
    // naming.jim.original-index-conversion-and-result-object
    // docs/design/analysis/name-resolution-proofs/jim-original-index-conversion-and-result-object.md
    // Same original 17-case operands; this tests command integration, not a
    // new native command-order observation or an invented C Index protocol.
    let mut vm = actual();
    let index = Value::new_native_string_bytes(b"2*3".as_slice());
    assert_eq!(
        tcl_cmd_core::index::resolve_value(&mut vm, &index, 10).unwrap(),
        6
    );
    assert_eq!(index.native_object_reference_count(), 1);
    let relative = Value::new_native_string_bytes(b"end-2\0tail".as_slice());
    assert_eq!(
        tcl_cmd_core::index::resolve_value(&mut vm, &relative, 10).unwrap(),
        7
    );
    assert_eq!(
        tcl_cmd_core::index::resolve_value(&mut vm, &relative, 4).unwrap(),
        1
    );
    assert_eq!(
        relative.resident_string_bytes().unwrap().as_ref(),
        b"end-2\0tail"
    );
    assert_eq!(relative.native_object_reference_count(), 1);
}

#[test]
fn original_jim_list_and_string_consumers_publish_the_reached_safe_expression_result() {
    crate::install_surfaces();
    // naming.jim.original-index-conversion-and-result-object
    // docs/design/analysis/name-resolution-proofs/jim-original-index-conversion-and-result-object.md
    // Integration control: the original GetWideExpr result publication is
    // independently observable before the command adapter publishes its result.
    let mut vm = actual();
    let list = Value::new_native_string_bytes(b"a b c d e f g".as_slice());
    let first = Value::new_native_string_bytes(b"2*3".as_slice());
    let end_index = Value::new_native_string_bytes(b"end".as_slice());
    let result = tcl_cmd_core::list::lrange(&mut vm, &list, &first, &end_index).unwrap();
    assert_eq!(result.string_bytes().as_ref(), b"g");
    let source = Value::new_native_string_bytes(b"abcdefg".as_slice());
    assert_eq!(
        tcl_cmd_core::string::index(
            &mut vm,
            &source,
            &first,
            tcl_syntax::number::NumberSyntax::Tcl90
        )
        .unwrap()
        .string_bytes()
        .as_ref(),
        b"g"
    );
    assert_eq!(first.native_object_reference_count(), 1);
}
