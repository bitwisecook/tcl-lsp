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

use crate::support::{embedded_session, install_surfaces};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use tcl_irule_test::{LiveSession, SessionError};
use tcl_registry::f5::evidence::BigIpBuild;
use tcl_runtime_api::Completion;
use tcl_syntax::list::list_element;
use tcl_vm::{Code, NativeCommand, Value, Vm};

#[path = "live/expr_grouping.rs"]
mod expr_grouping;
#[path = "live/lifecycle.rs"]
mod lifecycle;
#[path = "live/rules.rs"]
mod rules;
#[path = "live/workers.rs"]
mod workers;

struct InitPolicyObserver(Rc<RefCell<Vec<Option<tcl_syntax::naming::NamePolicyProtocol>>>>);

impl NativeCommand for InitPolicyObserver {
    fn invoke(&self, vm: &mut Vm, args: &[Value]) -> Completion<Value> {
        if !args.is_empty() {
            return vm
                .refuse_host_command("initialization policy observer takes no arguments".into());
        }
        self.0.borrow_mut().push(vm.name_policy_protocol());
        Completion::new(Code::Ok, Value::empty(), Value::empty())
    }
}

/// The framework's final host initialization: a script run by the selected
/// native host, with the exit and error settlement `LiveSession::eval` applies.
fn eval_final_host_initialization(
    session: &mut LiveSession,
    script: &str,
) -> Result<String, String> {
    let result = session.vm_mut().try_eval_native_host_source(script);
    if let Some(code) = session.vm_mut().take_exit() {
        return Err(format!("script called exit {code}"));
    }
    let completion = result.map_err(|error| format!("{error:?}"))?;
    let text = String::from_utf8_lossy(completion.result.string_bytes().as_ref()).into_owned();
    if completion.code == Code::Error {
        Err(text)
    } else {
        Ok(text)
    }
}

#[test]
fn native_framework_initialization_restores_f5_policy_after_success_and_error() {
    let mut session = LiveSession::new(&lib_dir()).expect("session");
    let before = session.vm_mut().name_policy_protocol();
    assert_eq!(
        before,
        Some(tcl_syntax::naming::NamePolicyProtocol::authored_tcl(
            tcl_dialect::TclVersion::V8_4
        ))
    );
    assert_eq!(session.vm_mut().dialect_profile().name, "f5-irules");
    let host = tcl_registry::model::ingress::resolve_environment("tcl9.1").analyser_profile();
    let point = tcl_native_model::InvocationDialect::of_profile(host)
        .execution_point()
        .unwrap();
    let host_policy = tcl_syntax::naming::NamePolicyProtocol::for_native_point(point);
    assert!(host_policy.is_some());
    assert_ne!(before, host_policy);
    let observed = Rc::new(RefCell::new(Vec::new()));
    session.vm_mut().register_native_command(
        "::tmm::_native_init_policy_probe",
        Rc::new(InitPolicyObserver(Rc::clone(&observed))),
    );
    eval_final_host_initialization(&mut session, "::tmm::_native_init_policy_probe").unwrap();
    assert_eq!(observed.borrow().as_slice(), &[host_policy]);
    assert_eq!(session.vm_mut().name_policy_protocol(), before);
    assert_eq!(session.vm_mut().dialect_profile().name, "f5-irules");
    let error = eval_final_host_initialization(
        &mut session,
        "::tmm::_native_init_policy_probe; error EXPECTED_NATIVE_INIT_FAILURE",
    )
    .unwrap_err();
    assert_eq!(error, "EXPECTED_NATIVE_INIT_FAILURE");
    assert_eq!(observed.borrow().as_slice(), &[host_policy, host_policy]);
    assert_eq!(session.vm_mut().name_policy_protocol(), before);
    assert_eq!(session.vm_mut().dialect_profile().name, "f5-irules");
    // The framework blocks public exit and retains the actual host worker.
    let blocked_exit = eval_final_host_initialization(&mut session, "exit 7").unwrap_err();
    assert_eq!(blocked_exit, "invalid command name \"exit\"");
    assert!(session.vm_mut().take_exit().is_none());
    assert_eq!(session.vm_mut().name_policy_protocol(), before);
    let exit = eval_final_host_initialization(
        &mut session,
        "::tmm::_native_init_policy_probe; ::tmm::_orig_exit 7",
    )
    .unwrap_err();
    assert!(
        exit == "script called exit 7",
        "unexpected final host initialization exit settlement: {exit:?}"
    );
    assert!(session.vm_mut().take_exit().is_none());
    assert_eq!(
        observed.borrow().as_slice(),
        &[host_policy, host_policy, host_policy]
    );
    assert_eq!(session.vm_mut().name_policy_protocol(), before);
    assert_eq!(session.vm_mut().dialect_profile().name, "f5-irules");
}

#[test]
fn measured_event_names_enter_the_actual_connection_frame_and_restore_policy() {
    let mut session = LiveSession::new(&lib_dir()).expect("session");
    let baseline = session.vm_mut().execution_name_policy();
    assert!(session.set_measured_event_name_build(Some(BigIpBuild::MEASURED_21_1_0_1)));
    session.eval("::itest::_execute_event_body HTTP_REQUEST {set {__tcl_lsp_2286_r2286m_nul_A\0B} counted}").expect("counted event write");
    assert_eq!(
        session
            .eval(
                "::itest::_execute_event_body HTTP_REQUEST {set {__tcl_lsp_2286_r2286m_nul_A\0B}}"
            )
            .expect("same connection read"),
        "0 counted {}"
    );
    assert_eq!(session.vm_mut().execution_name_policy(), baseline);
    let failed = session
        .eval("::itest::_execute_event_body HTTP_REQUEST {error EXPECTED}")
        .expect("guest error completion");
    assert!(failed.starts_with("1 EXPECTED"));
    assert_eq!(session.vm_mut().execution_name_policy(), baseline);
    assert!(session.set_measured_event_name_build(None));
    assert_eq!(session.vm_mut().execution_name_policy(), baseline);
}

#[test]
fn completion_api_preserves_guest_bytes_before_text_projection() {
    fn byte_error(_: &mut Vm, _: &[tcl_vm::Value]) -> Completion<tcl_vm::Value> {
        Completion::new(
            Code::Error,
            tcl_vm::Value::from_string_bytes(&b"guest \xff\0tail"[..]),
            tcl_vm::Value::list(vec![
                tcl_vm::Value::string("-errorcode"),
                tcl_vm::Value::from_string_bytes(&b"RAW \xfe\0code"[..]),
            ]),
        )
    }
    let mut session = LiveSession::new(&lib_dir()).expect("session");
    session.vm_mut().register("byte_error", byte_error);
    let completion = session.eval_completion("byte_error").unwrap();
    assert_eq!(completion.code, Code::Error);
    assert_eq!(
        completion.result.string_bytes().as_ref(),
        b"guest \xff\0tail"
    );
    let options = completion.options.as_list().unwrap();
    let error_code = options
        .as_chunks::<2>()
        .0
        .iter()
        .find(|pair| pair[0].string_bytes().as_ref() == b"-errorcode")
        .expect("original error code");
    assert_eq!(error_code[1].string_bytes().as_ref(), b"RAW \xfe\0code");
    assert!(matches!(
        session.eval("byte_error"),
        Err(SessionError::Projection(_))
    ));
}

/// The in-crate orchestrator Tcl directory (the source the binary also
/// embeds via `embedded.rs`).
fn lib_dir() -> PathBuf {
    install_surfaces();
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tcl-irule-test/tcl")
        .canonicalize()
        .expect("orchestrator tcl dir")
}

#[test]
fn native_completion_capabilities_do_not_expand_the_user_grammar() {
    let mut session = LiveSession::new(&lib_dir()).unwrap();
    assert_eq!(
        session
            .eval("::tmm::_host_catch {set x 7} result options")
            .unwrap(),
        "0"
    );
    assert_eq!(
        session
            .eval("catch {catch {set x 8} result options} message; set message")
            .unwrap(),
        "wrong # args: should be \"catch command ?varName?\""
    );
    assert_eq!(
        session
            .eval("catch {return -options {-code 0 -level 0} ok} message; set message")
            .unwrap(),
        "bad option \"-options\": must be -code, -errorcode, or -errorinfo"
    );
    session
        .eval("::orch::configure_tests -tmm_count 2")
        .unwrap();
    session.load_irule("when HTTP_REQUEST {catch {catch {set x 1} result options} message; set static::message $message}").unwrap();
    for worker in 0..2 {
        session
            .eval(&format!("::orch::tmm_select {worker}"))
            .unwrap();
        session.fire_event("HTTP_REQUEST").unwrap();
        assert_eq!(
            session
                .eval(&format!("::orch::tmm_get_static {worker} message"))
                .unwrap(),
            "wrong # args: should be \"catch command ?varName?\""
        );
    }
}

/// Return a session to a clean slate before the next scenario in the same
/// `#[test]` runs.
///
/// `::orch::reset` is the very primitive `::orch::test` runs before every
/// test body: it clears the whole `::state::*` tree (pools, data-groups,
/// LB selection, HTTP request/response state, captured logs, `static::`
/// variables), the loaded iRule (`::itest::clear_irule`) and the recorded
/// decisions (`::itest::reset_decisions`). `::orch::configure` is *not*
/// covered by it — the config array persists — so the profile stack is
/// re-applied here and each scenario starts from the same footing.
fn scenario(s: &mut LiveSession) {
    s.eval("::orch::reset").expect("scenario reset");
    s.eval("::orch::configure -profiles {TCP HTTP}")
        .expect("scenario profiles");
}

/// Run the load-time rewrite (`rewrite_irule_source`) over one source
/// string and return what it produced.
fn rewrite(s: &mut LiveSession, source: &str) -> String {
    s.eval(&format!(
        "::tmm::expr_ops::rewrite_irule_source {}",
        list_element(source)
    ))
    .expect("rewrite_irule_source")
}

/// BIG-IP 21.1 groups every prefix operator tighter than a custom comparison
/// (`docs/design/f5/bigip-irule-parser-measurements.md`, section 4a). Split
/// out of the word-boolean test only to keep that function under clippy's
/// line cap; it runs in the same session.
fn prefix_operators_bind_tighter_than_a_custom_comparison(s: &mut LiveSession) {
    for (expression, answer) in expr_grouping::GROUPINGS {
        assert_eq!(
            s.eval(&format!("expr {{{expression}}}")).unwrap(),
            answer,
            "{expression}"
        );
    }
    for operator in ["!", "-", "+"] {
        for expression in [
            format!("{operator} \"abc\" contains \"a\""),
            format!("({operator} \"abc\") contains \"a\""),
        ] {
            match s.eval(&format!("expr {{{expression}}}")) {
                Err(SessionError::Eval(m)) => assert!(
                    m.contains(&format!(
                        "can't use non-numeric string as operand of \"{operator}\""
                    )),
                    "{expression}: {m}"
                ),
                other => panic!("{expression} takes a string operand: {other:?}"),
            }
        }
    }

    // The same grouping where the iRule source is rewritten at load.
    scenario(s);
    s.eval("::orch::add_pool api_pool {10.0.1.1:8080}").unwrap();
    s.load_irule("when HTTP_REQUEST {\n  if { ~ 1 contains \"2\" } {\n    pool api_pool\n  }\n}")
        .unwrap();
    s.run_http_request("-host api.example.com -uri /v1/users")
        .unwrap();
    assert_eq!(s.pool_selected().unwrap(), "api_pool");

    s.eval("set ::u /v1/users").unwrap();
    // The neighbouring shapes keep their plain-Tcl grouping.
    assert_eq!(
        s.eval("expr {not 0}").unwrap(),
        "1",
        "a bare `not` must still evaluate"
    );
    s.eval("set ::nx 0").unwrap();
    s.eval("set ::ny 1").unwrap();
    assert_eq!(
        s.eval("expr {not $nx and $ny}").unwrap(),
        "1",
        "`not X and Y` is measured (`and` is 6/7, below any unary) and must still evaluate"
    );
    assert_eq!(
        s.eval("expr {not ($u starts_with \"/skip\")}").unwrap(),
        "1",
        "parenthesising the operand names the grouping and must be accepted"
    );
    assert_eq!(
        s.eval("expr {$u starts_with \"/v1\"}").unwrap(),
        "1",
        "the custom comparison itself must still rewrite: the machinery fires"
    );
}

struct OpaqueResult;

impl NativeCommand for OpaqueResult {
    fn invoke(&self, _: &mut Vm, _: &[Value]) -> Completion<Value> {
        Completion::new(
            Code::Ok,
            Value::from_string_bytes(b"\xff".as_slice()),
            Value::empty(),
        )
    }
}

struct EarlierHost;

impl NativeCommand for EarlierHost {
    fn invoke(&self, vm: &mut Vm, _: &[Value]) -> Completion<Value> {
        vm.refuse_host_command("original live evaluation Host".into())
    }
}
