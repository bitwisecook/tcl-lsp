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

//! Family-B intrinsic guards: issuance, the domains a guard covers, the events that stale it, and attestation of registered builtins.

use super::*;

#[test]
fn command_guard_requires_identity_and_has_exact_lifecycle() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    vm.register_guarded_builtin("guarded", guarded_builtin, GUARDED_IDENTITY);
    let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
    assert_eq!(
        vm.prepare_command_guard("guarded", GuardIdentity::new(1, 42), domains),
        Err(GuardError::IdentityMismatch)
    );
    let token = vm
        .prepare_command_guard("guarded", GUARDED_IDENTITY, domains)
        .unwrap();
    assert!(vm.check_command_guard(token, "guarded"));
    assert!(vm.release_command_guard(token));
    assert!(!vm.release_command_guard(token));
    assert!(!vm.check_command_guard(token, "guarded"));
}

#[test]
fn unsupported_guard_domains_are_poisoned() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    vm.register_guarded_builtin("guarded", guarded_builtin, GUARDED_IDENTITY);

    for domain in [GuardDomain::Interpreter, GuardDomain::ObjectDispatch] {
        assert_eq!(
            vm.prepare_command_guard("guarded", GUARDED_IDENTITY, GuardDomains::one(domain)),
            Err(GuardError::Poisoned),
            "{domain:?} must decline until its mutation ownership is centralised",
        );
    }
}

#[test]
fn string_length_base_guard_declines_and_generic_dispatch_remains_available() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let identity = GuardIdentity::registry_intrinsic_with_semantics(
        tcl_registry::IntrinsicId::StringLength.stable_id(),
        tcl_registry::IntrinsicId::StringLength.guard_semantics_key(vm.runtime_version()),
    );
    let domains = GuardDomains::one(GuardDomain::CommandEnvironment)
        .with(GuardDomain::Namespace)
        .with(GuardDomain::CommandTrace)
        .with(GuardDomain::Interpreter);

    assert_eq!(
        vm.prepare_command_guard("string", identity, domains),
        Err(GuardError::Poisoned),
    );

    let completion = vm
        .dispatch("string", &[Value::string("length"), Value::string("abc")])
        .unwrap();
    assert_eq!(completion.code, Code::Ok);
    assert_eq!(completion.result.as_int().unwrap(), 3);
}

#[test]
fn string_length_intrinsic_uses_the_selected_runtime_character_model() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
    for intrinsic in [
        tcl_registry::IntrinsicId::StringLength,
        tcl_registry::IntrinsicId::StringIndex,
    ] {
        let identity = GuardIdentity::registry_intrinsic_with_semantics(
            intrinsic.stable_id(),
            intrinsic.guard_semantics_key(vm.runtime_version()),
        );
        let token = vm
            .prepare_command_guard("string", identity, domains)
            .unwrap();
        assert!(vm.check_command_guard(token, "string"));
    }

    let value = Value::string("é🙂");
    let completion = vm
        .execute_intrinsic(
            tcl_registry::IntrinsicId::StringLength,
            std::slice::from_ref(&value),
        )
        .expect("StringLength is implemented");
    assert_eq!(completion.result.as_int().unwrap(), 2);

    let mut tcl86 = release_vm(tcl_dialect::TclVersion::V8_6);
    let completion = tcl86
        .execute_intrinsic(
            tcl_registry::IntrinsicId::StringLength,
            &[Value::string("é🙂")],
        )
        .expect("StringLength is implemented for Tcl 8");
    assert_eq!(completion.code, Code::Ok, "{completion:?}");
    assert_eq!(completion.result.as_int().unwrap(), 3);
    let completion = tcl86
        .dispatch("string", &[Value::string("length"), Value::string("é🙂")])
        .unwrap();
    assert_eq!(completion.result.as_int().unwrap(), 3);

    let completion = vm
        .dispatch("string", &[Value::string("length"), Value::string("é🙂")])
        .unwrap();
    assert_eq!(completion.result.as_int().unwrap(), 2);
    assert!(
        vm.execute_intrinsic(tcl_registry::IntrinsicId::ListLength, &[])
            .is_none()
    );
}

/// The pin keeps the spec-registered `string`'s attestation for the
/// release it pins: a fresh guard is issued after it, where a pinned VM
/// used to hold none.
#[test]
fn a_profile_pin_keeps_the_spec_registered_string_attested() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_dialect_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    let identity = GuardIdentity::registry_intrinsic_with_semantics(
        tcl_registry::IntrinsicId::StringLength.stable_id(),
        tcl_registry::IntrinsicId::StringLength.guard_semantics_key(vm.runtime_version()),
    );
    let domains = GuardDomains::one(GuardDomain::CommandEnvironment);
    let token = vm
        .prepare_command_guard("string", identity, domains)
        .expect("string stays attested after the pin");
    assert!(vm.check_command_guard(token, "string"));
}

/// The pin keeps every attestation and the pinned surface decides which of
/// them a guard reaches: a command the release lacks has none, and answers
/// again under a release that has it.
#[test]
fn a_pin_to_a_release_without_the_command_leaves_it_unattested() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    // `lassign` is a command Tcl 8.4 does not have. This is the shipped
    // command: a host handler at the name has no stock release floor.
    let intrinsic = tcl_registry::IntrinsicId::ListAssign;
    let identity = GuardIdentity::registry_intrinsic_with_semantics(
        intrinsic.stable_id(),
        intrinsic.guard_semantics_key(vm.runtime_version()),
    );
    let domains =
        GuardDomains::one(GuardDomain::CommandEnvironment).with(GuardDomain::VariableTrace);
    let token = vm
        .prepare_command_guard("lassign", identity, domains)
        .expect("attested in the default release");
    assert!(vm.check_command_guard(token, "lassign"));

    vm.set_dialect_profile(
        tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
    );
    assert!(!vm.check_command_guard(token, "lassign"));
    assert_eq!(
        vm.prepare_command_guard("lassign", identity, domains),
        Err(GuardError::IdentityUnavailable)
    );

    vm.set_dialect_profile(
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
    );
    assert!(
        vm.prepare_command_guard("lassign", identity, domains)
            .is_ok()
    );
}
