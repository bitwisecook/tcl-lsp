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

//! `interp::native_namespace_names::tests`, through the VM's public API.

use crate::prelude::*;

#[test]
fn opaque_children_match_20_native_query_and_primary_windows() {
    // Native proof: naming.namespace-native.opaque-child-enumeration
    // docs/design/analysis/name-resolution-proofs/namespace-native-opaque-child-enumeration.md
    // Native proof: naming.namespace-native.opaque-child-pattern-selection
    // docs/design/analysis/name-resolution-proofs/namespace-native-opaque-child-pattern-selection.md
    use tcl_syntax::native_object::NativeObjectCacheSnapshot as Snapshot;
    crate::install_surfaces();
    let observations = include_str!(
        "../../../../../tcl-syntax/tests/data/native_namespace_name/opaque_children.txt"
    );
    let mut matched = 0;
    for (release, native) in [
        ("tcl8.4", "8.4.20"),
        ("tcl8.5", "8.5.19"),
        ("tcl8.6", "8.6.18"),
        ("tcl9.0", "9.0.4"),
        ("tcl9.1", "9.1.0"),
    ] {
        let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile(release));
        let bytes = |b: &[u8]| Value::new_native_string_bytes(b);
        let declared = crate::fixture::call(
            &mut vm,
            "namespace",
            &[bytes(b"eval"), bytes(b"::raw\xff::child\xfd"), bytes(b"")],
        );
        assert_eq!(declared.code, Code::Ok, "{release}");
        for (phase, pattern) in [
            ("enumerate", None),
            ("exact", Some(&b"::raw\xff::child\xfd"[..])),
            ("star", Some(&b"*"[..])),
            ("negative", Some(&b"*other*"[..])),
        ] {
            let expected: Vec<_> = observations
                .lines()
                .find(|row| row.starts_with(&format!("{native}|{phase}|")))
                .unwrap()
                .split('|')
                .collect();
            let mut words = vec![bytes(b"children"), bytes(b"::raw\xff")];
            words.extend(pattern.map(bytes));
            let children = crate::fixture::call(&mut vm, "namespace", &words);
            assert_eq!(children.code, Code::Ok, "{native} {phase}");
            let result = children.result;
            let primary = match result.native_object_snapshot().cache {
                Snapshot::None => "none",
                Snapshot::List { .. } => "list",
                other => panic!("unexpected original child result: {other:?}"),
            };
            assert_eq!(primary, expected[3], "{native} {phase}");
            let bytes = result
                .native_string_bytes(tcl_syntax::native_string::NativeStringProtocol::C(
                    vm.runtime_version(),
                ))
                .unwrap();
            let hex: String = bytes.iter().fold(String::new(), |mut output, byte| {
                use std::fmt::Write;
                write!(output, "{byte:02x}").expect("writing into a String");
                output
            });
            assert_eq!(hex, expected[4], "{native} {phase}");
            matched += 1;
        }
    }
    assert_eq!(matched, 20);
}
