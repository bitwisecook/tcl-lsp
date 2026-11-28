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

//! The stock command identities a native compilation entry retains: renames, ensembles, bootstrap maps, observers and procedure cache keys.

use super::*;

#[test]
fn retained_stock_ensemble_keeps_its_actual_worker_generations() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let root = vm.registered_command_token_bytes(b"string").unwrap();
    let length = vm
        .registered_command_token_bytes(b"::tcl::string::length")
        .unwrap();
    let repeat = vm
        .registered_command_token_bytes(b"::tcl::string::repeat")
        .unwrap();
    let tokens = vm.registered_stock_implementation_tokens(std::slice::from_ref(&root));
    assert!(tokens.contains(&root));
    assert!(tokens.contains(&length));
    assert!(tokens.contains(&repeat));
    vm.retain_registered_command_tokens(&tokens);
    assert_eq!(
        vm.registered_command_token_bytes(b"::tcl::string::length"),
        Some(length)
    );
    assert_eq!(
        vm.try_invoke_command(
            "string",
            &[Value::string("repeat"), Value::string("ab"), Value::int(3)]
        )
        .unwrap()
        .result
        .string_bytes()
        .as_ref(),
        b"ababab"
    );
    assert!(vm.registered_command_token_bytes(b"open").is_none());

    let mut other = tcl_vm::test_support::native_vm();
    assert_eq!(
        other.registered_stock_implementation_tokens(&tokens),
        tokens
    );
    other.register("string", guarded_builtin);
    let replacement = other.registered_command_token_bytes(b"string").unwrap();
    assert_eq!(
        other.registered_stock_implementation_tokens(std::slice::from_ref(&replacement)),
        vec![replacement]
    );
}

#[test]
fn retained_expression_keeps_stock_workers_without_replacement_or_random_grants() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let root = vm.registered_command_token_bytes(b"expr").unwrap();
    let sin = vm
        .registered_command_token_bytes(b"::tcl::mathfunc::sin")
        .unwrap();
    let rand = vm
        .registered_command_token_bytes(b"::tcl::mathfunc::rand")
        .unwrap();
    vm.register_guarded_builtin("::tcl::mathfunc::abs", guarded_builtin, GUARDED_IDENTITY);
    let replacement = vm
        .registered_command_token_bytes(b"::tcl::mathfunc::abs")
        .unwrap();
    let tokens = vm.registered_stock_implementation_tokens(std::slice::from_ref(&root));
    assert!(tokens.contains(&sin));
    assert!(!tokens.contains(&rand));
    assert!(!tokens.contains(&replacement));
    vm.retain_registered_command_tokens(&tokens);
    assert_eq!(
        vm.registered_command_token_bytes(b"::tcl::mathfunc::sin"),
        Some(sin)
    );
    assert!(
        vm.registered_command_token_bytes(b"::tcl::mathfunc::rand")
            .is_none()
    );
    assert!(
        vm.registered_command_token_bytes(b"::tcl::mathfunc::abs")
            .is_none()
    );
}
