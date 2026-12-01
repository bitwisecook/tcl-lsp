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

use super::{NativeJimObjectContext, NativeJimSourceInfo, Value};
use std::fmt::Write;
use tcl_syntax::native_string::NativeStringProtocol;

fn jim() -> tcl_native_model::InvocationDialect {
    tcl_native_model::InvocationDialect::of_profile(
        tcl_registry::model::ingress::resolve_environment("jim").unit_profile(),
    )
}

fn kind(value: &Value) -> &'static str {
    use tcl_syntax::{
        native_object::NativeObjectCacheSnapshot as Cache, number::Number,
        scalar_getter::NativeScalarCache,
    };
    if value.native_jim_source_cache_present() {
        return "source";
    }
    match value.native_object_snapshot().cache {
        Cache::None => "none",
        Cache::Numeric(NativeScalarCache::Number(Number::Int(17))) => "int",
        Cache::List { .. } => "list",
        cache => panic!("unexpected original cache {cache:?}"),
    }
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".into();
    }
    bytes.iter().fold(String::new(), |mut output, byte| {
        use std::fmt::Write as _;
        write!(output, "{byte:02x}").unwrap();
        output
    })
}

fn unhex(text: &str) -> Vec<u8> {
    if text == "-" {
        return Vec::new();
    }
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn source_owned_list_conversion_matches_222_native_windows() {
    let context = NativeJimObjectContext::new(jim()).unwrap();
    let mut observed = String::new();
    for mode in 1..4 {
        for row in
            include_str!("../../tcl-syntax/testdata/native_jim_source_list/inputs.tsv").lines()
        {
            let (case, encoded) = tcl_test_support::fixture::tsv_split_once(row).unwrap();
            let filename = if mode == 2 {
                Value::int(17)
            } else {
                Value::new_native_string_bytes(&b"f\0\xff"[..])
            };
            let file_type = kind(&filename);
            let file_string = usize::from(filename.resident_string_bytes().is_some());
            let mut parent = Value::new_native_string_bytes(unhex(encoded));
            parent
                .install_native_jim_source(
                    NativeJimSourceInfo {
                        filename: filename.clone(),
                        line: 10,
                    },
                    &context,
                )
                .unwrap();
            if mode == 3 {
                parent = parent.duplicate_native_object_in(NativeStringProtocol::Jim084);
            }
            writeln!(
                observed,
                "P\t{mode}\t{case}\t{}\t{}\t{file_type}\t{file_string}\t{}",
                kind(&parent),
                usize::from(parent.resident_string_bytes().is_some()),
                filename.native_object_reference_count()
            )
            .unwrap();
            let members = parent
                .native_object_list_elements(NativeStringProtocol::Jim084)
                .unwrap();
            writeln!(
                observed,
                "L\t{mode}\t{case}\t{}\t{}\t{}\t{}\t{}\t{}",
                kind(&parent),
                usize::from(parent.resident_string_bytes().is_some()),
                members.len(),
                kind(&filename),
                usize::from(filename.resident_string_bytes().is_some()),
                filename.native_object_reference_count()
            )
            .unwrap();
            for (index, member) in members.iter().enumerate() {
                assert!(member.native_jim_source_cache_present());
                let references = member.native_object_reference_count();
                let info = member.pin_native_jim_source_info(&context).unwrap();
                writeln!(
                    observed,
                    "E\t{mode}\t{case}\t{index}\tsource\t1\t{references}\t{}\t{}\t{}",
                    usize::from(info.filename.is_same_object(&filename)),
                    info.line,
                    hex(&member.resident_string_bytes().unwrap())
                )
                .unwrap();
            }
            drop(members);
            drop(parent);
            writeln!(
                observed,
                "D\t{mode}\t{case}\t{}",
                filename.native_object_reference_count()
            )
            .unwrap();
        }
    }
    let expected =
        include_str!("../../tcl-syntax/testdata/native_jim_source_list/observations.tsv")
            .lines()
            .filter(|row| tcl_test_support::fixture::tsv_fields(row).nth(1) != Some("0"))
            .collect::<Vec<_>>();
    assert_eq!(expected.len(), 222);
    assert_eq!(observed.lines().collect::<Vec<_>>(), expected);
}

#[test]
fn weak_context_association_preserves_ownership_and_refuses_other_interpreters() {
    let original = Value::new_native_string_bytes(&b"a b"[..]);
    let first = NativeJimObjectContext::new(jim()).unwrap();
    let second = NativeJimObjectContext::new(jim()).unwrap();
    // Association is weak and adds no ownership. Interpreter object-role
    // references are independent; observe their actual baseline rather than
    // inventing a cold-context reference count for the canonical empty object.
    let first_empty_references = first.empty_object().native_object_reference_count();
    let second_empty_references = second.empty_object().native_object_reference_count();
    let first_lifetime = std::rc::Rc::downgrade(&first);
    original.bind_native_jim_context(&first).unwrap();
    assert_eq!(original.native_object_reference_count(), 1);
    assert_eq!(std::rc::Rc::strong_count(&first), 1);
    assert_eq!(
        first.empty_object().native_object_reference_count(),
        first_empty_references
    );
    assert!(original.bind_native_jim_context(&second).is_err());
    assert_eq!(std::rc::Rc::strong_count(&second), 1);
    assert_eq!(
        second.empty_object().native_object_reference_count(),
        second_empty_references
    );
    drop(first);
    assert!(first_lifetime.upgrade().is_none());
    assert!(original.native_jim_context().is_err());
    assert!(original.bind_native_jim_context(&second).is_err());
    assert_eq!(original.native_object_reference_count(), 1);
    assert_eq!(original.resident_string_bytes().unwrap().as_ref(), b"a b");
}
