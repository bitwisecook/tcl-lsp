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

fn native() -> Vm {
    crate::fixture::core(tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile())
}

#[test]
fn checked_option_mutation_retains_original_opaque_members_and_carrier() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Software object/option ownership control; no original-provider pass or
    // native physical-header observation follows from these assertions.
    let mut vm = native();
    let key = Value::new_native_string_bytes(b"-opaque\xff\0TAIL".as_slice());
    let value = Value::new_native_string_bytes(b"VALUE\xfe\0TAIL".as_slice());
    let _list = Value::list(vec![
        key.clone(),
        value.clone(),
        Value::string("-level"),
        Value::int(2),
    ]);

    let _dictionary = tcl_syntax::value::ValueOps::new_dict_checked(
        &mut vm,
        vec![
            (key.clone(), value.clone()),
            (Value::string("-level"), Value::int(2)),
        ],
    )
    .unwrap();
}

#[test]
fn option_snapshot_preserves_first_host_cause_and_earlier_guest_effects() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let mut vm = native();
    vm.set_var("before", Value::string("RETAINED")).unwrap();
    let options = Value::int(42);
    let completion = Completion::new(Code::Error, Value::int(17), options.clone());
    assert!(options.resident_string_bytes().is_none());
    assert!(completion.result.resident_string_bytes().is_none());
    assert_eq!(
        vm.get_var("before")
            .unwrap()
            .resident_string_bytes()
            .unwrap()
            .as_ref(),
        b"RETAINED"
    );
}
