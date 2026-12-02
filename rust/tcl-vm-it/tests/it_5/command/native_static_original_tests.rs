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

//! Native original-list static declarations and retained value identity.

use tcl_runtime_api::{Code, Completion};
use tcl_syntax::value::ValueOps;
use tcl_vm::{Vm, value::Value};

fn instance(engine: &str) -> Vm {
    crate::fixture::interpreter(tcl_vm::test_support::profile(engine))
}
fn string(bytes: &[u8]) -> Value {
    Value::new_native_string_bytes(bytes)
}
fn list(vm: &Vm, members: &[&Value]) -> Value {
    Value::native_list_constructor(
        members.iter().map(|value| (*value).clone()).collect(),
        tcl_native_model::InvocationDialect::of_static_profile(vm.dialect_profile())
            .native_string_protocol()
            .unwrap(),
    )
}
fn call(vm: &mut Vm, head: &[u8], arguments: &[&Value]) -> Completion<Value> {
    vm.try_invoke_command(
        std::str::from_utf8(head).unwrap(),
        &arguments
            .iter()
            .map(|value| (*value).clone())
            .collect::<Vec<_>>(),
    )
    .expect("no host refusal")
}
fn assert_row(vm: &mut Vm, result: &Completion<Value>, captured: &str, label: &str) {
    let native = row(captured, label);
    assert_eq!(
        result.code.as_int(),
        native[1].parse::<i64>().unwrap(),
        "{label}"
    );
    assert_eq!(
        vm.native_string_bytes(&result.result).unwrap().as_ref(),
        unhex(native[3]),
        "{label}"
    );
}
fn unhex(value: &str) -> Vec<u8> {
    value
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn row<'a>(captured: &'a str, label: &str) -> Vec<&'a str> {
    captured
        .lines()
        .find(|line| line.split('|').next() == Some(label))
        .unwrap()
        .split('|')
        .collect()
}

const STATIC_MEMBER_ROWS: [(&str, &str); 6] = [
    (
        "tcl8.4",
        include_str!(
            "../../../../tcl-registry/tests/data/native_procedure_static_original/tcl8.4/stdout.tsv"
        ),
    ),
    (
        "tcl8.5",
        include_str!(
            "../../../../tcl-registry/tests/data/native_procedure_static_original/tcl8.5/stdout.tsv"
        ),
    ),
    (
        "tcl8.6",
        include_str!(
            "../../../../tcl-registry/tests/data/native_procedure_static_original/tcl8.6/stdout.tsv"
        ),
    ),
    (
        "tcl9.0",
        include_str!(
            "../../../../tcl-registry/tests/data/native_procedure_static_original/tcl9.0/stdout.tsv"
        ),
    ),
    (
        "tcl9.1",
        include_str!(
            "../../../../tcl-registry/tests/data/native_procedure_static_original/tcl9.1/stdout.tsv"
        ),
    ),
    (
        "jimtcl",
        include_str!(
            "../../../../tcl-registry/tests/data/native_procedure_static_original/jim/stdout.tsv"
        ),
    ),
];

fn check_static_reference(engine: &str, captured: &str, reference: bool) {
    let mut interp = instance(engine);
    let name = string(b"x\xff");
    let first = string(b"FIRST");
    let result = call(&mut interp, b"set", &[&name, &first]);
    assert_row(&mut interp, &result, captured, "SOURCE_SET");
    let specifier = string(if reference { b"&x\xff" } else { b"x\xff" });
    let statics = list(&interp, &[&specifier]);
    let command = string(b"p");
    let parameters = string(b"");
    let body = string(b"return ${x\xff}");
    let result = call(
        &mut interp,
        b"proc",
        &[&command, &parameters, &statics, &body],
    );
    let entered = result.code == Code::Ok;
    let label = if reference { "REFERENCE" } else { "COPY" };
    assert_row(&mut interp, &result, captured, &format!("{label}_DEFINE"));
    if entered {
        let second = string(b"SECOND");
        let result = call(&mut interp, b"set", &[&name, &second]);
        assert_row(&mut interp, &result, captured, "SOURCE_REPLACE");
        let result = call(&mut interp, b"p", &[]);
        assert_row(&mut interp, &result, captured, &format!("{label}_CALL"));
    }
}

#[test]
fn original_static_member_objects_match_native_counted_names_and_value_capture() {
    crate::install_surfaces();
    // naming.procedure-static.original-member-object-boundaries
    // docs/design/analysis/name-resolution-proofs/procedure-static-original-member-object-boundaries.md
    for (engine, captured) in STATIC_MEMBER_ROWS {
        for input in captured.lines().filter(|line| line.starts_with("INPUT|")) {
            let fields: Vec<_> = input.split('|').collect();
            let label = fields[1];
            let bytes = unhex(fields[2]);
            let mut interp = instance(engine);
            let name = string(&bytes);
            let member = string(b"VALUE");
            let literal = list(&interp, &[&member]);
            let specifier = list(&interp, &[&name, &literal]);
            let statics = list(&interp, &[&specifier]);
            let command = string(b"p");
            let parameters = string(b"");
            let mut body = b"return ${".to_vec();
            body.extend_from_slice(&bytes);
            body.push(b'}');
            let body = string(&body);
            let result = call(
                &mut interp,
                b"proc",
                &[&command, &parameters, &statics, &body],
            );
            let entered = result.code == Code::Ok;
            assert_row(
                &mut interp,
                &result,
                captured,
                &format!("{label}_LITERAL_DEFINE"),
            );
            if entered {
                let result = call(&mut interp, b"p", &[]);
                assert_row(
                    &mut interp,
                    &result,
                    captured,
                    &format!("{label}_LITERAL_CALL"),
                );
            }
        }
        for reference in [false, true] {
            check_static_reference(engine, captured, reference);
        }
        for duplicate in [false, true] {
            let mut interp = instance(engine);
            let name = string(b"x\xff");
            let value = string(b"V");
            let specifier = if duplicate {
                list(&interp, &[&name, &value])
            } else {
                name.clone()
            };
            let statics = if duplicate {
                list(&interp, &[&specifier, &specifier])
            } else {
                list(&interp, &[&specifier])
            };
            let command = string(b"p");
            let parameters = string(b"");
            let body = string(b"return ${x\xff}");
            let result = call(
                &mut interp,
                b"proc",
                &[&command, &parameters, &statics, &body],
            );
            let label = if duplicate { "DUPLICATE" } else { "MISSING" };
            assert_row(&mut interp, &result, captured, &format!("{label}_DEFINE"));
            let result = call(&mut interp, b"info", &[&string(b"commands"), &command]);
            assert_row(&mut interp, &result, captured, &format!("{label}_COMMAND"));
        }
    }
}

#[test]
fn original_jim_static_links_match_native_frame_storage_reuse_boundaries() {
    crate::install_surfaces();
    // naming.procedure-static.jim-original-link-frame-storage
    // docs/design/analysis/name-resolution-proofs/procedure-static-jim-original-link-frame-storage.md
    // naming.procedure-static.jim-native-link-frame-reuse-boundaries
    // docs/design/analysis/name-resolution-proofs/procedure-static-jim-native-link-frame-reuse-boundaries.md
    for (engine, captured) in [
        (
            "tcl8.4",
            include_str!(
                "../../../../tcl-registry/tests/data/native_jim_link_frame_storage/tcl8.4/stdout.tsv"
            ),
        ),
        (
            "tcl8.5",
            include_str!(
                "../../../../tcl-registry/tests/data/native_jim_link_frame_storage/tcl8.5/stdout.tsv"
            ),
        ),
        (
            "tcl8.6",
            include_str!(
                "../../../../tcl-registry/tests/data/native_jim_link_frame_storage/tcl8.6/stdout.tsv"
            ),
        ),
        (
            "tcl9.0",
            include_str!(
                "../../../../tcl-registry/tests/data/native_jim_link_frame_storage/tcl9.0/stdout.tsv"
            ),
        ),
        (
            "tcl9.1",
            include_str!(
                "../../../../tcl-registry/tests/data/native_jim_link_frame_storage/tcl9.1/stdout.tsv"
            ),
        ),
        (
            "jim",
            include_str!(
                "../../../../tcl-registry/tests/data/native_jim_link_frame_storage/jim/stdout.tsv"
            ),
        ),
    ] {
        let rows = captured.lines().collect::<Vec<_>>();
        assert_eq!(rows.len(), 18, "{engine}");
        for rows in rows.as_chunks::<3>().0 {
            assert!(rows[0].starts_with("VERSION|0|"), "{engine}");
            let input = rows[1].split('|').collect::<Vec<_>>();
            let expected = rows[2].split('|').collect::<Vec<_>>();
            assert_eq!(input[0], "INPUT");
            assert_eq!(input[1], expected[0]);
            let source = String::from_utf8(unhex(input[2])).unwrap();
            let mut vm = instance(engine);
            let completion = vm.try_eval_native_host_source(&source).unwrap();
            assert_eq!(
                completion.code.as_int(),
                expected[1].parse::<i64>().unwrap(),
                "{engine}: {}",
                expected[0]
            );
            assert_eq!(
                vm.native_string_bytes(&completion.result).unwrap().as_ref(),
                unhex(expected[2]),
                "{engine}: {}",
                expected[0]
            );
        }
    }
}
