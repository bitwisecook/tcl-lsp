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

//! Behaviour tests moved from `tcl-vm`'s `error::tests`.

use crate::prelude::*;

#[test]
fn expression_quotes_follow_selected_native_control_and_level_protocol() {
    crate::install_surfaces();
    for engine in ["tcl9.0", "jim"] {
        let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile(engine));
        let source =
            "\"prefix [return -level 2 -code error -errorcode {X Y} -errorinfo ORIGINAL MESSAGE]\"";
        let completion = vm.try_eval_expr(source).expect("guest quote completion");
        if engine == "jim" {
            assert_eq!(completion.code, Code::Ok);
            assert_eq!(completion.result.string_bytes().as_ref(), b"prefix MESSAGE");
            assert_eq!(
                crate::fixture::option(&completion.options, "-level")
                    .expect("retained level")
                    .as_int()
                    .unwrap(),
                2
            );
        } else {
            assert_eq!(completion.code, Code::Return);
            assert_eq!(completion.result.string_bytes().as_ref(), b"MESSAGE");
            assert_eq!(
                crate::fixture::option(&completion.options, "-errorcode")
                    .unwrap()
                    .string_bytes()
                    .as_ref(),
                b"X Y"
            );
            assert_eq!(
                crate::fixture::option(&completion.options, "-errorinfo")
                    .unwrap()
                    .string_bytes()
                    .as_ref(),
                b"ORIGINAL"
            );
        }
    }
}

#[test]
fn typed_access_refusal_bypasses_catch_and_finally() {
    fn refuse(vm: &mut Vm, _: &[Value]) -> Completion<Value> {
        vm.set_var_bytes(b"reached", Value::int(1))
            .expect("unobserved handler entry marker");
        vm.refuse_host_command("byte refusal".into())
    }
    crate::install_surfaces();
    for source in [
        "catch {byte_refusal} caught; set after 1",
        "try {byte_refusal} on error {m o} {set handled 1} finally {set final 1}; set after 1",
        "after 0 byte_refusal; after 0 {set later 1}; update; set after 1",
    ] {
        let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile("tcl9.0"));
        vm.register("byte_refusal", refuse);
        let refusal = vm.try_eval_source(source).expect_err("host refusal");
        assert!(
            matches!(
                refusal,
                tcl_runtime_api::NativeExecutionError::HostCommandRefusal(_)
            ),
            "{source}: {refusal:?}"
        );
        assert_eq!(
            vm.get_var_bytes(b"reached")
                .expect("actual refusing handler reached")
                .string_bytes()
                .as_ref(),
            b"1"
        );
        for name in ["caught", "handled", "final", "later", "after"] {
            assert!(
                vm.get_var_bytes(name.as_bytes()).is_none(),
                "{source}: {name}"
            );
        }
    }
}

/// The bytes of option `key` in `options`.
fn option_bytes(options: &Value, key: &str) -> Option<Vec<u8>> {
    crate::fixture::option(options, key).map(|value| value.string_bytes().to_vec())
}

/// A host command answering a fixed completion.
struct Fixed(Completion<Value>);

impl tcl_vm::NativeCommand for Fixed {
    fn invoke(&self, _: &mut Vm, _: &[Value]) -> Completion<Value> {
        self.0.clone()
    }
}

/// An error with byte message and error code becomes a completion carrying
/// both bytes; another code keeps its code and message.
#[test]
fn byte_guest_error_and_code_survive_the_completion_boundary() {
    crate::install_surfaces();
    let completion = tcl_vm::TclError::with_error_code(b"message \xff\0tail", b"RAW \xfe\0code")
        .into_completion()
        .unwrap();
    assert_eq!(completion.code, Code::Error);
    assert_eq!(
        completion.result.string_bytes().as_ref(),
        b"message \xff\0tail"
    );
    assert_eq!(
        option_bytes(&completion.options, "-errorcode").as_deref(),
        Some(b"RAW \xfe\0code".as_slice())
    );
    let propagated = tcl_vm::TclError::with_code(b"return \xff", Code::Return)
        .into_completion()
        .unwrap();
    assert_eq!(propagated.code, Code::Return);
    assert_eq!(propagated.result.string_bytes().as_ref(), b"return \xff");
}

/// A host command's abrupt completion reaches its caller with its code,
/// result and options unchanged.
#[test]
fn propagated_guest_completion_retains_original_objects_and_options() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    for code in [
        Code::Return,
        Code::Break,
        Code::Continue,
        Code::Other(7),
        Code::Error,
    ] {
        let options = Value::list(vec![
            Value::string("-code"),
            Value::int(1),
            Value::string("-level"),
            Value::int(2),
            Value::string("-errorcode"),
            Value::from_string_bytes(b"RAW \xfe\0code".as_slice()),
            Value::string("-errorinfo"),
            Value::from_string_bytes(b"original \xff\0info".as_slice()),
            Value::string("-custom"),
            Value::list(vec![Value::int(19)]),
        ]);
        let result = Value::from_string_bytes(b"original \xff\0result".as_slice());
        vm.try_register_native_command(
            "abrupt",
            Rc::new(Fixed(Completion::new(code, result, options))),
        )
        .unwrap();
        let propagated = crate::fixture::call(&mut vm, "abrupt", &[]);
        assert_eq!(propagated.code, code);
        assert_eq!(
            propagated.result.string_bytes().as_ref(),
            b"original \xff\0result"
        );
        for (key, wanted) in [
            ("-errorcode", b"RAW \xfe\0code".as_slice()),
            ("-errorinfo", b"original \xff\0info"),
            ("-custom", b"19"),
        ] {
            assert_eq!(
                option_bytes(&propagated.options, key).as_deref(),
                Some(wanted),
                "{code:?} {key}"
            );
        }
    }
}

/// A command failing with byte message and code, caught: `::errorCode`
/// holds the code and `::errorInfo` starts with the message.
#[test]
fn byte_guest_error_survives_command_logging_and_catch_publication() {
    crate::install_surfaces();
    let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile("tcl9.0"));
    let failure = tcl_vm::TclError::with_error_code(b"guest \xff\0tail", b"RAW \xfe\0code")
        .into_completion()
        .unwrap();
    vm.try_register_native_command("raw_failure", Rc::new(Fixed(failure)))
        .unwrap();
    let caught = crate::fixture::eval(&mut vm, "catch raw_failure");
    assert_eq!(caught.code, Code::Ok);
    assert_eq!(&*caught.result.to_str(), "1");
    assert_eq!(
        vm.get_var("::errorCode").unwrap().string_bytes().as_ref(),
        b"RAW \xfe\0code"
    );
    assert!(
        vm.get_var("::errorInfo")
            .unwrap()
            .string_bytes()
            .starts_with(b"guest \xff\0tail")
    );
}

/// An error completion with no `-errorcode` gets none on its way back
/// from a host command.
#[test]
fn guest_error_receiver_does_not_invent_missing_code_metadata() {
    crate::install_surfaces();
    let mut vm = crate::fixture::core(tcl_vm::test_support::profile("tcl9.0"));
    let completion = Completion::new_error_metadata(
        Code::Error,
        Value::from_string_bytes(b"guest error".as_slice()),
        Value::list(vec![
            Value::string("-code"),
            Value::int(1),
            Value::string("-level"),
            Value::int(0),
        ]),
    );
    vm.try_register_native_command("failing", Rc::new(Fixed(completion)))
        .unwrap();
    let result = crate::fixture::call(&mut vm, "failing", &[]);
    assert_eq!(result.code, Code::Error);
    assert_eq!(result.result.string_bytes().as_ref(), b"guest error");
    assert!(crate::fixture::option(&result.options, "-errorcode").is_none());
}

/// `try ... finally` whose `finally` clause fails and is caught restores
/// the body's error code, in the options and in `::errorCode`
/// (tclsh 8.6.18, 9.0.4 and 9.1.0 answer `1 m RAW RAW`).
fn frozen_error_code(engine: &str) -> String {
    crate::install_surfaces();
    let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile(engine));
    let result = crate::fixture::eval(
        &mut vm,
        "list [catch {try {error m {} RAW} finally {catch {error x {} FINALLY}}} r o] \
             $r [dict get $o -errorcode] $::errorCode",
    );
    assert_eq!(result.code, Code::Ok, "{engine}: {:?}", result.result);
    result.result.to_str().to_string()
}

#[test]
fn frozen_guest_completion_restores_the_same_error_code_object() {
    crate::install_surfaces();
    assert_eq!(frozen_error_code("tcl9.0"), "1 m RAW RAW");
}

#[test]
fn frozen_guest_code_restoration_uses_original_storage_in_six_engines() {
    crate::install_surfaces();
    for engine in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        assert_eq!(frozen_error_code(engine), "1 m RAW RAW", "{engine}");
    }
}

/// A math function's abrupt completion comes out of `expr` with its code,
/// result and options.
#[test]
fn expression_math_function_preserves_complete_abrupt_guest_objects() {
    crate::install_surfaces();
    for code in [
        Code::Return,
        Code::Break,
        Code::Continue,
        Code::Other(7),
        Code::Error,
    ] {
        let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile("tcl9.0"));
        let options = Value::list(vec![
            Value::string("-code"),
            Value::int(1),
            Value::string("-level"),
            Value::int(2),
            Value::string("-errorcode"),
            Value::from_string_bytes(b"MATH \xfe\0code".as_slice()),
            Value::string("-errorinfo"),
            Value::from_string_bytes(b"retained \xff\0info".as_slice()),
            Value::string("-custom"),
            Value::from_string_bytes(b"CUSTOM \xfe".as_slice()),
        ]);
        let result = Value::from_string_bytes(b"math \xff\0result".as_slice());
        vm.register_native_command(
            "::tcl::mathfunc::abrupt",
            Rc::new(Fixed(Completion::new(code, result, options))),
        );
        let completion = vm.try_eval_expr("abrupt()").expect("guest completion");
        assert_eq!(completion.code, code);
        assert_eq!(
            completion.result.string_bytes().as_ref(),
            b"math \xff\0result"
        );
        for (key, wanted) in [
            ("-errorcode", b"MATH \xfe\0code".as_slice()),
            ("-errorinfo", b"retained \xff\0info"),
            ("-custom", b"CUSTOM \xfe"),
        ] {
            assert_eq!(
                option_bytes(&completion.options, key).as_deref(),
                Some(wanted),
                "{code:?} {key}"
            );
        }
    }
}
