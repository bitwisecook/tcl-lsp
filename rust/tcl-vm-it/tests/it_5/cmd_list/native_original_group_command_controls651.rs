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
//! Grouped and `-command` `lsort` against the tclsh 8.4–9.1 and jimsh
//! captures: return code, result bytes, the residency of the keys and of the
//! comparator's returned object, and the error options a direct call carries.

use crate::prelude::*;
use std::cell::{Cell, RefCell};

include!(
    "../../../../../runtime/rust/tests/data/native_original_list_group_command651/software_controls.rs"
);
// The captures' object-type categories name the VM's private object types,
// which no public entry reports.
const _: fn(&str) -> &str = category;

thread_local! {
    static RETURNED: RefCell<Option<Value>> = const { RefCell::new(None) };
    static CALLBACK_ERROR: Cell<bool> = const { Cell::new(false) };
}

fn make(input: (&str, &str)) -> Option<Value> {
    match input.0 {
        "absent" => None,
        "counted-string" => Some(Value::new_native_string_bytes(unhex(input.1))),
        "typed-wide" => Some(Value::int(input.1.parse().unwrap())),
        "typed-double" => Some(Value::double(if input.1 == "NaN" {
            f64::NAN
        } else {
            input.1.parse().unwrap()
        })),
        _ => unreachable!(),
    }
}

fn argument(value: &Value) -> Value {
    value.native_lifetime_lease().into_value()
}

fn word(input: &[u8]) -> Value {
    Value::new_native_string_bytes(input).into_native_reference()
}

fn callback(vm: &mut Vm, arguments: &[Value]) -> Completion<Value> {
    assert_eq!(arguments.len(), 2);
    // Both callback arguments are read before the comparator answers.
    for argument in arguments {
        crate::fixture::bytes(vm, argument);
    }
    RETURNED.with(|returned| {
        Completion::new(
            if CALLBACK_ERROR.get() {
                Code::Error
            } else {
                Code::Ok
            },
            returned.borrow().as_ref().unwrap().clone(),
            Value::empty(),
        )
    })
}

#[test]
fn grouped_sort_and_original_comparator_result_public_predicates_match_native651() {
    // naming.list.original-grouped-stride-and-command-result-getters
    // docs/design/analysis/name-resolution-proofs/list-original-grouped-stride-and-command-result-getters.md
    // The return code and result bytes of each captured row, the string
    // residency of the keys a successful sort read and of the comparator's
    // returned object. Jim case12 has no provider output.
    crate::install_surfaces();
    assert_eq!(ROWS.len(), 179);
    for row in ROWS {
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile(row.dialect));
        let protocol = crate::fixture::strings(&vm);
        let originals = row.input.map(make);
        let members = originals[..row.count]
            .iter()
            .flatten()
            .map(argument)
            .collect();
        let container = Value::native_list_constructor(members, protocol).into_native_reference();
        let returned = make(row.returned).map(Value::into_native_reference);
        RETURNED.set(returned.as_ref().map(argument));
        CALLBACK_ERROR.set(row.error);
        vm.register("r2286cmp", callback);
        let command_member = Value::new_native_string_bytes(b"r2286cmp".as_slice());
        let prefix = Value::native_list_constructor(vec![argument(&command_member)], protocol)
            .into_native_reference();
        let mode = word(if row.command {
            b"-command"
        } else if row.real == "real" {
            b"-real"
        } else if row.real == "ascii" {
            b"-ascii"
        } else {
            b"-integer"
        });
        let stride = word(b"-stride");
        let two = word(b"2");
        let index = word(b"-index");
        let path = row.index.map(|path| word(path.as_bytes()));
        let unique = word(b"-unique");
        let mut arguments = vec![argument(&mode)];
        if row.command {
            arguments.push(argument(&prefix));
        }
        if row.stride {
            arguments.extend([argument(&stride), argument(&two)]);
        }
        if let Some(path) = &path {
            arguments.extend([argument(&index), argument(path)]);
        }
        if row.unique {
            arguments.push(argument(&unique));
        }
        arguments.push(argument(&container));
        let completion = crate::fixture::call(&mut vm, "lsort", &arguments);
        let label = format!("{}:{}:{}", row.dialect, row.case, row.stream_sha256);
        assert_eq!(
            completion.code,
            if row.code == 0 { Code::Ok } else { Code::Error },
            "{label}"
        );
        if row.code == 0 {
            for (original, effect) in originals.iter().zip(row.effect) {
                if let (Some(original), Some((_, resident))) = (original, effect) {
                    assert_eq!(
                        original.resident_string_bytes().is_some(),
                        resident,
                        "{label}"
                    );
                }
            }
        }
        if let (Some(returned), Some((_, resident))) = (&returned, row.return_effect) {
            assert_eq!(
                returned.resident_string_bytes().is_some(),
                resident,
                "{label}"
            );
        }
        assert_eq!(
            crate::fixture::bytes(&vm, &completion.result),
            unhex(row.result),
            "{label}"
        );
        RETURNED.set(None);
    }
}

const SIZE_MESSAGE: &[u8] = b"list size must be a multiple of the stride length";
const INDEX_MESSAGE: &[u8] =
    b"when used with \"-stride\", the leading \"-index\" value must be within the group";

fn unreached_group_callback(_: &mut Vm, _: &[Value]) -> Completion<Value> {
    panic!("group validation must precede the selected comparison");
}

#[test]
fn original_grouping_failure_metadata_and_pre_frame_boundary_follow_native651_and_source() {
    // naming.list.original-grouped-stride-and-command-result-getters
    // docs/design/analysis/name-resolution-proofs/list-original-grouped-stride-and-command-result-getters.md
    // Size count3/index0 matches the tclsh 8.6/9 capture's code and message.
    // A direct call carries the error code and no `-errorinfo`; the comparator
    // is never reached.
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for (count, path, expected_code, expected_message) in [
            (
                3,
                "0",
                b"TCL OPERATION LSORT BADSTRIDE".as_slice(),
                SIZE_MESSAGE,
            ),
            (
                4,
                "2",
                b"TCL OPERATION LSORT BADINDEX".as_slice(),
                INDEX_MESSAGE,
            ),
            (
                3,
                "2",
                b"TCL OPERATION LSORT BADSTRIDE".as_slice(),
                SIZE_MESSAGE,
            ),
        ] {
            for command in [false, true] {
                let mut vm = crate::fixture::core(tcl_vm::test_support::profile(profile));
                let protocol = crate::fixture::strings(&vm);
                let keys: Vec<_> = [b"2".as_slice(), b"A", b"1", b"B"]
                    .into_iter()
                    .take(count)
                    .map(Value::new_native_string_bytes)
                    .collect();
                let container = Value::native_list_constructor(
                    keys[..count].iter().map(argument).collect(),
                    protocol,
                )
                .into_native_reference();
                vm.register("r2286groupcmp", unreached_group_callback);
                let head = Value::new_native_string_bytes(b"r2286groupcmp".as_slice());
                let prefix = Value::native_list_constructor(vec![argument(&head)], protocol)
                    .into_native_reference();
                let mode = word(if command { b"-command" } else { b"-integer" });
                let mut arguments = vec![argument(&mode)];
                if command {
                    arguments.push(argument(&prefix));
                }
                let (stride, width, index, path) = (
                    word(b"-stride"),
                    word(b"2"),
                    word(b"-index"),
                    word(path.as_bytes()),
                );
                arguments.extend([
                    argument(&stride),
                    argument(&width),
                    argument(&index),
                    argument(&path),
                    argument(&container),
                ]);
                let completion = crate::fixture::call(&mut vm, "lsort", &arguments);
                assert_eq!(completion.code, Code::Error);
                assert_eq!(
                    crate::fixture::bytes(&vm, &completion.result),
                    expected_message
                );
                let carried = crate::fixture::option(&completion.options, "-errorcode").unwrap();
                assert_eq!(crate::fixture::bytes(&vm, &carried), expected_code);
                assert!(crate::fixture::option(&completion.options, "-errorinfo").is_none());
            }
        }
    }
}

#[test]
fn original_guest_compare_failure_preserves_result_and_native651_context() {
    // naming.list.original-grouped-stride-and-command-result-getters
    // docs/design/analysis/name-resolution-proofs/list-original-grouped-stride-and-command-result-getters.md
    // The tclsh capture's case27: a failing comparator's result comes back,
    // `-errorinfo` ends with the compare suffix and `-errorcode` is NONE.
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile(profile));
        let protocol = crate::fixture::strings(&vm);
        let returned = word(b"CALLBACK");
        RETURNED.set(Some(argument(&returned)));
        CALLBACK_ERROR.set(true);
        vm.register("r2286cmp", callback);
        let head = Value::new_native_string_bytes(b"r2286cmp".as_slice());
        let prefix =
            Value::native_list_constructor(vec![argument(&head)], protocol).into_native_reference();
        let container = Value::native_list_constructor(
            vec![
                Value::new_native_string_bytes(b"B".as_slice()),
                Value::new_native_string_bytes(b"A".as_slice()),
            ],
            protocol,
        )
        .into_native_reference();
        let mode = word(b"-command");
        let completion = crate::fixture::call(
            &mut vm,
            "lsort",
            &[argument(&mode), argument(&prefix), argument(&container)],
        );
        assert_eq!(completion.code, Code::Error);
        assert_eq!(crate::fixture::bytes(&vm, &completion.result), b"CALLBACK");
        let carried = crate::fixture::option(&completion.options, "-errorinfo").unwrap();
        let info = crate::fixture::bytes(&vm, &carried);
        assert!(info.starts_with(b"CALLBACK"), "{profile}");
        assert!(info.ends_with(b"\n    (-compare command)"), "{profile}");
        let code = crate::fixture::option(&completion.options, "-errorcode").unwrap();
        assert_eq!(crate::fixture::bytes(&vm, &code), b"NONE");
        RETURNED.set(None);
    }
}
