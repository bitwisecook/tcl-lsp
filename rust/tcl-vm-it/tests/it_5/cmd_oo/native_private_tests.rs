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

//! Original private-body bytes and definition-mode queries.
use crate::prelude::*;

fn original(bytes: &[u8]) -> Value {
    Value::new_native_string_bytes(bytes)
}

fn call(vm: &mut Vm, head: &[u8], arguments: &[Value]) -> Completion<Value> {
    vm.try_invoke_command(std::str::from_utf8(head).unwrap(), arguments)
        .expect("no host refusal")
}

fn assert_row(vm: &mut Vm, result: &Completion<Value>, rows: &str, label: &str) {
    let fields: Vec<_> = rows
        .lines()
        .find(|row| row.starts_with(&format!("{label}|")))
        .unwrap()
        .split('|')
        .collect();
    assert_eq!(
        result.code.as_int(),
        fields[1].parse::<i64>().unwrap(),
        "{label}: {result:?}"
    );
    let expected: Vec<_> = fields[2]
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    assert_eq!(
        vm.native_string_bytes(&result.result).unwrap().as_ref(),
        expected,
        "{label}"
    );
}

#[test]
fn private_query_and_opaque_original_bodies_match_native_c9_controls() {
    crate::install_surfaces();
    // Native proof: naming.tcloo.private-definition-mode
    // docs/design/analysis/name-resolution-proofs/private-definition-mode.md
    // Native proof: naming.tcloo.private-original-script-bytes
    // docs/design/analysis/name-resolution-proofs/private-original-script-bytes.md
    for (engine, rows) in [
        (
            "tcl9.0",
            include_str!(
                "../../../../tcl-vm/tests/data/native_private_legacy_trace/v3/tcl9.0/stdout.tsv"
            ),
        ),
        (
            "tcl9.1",
            include_str!(
                "../../../../tcl-vm/tests/data/native_private_legacy_trace/v3/tcl9.1/stdout.tsv"
            ),
        ),
    ] {
        let profile = tcl_registry::model::ingress::resolve_environment(engine).unit_profile();
        let mut vm = crate::fixture::interpreter(profile);
        let query = vm.try_eval_source_bytes(b"oo::class create C {set ::before [private];private {set ::inside [private]};set ::after [private]};list $::before $::inside $::after").unwrap_or_else(|error| panic!("{engine}/PRIVATE_QUERY: {error:?}"));
        assert_row(&mut vm, &query, rows, "PRIVATE_QUERY");
        let outside = call(&mut vm, b"::oo::define::private", &[]);
        assert_eq!(outside.code, Code::Error);
        for (label, name) in [
            ("PRIVATE_RAW_FF", b"p\xff".as_slice()),
            ("PRIVATE_RAW_SURROGATE", b"p\xed\xa0\x80"),
            ("PRIVATE_RAW_ZERO", b"p\0tail"),
        ] {
            assert_eq!(
                call(&mut vm, b"rename", &[original(b"C"), original(b"")]).code,
                Code::Ok
            );
            assert_eq!(
                call(
                    &mut vm,
                    b"oo::class",
                    &[original(b"create"), original(b"C"), original(b"")]
                )
                .code,
                Code::Ok
            );
            let mut body = b"private {method {".to_vec();
            body.extend_from_slice(name);
            body.extend_from_slice(b"} {} {return OK}};method invoke {} {my {");
            body.extend_from_slice(name);
            body.extend_from_slice(b"}}");
            let defined = call(&mut vm, b"oo::define", &[original(b"C"), original(&body)]);
            assert_row(&mut vm, &defined, rows, label);
            let names = vm
                .try_eval_source_bytes(b"info class methods C -private")
                .unwrap();
            assert_row(&mut vm, &names, rows, &format!("{label}_NAMES"));
            assert_eq!(
                call(&mut vm, b"C", &[original(b"create"), original(b"c")]).code,
                Code::Ok
            );
            let invoked = call(&mut vm, b"c", &[original(b"invoke")]);
            assert_row(&mut vm, &invoked, rows, &format!("{label}_INVOKE"));
            assert_eq!(call(&mut vm, b"c", &[original(b"destroy")]).code, Code::Ok);
        }
    }
}

#[test]
fn method_option_layout_and_private_scope_match_original_native_controls() {
    crate::install_surfaces();
    // Native proof: naming.tcloo.method-original-option-layout
    // docs/design/analysis/name-resolution-proofs/method-original-option-layout.md
    // Native proof: naming.tcloo.true-private-provider-scope
    // docs/design/analysis/name-resolution-proofs/true-private-provider-scope.md
    for (engine, rows) in [
        (
            "tcl8.6",
            include_str!(
                "../../../../tcl-vm/tests/data/native_method_visibility/v2/tcl8.6/stdout.tsv"
            ),
        ),
        (
            "tcl9.0",
            include_str!(
                "../../../../tcl-vm/tests/data/native_method_visibility/v2/tcl9.0/stdout.tsv"
            ),
        ),
        (
            "tcl9.1",
            include_str!(
                "../../../../tcl-vm/tests/data/native_method_visibility/v2/tcl9.1/stdout.tsv"
            ),
        ),
    ] {
        for (label, option) in [
            ("PRIVATE_FULL", b"-private".as_slice()),
            ("PRIVATE_PREFIX", b"-p"),
            ("PRIVATE_RAW_ZERO", b"-private\0tail"),
            ("PRIVATE_ENCODED_ZERO", b"-private\xc0\x80tail"),
            ("EXPORT_FULL", b"-export"),
            ("UNEXPORT_FULL", b"-unexport"),
            ("INVALID_OPTION", b"--"),
        ] {
            let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile(engine));
            assert_eq!(
                vm.try_eval_source_bytes(
                    b"oo::class create C {};oo::define C method invoke {} {my p};C create c"
                )
                .unwrap()
                .code,
                Code::Ok
            );
            let result = call(
                &mut vm,
                b"oo::define",
                &[
                    original(b"C"),
                    original(b"method"),
                    original(b"p"),
                    original(option),
                    original(b""),
                    original(b"return OK"),
                ],
            );
            assert_row(&mut vm, &result, rows, &format!("{label}_DEFINE"));
            if result.code == Code::Ok {
                if label.starts_with("PRIVATE") {
                    let names = vm
                        .try_eval_source_bytes(b"info class methods C -private")
                        .unwrap();
                    assert_row(&mut vm, &names, rows, &format!("{label}_NAMES"));
                }
                let external = call(&mut vm, b"c", &[original(b"p")]);
                assert_row(&mut vm, &external, rows, &format!("{label}_EXTERNAL"));
                let internal = call(&mut vm, b"c", &[original(b"invoke")]);
                assert_row(&mut vm, &internal, rows, &format!("{label}_INTERNAL"));
            }
        }
        for row in
            include_str!("../../../../tcl-vm/tests/data/native_method_visibility/cases.tsv").lines()
        {
            let (label, source) = row.split_once('|').unwrap();
            if engine == "tcl8.6"
                && !matches!(
                    label,
                    "DASHED_FORMAL_OPTION_FREE"
                        | "OPTION_SPELLING_AS_NAME"
                        | "EXTERNAL_SELF_UNEXPORTED"
                )
            {
                continue;
            }
            let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile(engine));
            let result = vm.try_eval_source_bytes(source.as_bytes()).unwrap();
            if label == "SUBCLASS_PRIVATE_MISS" {
                // Scope rejection compares completion code; bootstrap diagnostic
                // roster ordering is an independent obligation.
                let expected = rows
                    .lines()
                    .find(|row| row.starts_with("SUBCLASS_PRIVATE_MISS|"))
                    .unwrap()
                    .split('|')
                    .nth(1)
                    .unwrap()
                    .parse::<i64>()
                    .unwrap();
                assert_eq!(result.code.as_int(), expected);
            } else {
                assert_row(&mut vm, &result, rows, label);
            }
        }
    }
}
