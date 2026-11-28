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

//! The Family-B contract the VM satisfies, through its public API.

use crate::prelude::*;
use tcl_runtime_api::GLOBAL_FRAME;
use tcl_runtime_api::guard::{GuardDomain, GuardDomains, GuardError, GuardIdentity, GuardToken};
use tcl_vm::{Commands, VarStore};

const GUARDED_IDENTITY: GuardIdentity = GuardIdentity::new(1, 41);

fn release_profile(name: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_vm::test_support::profile(name)
}

/// The release's own engine and source compiler.
fn release_vm(version: tcl_dialect::TclVersion) -> Vm {
    crate::fixture::interpreter(release_profile(version.dialect_profile_name()))
}

/// Re-select both the actual engine and the logical profile of `name`.
fn select_release(vm: &mut Vm, name: &str) {
    let profile = release_profile(name);
    assert!(vm.set_native_engine_profile(profile), "{name}");
    vm.set_dialect_profile(profile);
    vm.set_compiler(Box::new(
        tcl_codegen::compile_service::BytecodeCompileService::for_profile(profile),
    ));
}

/// [`select_release`] for the child `child`.
fn select_child_release(vm: &mut Vm, child: &str, name: &str) {
    let profile = release_profile(name);
    assert!(vm.set_child_native_engine_profile(child, profile), "{name}");
    assert!(vm.set_child_dialect_profile(child, profile), "{name}");
}

fn compiled_vm() -> Vm {
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_compiler(Box::new(
        tcl_codegen::compile_service::BytecodeCompileService::default(),
    ));
    vm
}

fn eval_value(vm: &mut Vm, script: &str) -> String {
    let completion = vm.eval_source(script).expect("script compiles");
    assert_eq!(completion.code, Code::Ok, "{script}: {completion:?}");
    completion.result.to_str().to_string()
}

fn guarded_builtin(_vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
    Completion::new(Code::Ok, Value::empty(), Value::empty())
}

thread_local! {
    static PROBED_TOKEN: std::cell::Cell<Option<GuardToken>> =
        const { std::cell::Cell::new(None) };
}

mod hidden_commands;
mod host_activation;
mod intrinsic_guards;
mod moved_compile_admission;
mod moved_intrinsic_guards;
mod moved_native_entry_identity;
mod moved_variables;
mod variables;

/// `return -code error -level 0` carries no `-errorcode` in the options a
/// direct call returns, and `catch` then reports C Tcl's default `NONE`
/// (tclsh 8.5–9.1).
#[test]
fn default_c_error_code_stays_private_until_return_options_are_requested() {
    crate::install_surfaces();
    for engine in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let mut vm = crate::fixture::interpreter(release_profile(engine));
        let result = crate::fixture::call(
            &mut vm,
            "return",
            &[
                Value::string("-code"),
                Value::string("error"),
                Value::string("-level"),
                Value::int(0),
                Value::string("BODY"),
            ],
        );
        assert_eq!(result.code, Code::Error, "{engine}");
        assert!(crate::fixture::option(&result.options, "-errorcode").is_none());
        assert_eq!(
            eval_value(
                &mut vm,
                "catch {return -code error -level 0 BODY} m o; dict get $o -errorcode"
            ),
            "NONE",
            "{engine}"
        );
    }
}

/// The default VM is Tcl 9.0.4; selecting iRules' runtime version moves the
/// release globals to 8.4.20.
#[test]
fn runtime_version_threads_into_the_release_globals() {
    crate::install_surfaces();
    let vm = tcl_vm::test_support::native_vm();
    assert_eq!(vm.runtime_version(), tcl_dialect::TclVersion::V9_0);
    assert_eq!(
        vm.get_var("tcl_version").map(|v| v.to_str().to_string()),
        Some("9.0".to_owned())
    );
    assert_eq!(
        vm.get_var("tcl_patchLevel").map(|v| v.to_str().to_string()),
        Some("9.0.4".to_owned())
    );
    let mut vm = tcl_vm::test_support::native_vm();
    vm.set_runtime_version(tcl_dialect::DialectProfile::irules().vm_runtime_version);
    assert_eq!(vm.runtime_version(), tcl_dialect::TclVersion::V8_4);
    assert_eq!(
        vm.get_var("tcl_version").map(|v| v.to_str().to_string()),
        Some("8.4".to_owned())
    );
    assert_eq!(
        vm.get_var("tcl_patchLevel").map(|v| v.to_str().to_string()),
        Some("8.4.20".to_owned())
    );
}

thread_local! {
    static LEVELS: std::cell::RefCell<Vec<(usize, Option<String>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

struct LevelProbe;

impl tcl_vm::NativeCommand for LevelProbe {
    fn invoke(&self, vm: &mut Vm, _args: &[Value]) -> Completion<Value> {
        use tcl_vm::Introspect;
        let level = Introspect::level(vm);
        let argv = Introspect::level_argv(vm, level)
            .unwrap()
            .map(|words| words.to_str().to_string());
        LEVELS.with(|levels| levels.borrow_mut().push((level, argv)));
        Completion::new(Code::Ok, Value::empty(), Value::empty())
    }
}

/// `Introspect::level` and `level_argv` from a host command: the global
/// frame has no invoking words, a procedure frame has its own.
#[test]
fn introspect_level_and_argv() {
    crate::install_surfaces();
    let mut vm = compiled_vm();
    vm.try_register_native_command("probe", Rc::new(LevelProbe))
        .unwrap();
    eval_value(&mut vm, "probe; proc p x {probe}; p x; probe");
    assert_eq!(
        LEVELS.with(std::cell::RefCell::take),
        [(0, None), (1, Some("p x".to_owned())), (0, None)]
    );
}

#[test]
fn commands_dispatch_builtin_and_unknown() {
    use tcl_vm::Commands;
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let c = vm
        .dispatch("list", &[Value::string("a"), Value::string("b c")])
        .unwrap();
    assert_eq!(c.code, Code::Ok);
    assert_eq!(&*c.result.to_str(), "a {b c}");
    let c = vm.dispatch("no_such_command", &[]).unwrap();
    assert_eq!(c.code, Code::Error);
    assert_eq!(
        &*c.result.to_str(),
        "invalid command name \"no_such_command\""
    );
}

/// `Frames::push`, `link` (upvar) and `pop`: writes through the link reach
/// the global, and the link goes with its frame.
#[test]
fn frames_push_pop_current_link() {
    use tcl_runtime_api::GLOBAL_FRAME;
    use tcl_vm::{Frames, VarStore};
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let to_s = |v: Option<Value>| v.map(|v| v.to_str().to_string());
    vm.set(GLOBAL_FRAME, "g", Value::string("orig"));
    let outer = Frames::current(&vm);
    assert_eq!(outer, GLOBAL_FRAME);
    let ns = vm.intern_ns("foo");
    let inner = Frames::push(&mut vm, ns);
    assert_ne!(inner, outer);
    assert_eq!(Frames::current(&vm), inner);
    Frames::link(&mut vm, inner, outer, "gg", "g");
    assert_eq!(to_s(vm.get(inner, "gg")), Some("orig".to_string()));
    vm.set(inner, "gg", Value::string("changed"));
    Frames::pop(&mut vm);
    assert_eq!(Frames::current(&vm), outer);
    assert_eq!(to_s(vm.get(GLOBAL_FRAME, "g")), Some("changed".to_string()));
}

#[test]
fn namespaces_current_and_find_command() {
    use tcl_runtime_api::ROOT_NS;
    use tcl_vm::{Frames, Namespaces};
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    assert_eq!(Namespaces::current(&vm), ROOT_NS);
    let a = Namespaces::find_command(&vm, ROOT_NS, "list").expect("list resolves");
    assert_eq!(a, Namespaces::find_command(&vm, ROOT_NS, "list").unwrap());
    assert_ne!(
        a,
        Namespaces::find_command(&vm, ROOT_NS, "llength").unwrap()
    );
    assert!(Namespaces::find_command(&vm, ROOT_NS, "no_such_command").is_none());
    let foo = vm.intern_ns("foo");
    Frames::push(&mut vm, foo);
    assert_eq!(Namespaces::current(&vm), foo);
    Frames::pop(&mut vm);
    assert_eq!(Namespaces::current(&vm), ROOT_NS);
}

/// `find_command` then `dispatch_id`; an unknown id is an error completion.
#[test]
fn commands_dispatch_id_composes() {
    use tcl_runtime_api::{CommandId, ROOT_NS};
    use tcl_vm::{Commands, Namespaces};
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let id = Namespaces::find_command(&vm, ROOT_NS, "list").expect("list resolves");
    let c = vm
        .dispatch_id(id, &[Value::string("a"), Value::string("b")])
        .unwrap();
    assert_eq!(c.code, Code::Ok);
    assert_eq!(&*c.result.to_str(), "a b");
    let c = vm.dispatch_id(CommandId(9999), &[]).unwrap();
    assert_eq!(c.code, Code::Error);
    assert_eq!(&*c.result.to_str(), "invalid command id");
}

#[test]
fn smoke_eval_canonical_snippet() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    let result = vm
        .eval_expr("21 * 2")
        .expect("canonical expr must evaluate");
    assert_eq!(result.to_str().as_ref(), "42");
}
