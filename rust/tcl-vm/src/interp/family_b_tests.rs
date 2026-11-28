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

use super::*;
use crate::command::NativeCommand;
use std::cell::Cell;
use tcl_registry::special_vars::BootstrapDialect;
use tcl_runtime_api::GLOBAL_FRAME;

const GUARDED_IDENTITY: GuardIdentity = GuardIdentity::new(1, 41);

fn release_profile(name: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment(name).unit_profile()
}

/// The release's own engine, with no compiler.
fn release_vm(version: tcl_dialect::TclVersion) -> Vm {
    crate::native_fixture::core(release_profile(version.dialect_profile_name()))
}

/// Re-select both the actual engine and the logical profile of `name`.
fn select_release(vm: &mut Vm, name: &str) {
    let profile = release_profile(name);
    assert!(vm.set_native_engine_profile(profile), "{name}");
    vm.set_dialect_profile(profile);
}

/// Invoke `words` as a host does; anything but `TCL_OK` fails the test.
fn run(vm: &mut Vm, words: &[&str]) {
    let (name, arguments) = words.split_first().unwrap();
    let arguments: Vec<_> = arguments.iter().map(|word| Value::string(*word)).collect();
    let completion = vm.try_invoke_command(name, &arguments).unwrap();
    assert_eq!(
        completion.code,
        Code::Ok,
        "{words:?}: {:?}",
        completion.result
    );
}

/// Every capture of an empty literal world renews its observation, so
/// entries are compared without it.
fn without_literal_observation(
    mut entry: tcl_runtime_api::NativeCompilationEntry,
) -> tcl_runtime_api::NativeCompilationEntry {
    entry.empty_literal_world = None;
    entry
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn construction_without_a_native_engine_refuses() {
    let source = tcl_dialect::DialectProfile::irules();
    assert!(
        tcl_native_model::InvocationDialect::of_profile(source)
            .native_bootstrap_protocol()
            .is_none()
    );
    assert!(
        Vm::with_native_core(
            Box::new(std::io::sink()),
            std::rc::Rc::new(crate::host_native::NativeHost::new()),
            source,
            tcl_registry::special_vars::NativeBootstrapInputs::default(),
        )
        .is_none()
    );
}

struct TestNative;

impl NativeCommand for TestNative {
    fn invoke(&self, _vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
        ok(Value::empty())
    }
}

fn guarded_builtin(_vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
    ok(Value::empty())
}

thread_local! {
    static PROBED_TOKEN: std::cell::Cell<Option<GuardToken>> =
        const { std::cell::Cell::new(None) };
}

mod command_name_bytes;
mod compile_admission;
mod host_activation;
mod intrinsic_guards;
mod native_entry_identity;
mod variables;
