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

//! `cmd_regexp::original_object_tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use std::cell::RefCell;
use tcl_syntax::native_object::NativeObjectCacheSnapshot as Cache;

fn actual(environment: &str) -> Vm {
    let profile = tcl_registry::model::ingress::resolve_environment(environment).unit_profile();
    crate::fixture::core(profile)
}

#[test]
fn jim_regsub_original_objects_match_all_nine_completed_native_controls() {
    crate::install_surfaces();
    let rows =
        include_str!("../../../../../runtime/rust/tests/data/native_regexp_jim_regsub/rows.txt");
    let patterns: [&[u8]; 9] = [
        b"a",
        b"\xff",
        b"\xc0\x80",
        b"\xf0\x9f\x98\x80",
        b"z",
        b"(a)",
        b"",
        b"a",
        b"a",
    ];
    let mut case = 0usize;
    let mut expected = Vec::new();
    for line in rows.lines() {
        let fields: Vec<_> = tcl_test_support::fixture::tsv_fields(line).collect();
        if fields[0] == "case" {
            case = fields[1].parse().unwrap();
        }
        if fields[0] == "bytes" && case < 9 {
            expected.push(
                fields[1]
                    .as_bytes()
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                    .collect::<Vec<_>>(),
            );
        }
    }
    assert_eq!(expected.len(), 9);
    for case in 0..9 {
        let subject = if (1..=3).contains(&case) {
            patterns[case]
        } else {
            b"aba"
        };
        let replacement: &[u8] = if case == 5 {
            b"\\1&".as_slice()
        } else if case == 8 {
            b"string toupper"
        } else {
            b"X"
        };
        let mut vm = actual("jim");
        let pattern = Value::new_native_string_bytes(patterns[case]);
        let subject = Value::new_native_string_bytes(subject);
        let replacement = Value::new_native_string_bytes(replacement);
        let mut args = vec![Value::new_native_string_bytes(if case == 8 {
            b"-command".as_slice()
        } else {
            b"-all"
        })];
        if case == 7 {
            args.push(Value::new_native_string_bytes(b"-start".as_slice()));
            args.push(Value::new_native_string_bytes(b"end-1".as_slice()));
        }
        args.extend([
            pattern.native_lifetime_lease().into_value(),
            subject.native_lifetime_lease().into_value(),
            replacement.native_lifetime_lease().into_value(),
        ]);
        let outcome = crate::fixture::call(&mut vm, "regsub", &args);
        assert_eq!(outcome.code, Code::Ok, "native case {case}");
        assert_eq!(
            outcome.result.resident_string_bytes().unwrap().as_ref(),
            expected[case]
        );
        assert_eq!(pattern.native_object_reference_count(), 1);
        assert_eq!(subject.native_object_reference_count(), 1);
        assert_eq!(replacement.native_object_reference_count(), 1);
    }
}

#[test]
fn jim_regsub_duplicate_and_match_consumers_preserve_original_dispatch() {
    crate::install_surfaces();
    let mut vm = actual("jim");
    let args = [
        Value::new_native_string_bytes(b"-all".as_slice()),
        Value::new_native_string_bytes(b"a".as_slice()),
        Value::new_native_string_bytes(b"aba".as_slice()),
        Value::new_native_string_bytes(b"X".as_slice()),
    ];
    let result = crate::fixture::call(&mut vm, "regsub", &args);
    assert_eq!(result.code, Code::Ok);
    assert_eq!(
        result.result.resident_string_bytes().unwrap().as_ref(),
        b"XbX"
    );
    vm.register("regexp", |_, _| ok(Value::int(1)));
}

#[test]
fn native_regsub_mapping_and_regexp_keep_distinct_original_primaries() {
    crate::install_surfaces();
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for (pattern, replacement, expected, _mapping, same) in [
            (
                b"(a)".as_slice(),
                b"\\1X".as_slice(),
                b"aXb".as_slice(),
                false,
                false,
            ),
            (b"a", b"X", b"Xb", true, false),
            (b"z", b"X", b"ab", true, true),
        ] {
            let mut vm = actual(environment);
            let args = [
                Value::new_native_string_bytes(b"-all".as_slice()),
                Value::new_native_string_bytes(pattern),
                Value::new_native_string_bytes(b"ab".as_slice()),
                Value::new_native_string_bytes(replacement),
            ];
            let outcome = crate::fixture::call(&mut vm, "regsub", &args);
            assert_eq!(outcome.code, Code::Ok, "{environment}");
            assert_eq!(
                outcome.result.native_object_identity() == args[2].native_object_identity(),
                same
            );
            assert_eq!(
                outcome.result.resident_string_bytes().is_some(),
                same || matches!(environment, "tcl8.4" | "tcl8.5")
            );
            assert_eq!(
                vm.native_name_operand_bytes(&outcome.result)
                    .unwrap()
                    .as_ref(),
                expected
            );
        }
    }
}

#[test]
fn original_regex_unmatched_target_and_quiet_write_match_native_controls() {
    crate::install_surfaces();
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let mut vm = actual(environment);
        let target = Value::list(vec![Value::new_native_string_bytes(
            b"untouched".as_slice(),
        )]);
        let args = [
            Value::new_native_string_bytes(b"z".as_slice()),
            Value::new_native_string_bytes(b"abc".as_slice()),
            target.native_lifetime_lease().into_value(),
        ];
        assert_eq!(
            crate::fixture::call(&mut vm, "regexp", &args).code,
            Code::Ok
        );
        assert!(target.resident_string_bytes().is_none());
        assert!(matches!(
            target.native_object_snapshot().cache,
            Cache::List { .. }
        ));
        assert_eq!(target.native_object_reference_count(), 1);
        vm.set_var("a", Value::new_native_string_bytes(b"scalar".as_slice()))
            .unwrap();
        let args = [b"a".as_slice(), b"a", b"b", b"a(k)"].map(Value::new_native_string_bytes);
        let outcome = crate::fixture::call(&mut vm, "regsub", &args);
        assert_eq!(outcome.code, Code::Error);
        let cache = outcome.result.native_object_snapshot().cache;
        if environment == "tcl8.4" {
            assert!(matches!(cache, Cache::None));
        } else {
            assert!(
                matches!(cache, Cache::String { .. }),
                "{environment}: {cache:?}"
            );
        }
        let expected = if matches!(environment, "tcl8.4" | "tcl8.5") {
            b"couldn't set variable \"a(k)\"".as_slice()
        } else {
            b"can't set \"a(k)\": variable isn't array"
        };
        assert_eq!(
            outcome.result.string_bytes().as_ref(),
            expected,
            "{environment}"
        );
    }
}

type RegsubPrefixObservation = (bool, usize, bool, usize, bool);

thread_local! {
    static SEED_ID: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static OBSERVATIONS: RefCell<Vec<RegsubPrefixObservation>> = const { RefCell::new(Vec::new()) };
}
fn keep(_vm: &mut Vm, argv: &[Value]) -> Completion<Value> {
    assert_eq!(argv.len(), 3);
    assert!(matches!(
        argv[0].native_object_snapshot().cache,
        Cache::List { .. }
    ));
    assert!(matches!(
        argv[1].native_object_snapshot().cache,
        Cache::String { .. }
    ));
    let row = (
        SEED_ID.with(std::cell::Cell::get) == argv[0].native_object_identity(),
        argv[0].native_object_reference_count(),
        argv[0].resident_string_bytes().is_some(),
        argv[1].native_object_reference_count(),
        argv[1].resident_string_bytes().is_some(),
    );
    OBSERVATIONS.with(|rows| rows.borrow_mut().push(row));
    ok(argv[0].native_lifetime_lease().into_value())
}

#[test]
fn original_regsub_prefix_and_unicode_arguments_match_native_c9_controls() {
    crate::install_surfaces();
    for environment in ["tcl9.0", "tcl9.1"] {
        let mut vm = actual(environment);
        vm.register("keep", keep);
        let seed = Value::list(vec![Value::new_native_string_bytes(b"S".as_slice())]);
        SEED_ID.with(|slot| slot.set(seed.native_object_identity()));
        let prefix = Value::list(vec![
            Value::new_native_string_bytes(b"keep".as_slice()),
            seed,
        ]);
        OBSERVATIONS.with(|rows| rows.borrow_mut().clear());
        let mut argv = [b"-all".as_slice(), b"-command", b"(.)", b"ab"]
            .map(Value::new_native_string_bytes)
            .to_vec();
        argv.push(prefix);
        let outcome = crate::fixture::call(&mut vm, "regsub", &argv);
        assert_eq!(outcome.code, Code::Ok, "{environment}");
        assert_eq!(
            OBSERVATIONS.with(|rows| rows.borrow().clone()),
            [(true, 1, false, 1, false), (true, 1, true, 1, false)],
            "{environment}"
        );
        assert!(matches!(
            outcome.result.native_object_snapshot().cache,
            Cache::String { .. }
        ));
        assert!(outcome.result.resident_string_bytes().is_none());
        assert_eq!(outcome.result.native_object_reference_count(), 1);
        assert_eq!(
            vm.native_name_operand_bytes(&outcome.result)
                .unwrap()
                .as_ref(),
            b"SS"
        );
    }
}
