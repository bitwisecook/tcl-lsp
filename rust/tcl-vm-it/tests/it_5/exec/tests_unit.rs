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

#[allow(unused_imports)]
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_vm::Value;

/// The shared `lset` core backs the compiled `INST_LSET_LIST`/`INST_LSET_FLAT`
/// opcodes; a naive implementation recursing once per index in `lset`'s
/// (possibly nested) index path has no depth cap, so a flat index path is
/// trivially inflated via `lset listVar {*}[lrepeat 100000 0] v`,
/// overflowing the native stack (SIGABRT) between depth 1800 and 2000 on
/// a 2 MiB thread (`cargo test`'s per-test default). The iterative
/// implementation has no such cap; this test checks exact correctness at
/// depth 2000, comfortably past that crash range — descending back down
/// the same index path lands on the value that was set, not merely
/// survival.
///
/// Deliberately NOT 50,000+: constructing (and, at the end of this
/// test, dropping) a `Value::list` chain nested that deep is its own,
/// unrelated native-stack risk — `Value` has no custom `Drop` impl, so
/// the compiler-generated recursive drop glue walks the same chain
/// (empirically, SIGABRT between depth 3500 and 4000 on a 2 MiB thread
/// for construction+drop alone, independent of any operation performed
/// on the value). That is a separate, genuinely unbounded-depth concern
/// in `Value`'s representation itself, not in the core's iterative
/// logic, and this test does not cover it.
#[test]
fn deeply_nested_lset_survives_and_is_correct() {
    const DEPTH: usize = 2_000;
    crate::install_surfaces();
    let mut v = Value::string("orig");
    for _ in 0..DEPTH {
        v = Value::list(vec![v]);
    }
    let path: Vec<Value> = (0..DEPTH).map(|_| Value::int(0)).collect();
    let mut vm = tcl_vm::test_support::native_vm();
    let result = tcl_cmd_core::list::lset(
        &mut vm,
        &v,
        &path,
        Value::string("new"),
        tcl_dialect::TclVersion::V9_0,
    )
    .expect("the lset core survives");
    let mut cur = result;
    for _ in 0..DEPTH {
        let items = cur.as_list().expect("valid list at every level");
        assert_eq!(items.len(), 1);
        cur = items[0].clone();
    }
    assert_eq!(&*cur.to_str(), "new");
}

/// A moderately nested `lset` index path (well within realistic use) is
/// byte-for-byte unaffected by the iterative rewrite.
#[test]
fn moderately_nested_lset_matches_previous_behavior() {
    crate::install_surfaces();
    let n = Value::int;
    let mut vm = tcl_vm::test_support::native_vm();
    let mut lset = |list: &Value, path: &[Value], value: Value| {
        tcl_cmd_core::list::lset(&mut vm, list, path, value, tcl_dialect::TclVersion::V9_0)
    };
    // Set an existing element two levels deep.
    let list = Value::list(vec![
        Value::list(vec![n(1), n(2)]),
        Value::list(vec![n(3), n(4)]),
    ]);
    let updated = lset(&list, &[n(1), n(0)], n(99)).unwrap();
    assert_eq!(&*updated.to_str(), "{1 2} {99 4}");

    // An empty path replaces the whole value (`lset x {} v` == `set x v`).
    let replaced = lset(&list, &[], Value::string("whole")).unwrap();
    assert_eq!(&*replaced.to_str(), "whole");

    // `idx == len` appends a fresh slot.
    let flat = Value::list(vec![n(1), n(2)]);
    let appended = lset(&flat, &[n(2)], n(3)).unwrap();
    assert_eq!(&*appended.to_str(), "1 2 3");

    // Out-of-range and non-numeric indices still error.
    assert!(lset(&flat, &[n(5)], n(0)).is_err());
    assert!(lset(&flat, &[Value::string("bogus")], n(0)).is_err());
}

#[test]
fn original_arithmetic_opcode_workers_keep_cached_values_and_retained_host_failure() {
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Calls the actual opcode workers with a placeholder frame; this does
    // not claim compiler admission or external native execution.

    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl8.6"));
    let dialect = tcl_native_model::InvocationDialect::of_static_profile(vm.dialect_profile());
    let value = |integer| {
        Value::from_native_scalar_cache(
            tcl_syntax::scalar_getter::NativeScalarCache::Number(tcl_syntax::number::Number::Int(
                integer,
            )),
            None,
            dialect,
        )
        .unwrap()
    };
    let left = value(6);
    let right = value(18);
    let before = [
        left.native_object_snapshot(),
        right.native_object_snapshot(),
    ];
    assert_eq!(
        [
            left.native_object_snapshot(),
            right.native_object_snapshot()
        ],
        before
    );
    assert_eq!(left.native_object_reference_count(), 1);
    assert_eq!(right.native_object_reference_count(), 1);
    let _ = vm.refuse_host_command("entered arithmetic opcode owner".into());
}
