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

//! `value_ops::native_equality_fixture_tests`, through the VM's public API.

use crate::prelude::*;
use tcl_syntax::{
    native_equality::full_native_equality, native_object::NativeObjectCacheSnapshot as Cache,
};

fn object(vm: &mut Vm, bytes: &[u8], representation: usize, jim: bool) -> Value {
    let value = if representation >= 2 {
        Value::byte_array(Rc::<[u8]>::from(bytes))
    } else {
        Value::from_string_bytes(bytes)
    };
    match representation {
        1 if jim => {
            vm.native_char_len(&value).unwrap();
        }
        1 => {
            vm.native_unicode_units(&value).unwrap();
        }
        3 => {
            vm.native_string_bytes(&value).unwrap();
        }
        _ => {}
    }
    value
}

fn physical(value: &Value, expected_type: &str, expected_resident: &str, case: &str) {
    let snapshot = value.native_object_snapshot();
    let actual = match snapshot.cache {
        Cache::None => "none",
        Cache::String { .. } | Cache::JimString { .. } => "string",
        Cache::ByteArray { .. } => "bytearray",
        other => panic!("{case}: unexpected physical cache {other:?}"),
    };
    assert_eq!(actual, expected_type, "{case}");
    assert_eq!(
        snapshot.resident.is_some(),
        expected_resident == "1",
        "{case}"
    );
}

#[test]
fn original_object_equality_and_cache_effects_match_728_native_calls() {
    crate::install_surfaces();
    let pairs: &[(&str, &[u8], &[u8])] = &[
        ("nul-tail", b"a\0x", b"a\0y"),
        ("raw-modified-nul", b"a\0x", b"a\xc0\x80x"),
        ("raw-modified-ff", b"a\xffx", b"a\xc3\xbfx"),
        ("raw-cp1252-euro", b"a\x80x", b"a\xe2\x82\xacx"),
        ("utf8-two-byte", b"\xc3\xa9x", b"\xc3\xaax"),
        ("astral", b"\xf0\x9f\x98\x80x", b"\xf0\x9f\x98\x81x"),
        ("invalid-leading", b"\xffa", b"\xffb"),
    ];
    let engines = [
        (
            "tcl8.6",
            include_str!("../../../../tcl-vm/tests/data/native_equality/8.6.18.tsv"),
        ),
        (
            "tcl9.0",
            include_str!("../../../../tcl-vm/tests/data/native_equality/9.0.4.tsv"),
        ),
        (
            "tcl9.1",
            include_str!("../../../../tcl-vm/tests/data/native_equality/9.1.0.tsv"),
        ),
        (
            "jim",
            include_str!("../../../../tcl-vm/tests/data/native_equality/Jim.tsv"),
        ),
    ];
    let mut compared = 0;
    for (engine, expected) in engines {
        let jim = engine == "jim";
        let profile = tcl_registry::model::ingress::resolve_environment(engine).unit_profile();
        let mut rows = expected.lines();
        let reps = if jim { 2 } else { 4 };
        for &(name, left, right) in pairs {
            for left_rep in 0..reps {
                for right_rep in 0..reps {
                    for same in 0..2 {
                        let row: Vec<_> =
                            tcl_test_support::fixture::tsv_fields(rows.next().unwrap()).collect();
                        let case = format!("{name}-L{left_rep}-R{right_rep}-same{same}");
                        assert_eq!(row[0], case);
                        let mut vm = crate::fixture::core(profile);
                        let left = object(&mut vm, left, left_rep, jim);
                        let right = if same == 1 {
                            left.clone()
                        } else {
                            object(&mut vm, right, right_rep, jim)
                        };
                        physical(&left, row[2], row[3], &case);
                        physical(&right, row[4], row[5], &case);
                        let equal = full_native_equality(&mut vm, &left, &right).unwrap();
                        assert_eq!(equal, row[1] == "1", "{engine}/{case}");
                        physical(&left, row[6], row[7], &case);
                        physical(&right, row[8], row[9], &case);
                        compared += 1;
                    }
                }
            }
        }
        assert!(rows.next().is_none());
    }
    assert_eq!(compared, 728);
}
