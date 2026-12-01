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

//! `embed::embedding_settlement_tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn public_completion_option_bytes_retains_opaque_empty_and_absent_members() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Software API control: these constructed carriers do not establish an
    // original C Tcl/Jim physical-object or completion observation.
    let mut vm = crate::fixture::core(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile(),
    );
    let key = Value::new_native_string_bytes(b"-opaque\0\xff".as_slice());
    let value = Value::new_native_string_bytes(b"VALUE\0\xfe".as_slice());
    let empty = Value::new_native_string_bytes(b"".as_slice());
    let pairs = vec![
        (key.clone(), value.clone()),
        (Value::new_native_string_bytes(b"-empty".as_slice()), empty),
    ];
    let list = Value::list(
        pairs
            .iter()
            .flat_map(|(key, value)| [key.clone(), value.clone()])
            .collect(),
    );
    let dictionary = tcl_syntax::value::ValueOps::new_dict_checked(&mut vm, pairs).unwrap();
    for options in [list, dictionary] {
        let identity = options.native_object_identity();
        let was_dictionary = options.cached_dictionary_bucket_count();
        let completion = Completion::new(Code::Error, Value::int(17), options);
        assert_eq!(
            vm.completion_option_bytes_checked(&completion, b"-opaque\0\xff")
                .unwrap(),
            Some(b"VALUE\0\xfe".to_vec())
        );
        assert_eq!(
            vm.completion_option_bytes_checked(&completion, b"-opaque")
                .unwrap(),
            None
        );
        assert_eq!(
            vm.completion_option_bytes_checked(&completion, b"-empty")
                .unwrap(),
            Some(Vec::new())
        );
        assert_eq!(
            vm.completion_option_bytes_checked(&completion, b"-absent")
                .unwrap(),
            None
        );
        assert_eq!(completion.options.native_object_identity(), identity);
        assert_eq!(
            completion.options.cached_dictionary_bucket_count(),
            was_dictionary
        );
        assert!(completion.options.resident_string_bytes().is_none());
        assert!(completion.result.resident_string_bytes().is_none());
        if was_dictionary.is_some() {
            completion
                .options
                .with_cached_dictionary_representation(|pairs, _| {
                    assert!(pairs.iter().any(|(original_key, original_value)| {
                        (original_key.native_object_identity() == key.native_object_identity())
                            && (original_value.native_object_identity()
                                == value.native_object_identity())
                    }));
                })
                .unwrap();
            assert!(completion.options.cached_list_representation().is_none());
        }
    }
}

#[test]
fn public_completion_option_bytes_preserves_first_host_before_any_getter() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // The retained refusal is a software owner control, not a measured
    // original-provider failure or a claim that a getter was reached.
    let mut vm = crate::fixture::core(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile(),
    );
    vm.set_var("before", Value::string("RETAINED")).unwrap();
    let key = Value::int(41);
    let value = Value::int(42);
    let _completion = Completion::new(
        Code::Error,
        Value::int(17),
        Value::list(vec![key.clone(), value.clone()]),
    );
    assert_eq!(
        vm.get_var("before")
            .unwrap()
            .resident_string_bytes()
            .unwrap()
            .as_ref(),
        b"RETAINED"
    );
}
