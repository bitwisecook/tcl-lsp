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

//! The Tcl event loop for the bytecode VM: `after`, `vwait`, `update`.
//!
//! A minimal but faithful single-threaded event loop, ported from the
//! tree-walking runtime (`runtime/rust/src/cmd_event.rs`). `after` schedules
//! timer and idle events; `vwait` runs the loop until a named variable is
//! written; `update` drains the events that are ready now. Timer events fire in
//! deadline order (then scheduling order); an idle event fires only when no
//! timer is due.
//!
//! This is the scheduler half of the coroutine subsystem ([`crate::cmd_coro`]):
//! `after 0 $coro` schedules a coroutine resume and `vwait`/`update` drives it,
//! the idiomatic way to run a coroutine to completion off the event loop.
//!
//! Event scripts are evaluated at the global level via [`Vm::eval_source`]; a
//! script error is routed to the background-error handler (C's event handlers
//! send errors to `bgerror`) rather than propagating out of `vwait`/`update`.
//!
//! C refs: `tclEvent.c` (`Tcl_DoOneEvent`, `Tcl_AfterObjCmd`, `vwait`),
//! `tclTimer.c`.

use std::ops::ControlFlow;
use std::time::Duration;

use tcl_cmd_core::event::{self, EventInfo, TimerResult};
use tcl_runtime_api::{Code, Completion};

use crate::interp::{VariableWatch, Vm, err, ok};
use crate::value::Value;

pub(crate) type EventQueue = event::EventQueue<String, crate::interp::InterpId>;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("after", cmd_after);
    vm.register("timer", cmd_timer);
    vm.register("vwait", cmd_vwait);
    vm.register("update", cmd_update);
    vm.register(event::DEFAULT_BGERROR_PREFIX, cmd_default_bgerror);
}

/// `after`'s subcommand words, in C table order (`afterSubCmds[]`,
/// `tclTimer.c`). C scans them at flags `0` with a NULL interp, so
/// abbreviations resolve (`in` → `info`, `ca` → `cancel`) but the miss is
/// silent and `after` composes its own sentence.
const AFTER_SUBCOMMANDS: &[&str] = &["cancel", "idle", "info"];

/// `update`'s one option word (`tclCmdIL.c`): `Tcl_GetIndexFromObj(…,
/// "option", 0)`, so `i` abbreviates `idletasks` and a one-entry table's miss
/// is always `bad`, never `ambiguous`.
const UPDATE_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("option", &["idletasks"]);

/// `after ms ?script ...?` / `after idle ?script ...?` /
/// `after cancel id|script` / `after info ?id?`. A bare `after ms` (no script)
/// processes events until `ms` has elapsed (a blocking delay). Multiple script
/// args are joined with spaces as a command prefix (matching C).
fn cmd_after(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(first) = args.first() else {
        return err("wrong # args: should be \"after option ?arg ...?\"");
    };
    let word = first.to_str();
    // C composes this one itself: `Tcl_GetIndexFromObj(NULL, …, afterSubCmds,
    // "", 0, &index)` (`tclTimer.c`) — a *silent* lookup, so a miss falls
    // through to the integer parse and only then to `after`'s own
    // `bad argument …, or an integer` sentence. An `OptionTable` message must
    // never surface here; only the scan is shared. Note `i` is ambiguous
    // (idle/info) and so lands on the integer path, exactly as in tclsh.
    let scanned = tcl_cmd_core::prefix::scan(AFTER_SUBCOMMANDS, word.as_bytes(), false);
    let first = match scanned {
        tcl_cmd_core::prefix::Resolution::Exact(i)
        | tcl_cmd_core::prefix::Resolution::UniquePrefix(i) => AFTER_SUBCOMMANDS[i],
        tcl_cmd_core::prefix::Resolution::Ambiguous | tcl_cmd_core::prefix::Resolution::NoMatch => {
            ""
        }
    };
    match first {
        "idle" => {
            if args.len() < 2 {
                return err("wrong # args: should be \"after idle script ?script ...?\"");
            }
            let script = join_args(&args[1..]);
            vm.keep_folded_lines(&script);
            let id = vm.events.schedule_after(vm.cur_interp(), None, script);
            ok(after_id(id))
        }
        "cancel" => {
            if args.len() < 2 {
                return err("wrong # args: should be \"after cancel id|command\"");
            }
            let script = join_args(&args[1..]);
            let interp = vm.cur_interp();
            vm.events
                .cancel_after(&interp, &script, event::parse_after_id(&script));
            ok(Value::empty())
        }
        "info" => {
            if args.len() > 2 {
                return err("wrong # args: should be \"after info ?id?\"");
            }
            let id = args.get(1).map(Value::to_str);
            report_event_info(vm, vm.events.info(&vm.cur_interp(), id.as_deref(), false))
        }
        _ => {
            // A wide-integer delay, a negative one taken as 0.
            let read = tcl_syntax::value::ValueOps::as_int(vm, &args[0]);
            let ms = match event::after_delay(&word, read, vm.runtime_version()) {
                Ok(ms) => ms,
                Err(error) => return crate::command::completion_from_cmd_error(error),
            };
            let ms = u64::try_from(ms).unwrap_or(0);
            if args.len() == 1 {
                // Bare delay: sleep without processing events.
                return delay(vm, ms);
            }
            let script = join_args(&args[1..]);
            vm.keep_folded_lines(&script);
            let id = vm.events.schedule_after(vm.cur_interp(), Some(ms), script);
            ok(after_id(id))
        }
    }
}

fn cmd_timer(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let interp = vm.cur_interp();
    let result = event::timer(
        &mut vm.events,
        interp,
        args,
        |value| value.to_str().to_string(),
        |value| {
            value.as_int().map_err(|error| {
                if let Some(code) = error.error_code {
                    tcl_cmd_core::CmdError::with_error_code(error.message, code)
                } else {
                    tcl_cmd_core::CmdError::new(error.message)
                }
            })
        },
        |value| value.to_str().to_string(),
    );
    match result {
        Ok(TimerResult::Scheduled(id)) => ok(after_id(id)),
        Ok(TimerResult::Info(info)) => report_event_info(vm, Ok(info)),
        Ok(TimerResult::Sleep(deadline)) => {
            if let Err(error) = event::sleep(deadline, || vm.host().clock().now_micros()) {
                return vm.cmd_error(error);
            }
            ok(Value::empty())
        }
        Ok(TimerResult::Empty) => ok(Value::empty()),
        Err(error) => vm.cmd_error(error),
    }
}

fn report_event_info(
    vm: &Vm,
    result: Result<EventInfo<String>, tcl_cmd_core::CmdError>,
) -> Completion<Value> {
    match result {
        Ok(EventInfo::Ids(ids)) => ok(Value::string(ids)),
        Ok(EventInfo::Callback { script, kind, time }) => {
            let mut parts = vec![Value::string(script), Value::string(kind)];
            parts.extend(time.map(Value::int));
            ok(Value::list(parts))
        }
        Err(error) => vm.cmd_error(error),
    }
}

/// `vwait varName` — run the event loop until the global `varName` is written or
/// unset. Returns (after draining) if no events remain and the variable was not
/// touched, so a missing event source cannot hang.
fn cmd_vwait(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [name] = args else {
        return err("wrong # args: should be \"vwait name\"");
    };
    let watch = match vm.watch_variable(&name.to_str()) {
        Ok(watch) => watch,
        Err(refused) => return refused,
    };
    let result = wait_for_change(vm, &watch);
    vm.unwatch_variable(&watch);
    result
}

fn wait_for_change(vm: &mut Vm, watch: &VariableWatch) -> Completion<Value> {
    while !watch.changed() {
        if vm.events.is_empty() && vm.time_until_limit().is_none() {
            // Nothing left to service and the variable is untouched: C reports
            // "can't wait … would wait forever"; we return so a missing event
            // source does not hang.
            break;
        }
        if let Some(c) = process_one(vm) {
            return c;
        }
        if let Some(exceeded) = vm.check_time_limit() {
            queue_bg_error(vm, exceeded, Some(event::WAIT_FRAME));
            return vm.cmd_error(tcl_cmd_core::interp_limit::wait_error(vm.runtime_version()));
        }
    }
    ok(Value::empty())
}

/// `update` / `update idletasks` — service the events ready now, then return.
/// `idletasks` services *only* idle events (C's `TCL_IDLE_EVENTS` excludes
/// timers).
fn cmd_update(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let idletasks = match args {
        [] => false,
        [a] => match UPDATE_OPTIONS.index_of_str(&a.to_str()) {
            Ok(_) => true,
            Err(e) => return err(e.into_message()),
        },
        _ => return err("wrong # args: should be \"update ?idletasks?\""),
    };
    while run_round(vm, idletasks) {}
    ok(Value::empty())
}

/// Run the callbacks one `Tcl_DoOneEvent` does, sleeping until the earliest
/// timer is due if none is ready yet. Returns `Some(error)` only if the wait
/// fails: handler errors go to `bgerror`.
fn process_one(vm: &mut Vm) -> Option<Completion<Value>> {
    if run_round(vm, false) {
        return None;
    }
    let next = vm.events.next_wait(vm.host().clock().now_micros());
    if let Some(wait) = next.into_iter().chain(vm.time_until_limit()).min() {
        if let Err(error) = event::wait(wait) {
            return Some(vm.cmd_error(error));
        }
        run_round(vm, false);
    }
    None
}

/// Run one round of the callbacks that are ready now, only idle ones if
/// `idletasks`, and tell whether there was one.
fn run_round(vm: &mut Vm, idletasks: bool) -> bool {
    let mut round = if idletasks {
        EventQueue::idle_round()
    } else {
        vm.events.round(vm.host().clock().now_micros())
    };
    let mut ran = false;
    loop {
        let wallclock = vm.host().clock().now_micros();
        let Some(script) = vm.events.next(&mut round, wallclock) else {
            return ran;
        };
        run_event(vm, script);
        ran = true;
    }
}

fn delay(vm: &mut Vm, ms: u64) -> Completion<Value> {
    let waited = event::delay(Duration::from_millis(ms), || match vm.check_time_limit() {
        Some(exceeded) => ControlFlow::Break(exceeded),
        None => ControlFlow::Continue(vm.time_until_limit()),
    });
    match waited {
        Ok(ControlFlow::Continue(())) => ok(Value::empty()),
        Ok(ControlFlow::Break(exceeded)) => exceeded,
        Err(error) => vm.cmd_error(error),
    }
}

fn run_event(
    vm: &mut Vm,
    (interp, callback): (crate::interp::InterpId, event::EventCallback<String>),
) {
    if !vm.interp_alive(interp) {
        return;
    }
    vm.in_interp(interp, |vm| {
        let shift = vm.enter_level(0);
        match callback {
            event::EventCallback::Script(script) => {
                let completion = vm.eval_event_script(&script);
                if !completion.code.is_ok() {
                    queue_bg_error(vm, completion, Some(event::AFTER_SCRIPT_FRAME));
                }
            }
            event::EventCallback::BackgroundErrors => {
                while let Some(completion) = vm.pending.background_errors.next_report() {
                    let code = if vm.interp_alive(interp) {
                        deliver_bg_error(vm, completion)
                    } else {
                        refuse_bg_error(vm, completion)
                    };
                    if code == Code::Break {
                        vm.pending.background_errors.discard();
                        break;
                    }
                }
            }
        }
        vm.leave_level(shift);
    });
}

pub(crate) fn queue_bg_error(
    vm: &mut Vm,
    mut completion: Completion<Value>,
    context: Option<&str>,
) {
    completion.options = match context {
        Some(frame) => vm.traced_options_snapshot(&completion, frame),
        None => vm.completion_options_snapshot(&completion),
    };
    let _ = vm.take_error_info();
    if vm.pending.background_errors.push(completion) {
        vm.events.schedule_background_errors(vm.cur_interp());
    }
}

/// The handler's words for one report.
fn handler_words(vm: &Vm, completion: Completion<Value>) -> Vec<Value> {
    let mut words = vm
        .bgerror_handler()
        .as_list()
        .expect("validated background-error prefix")
        .to_vec();
    words.extend([completion.result, completion.options]);
    words
}

fn deliver_bg_error(vm: &mut Vm, completion: Completion<Value>) -> Code {
    if !vm.runtime_version().has_return_options_dictionary() {
        let info = crate::command::opt_get(&completion.options, "-errorinfo");
        let code = crate::command::opt_get(&completion.options, "-errorcode");
        publish_report(vm, info.as_ref(), code.as_ref());
        return invoke_bgerror(vm, completion.result);
    }
    let words = handler_words(vm, completion);
    let result = vm.invoke_command(&words[0].to_str(), &words[1..]);
    if result.code == Code::Error {
        report_handler_error(vm, words, &result.result);
    } else {
        let _ = vm.take_error_info();
    }
    result.code
}

/// Report a completion whose interpreter an earlier report's handler deleted.
fn refuse_bg_error(vm: &mut Vm, completion: Completion<Value>) -> Code {
    if vm.runtime_version().has_return_options_dictionary() {
        let words = handler_words(vm, completion);
        report_handler_error(vm, words, &Value::string(event::DELETED_INTERPRETER));
    }
    Code::Error
}

/// Write a failed handler's trace to stderr, naming the call that ran it.
fn report_handler_error(vm: &mut Vm, words: Vec<Value>, message: &Value) {
    vm.log_command_info(&Value::list(words).to_str(), &message.to_str(), 1);
    let info = vm.take_error_info().unwrap_or_default();
    if !vm.is_safe() {
        vm.report_stderr_text(&format!("error in background error handler:\n{info}"));
    }
}

fn publish_report(vm: &mut Vm, info: Option<&Value>, code: Option<&Value>) {
    if let Some(info) = info {
        vm.publish_error_info(&info.to_str());
    }
    if let Some(code) = code {
        vm.publish_error_code(code);
    }
}

/// `::tcl::Bgerror msg options`: publish the error variables and hand the
/// message to the script's `bgerror`.
fn cmd_default_bgerror(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    use crate::command::opt_get;
    let [message, options] = args else {
        return crate::interp::err_wrong_args("::tcl::Bgerror msg options");
    };
    let release = vm.runtime_version();
    let completion = event::BackgroundCompletion::read(
        opt_get(options, "-level"),
        opt_get(options, "-code"),
        release,
        |value| tcl_cmd_core::index::read_c_int(vm, &value, release),
    );
    let completion = match completion {
        Ok(Some(completion)) => completion,
        Ok(None) => return ok(Value::empty()),
        Err(error) => return crate::command::completion_from_cmd_error(error),
    };
    let replacement = completion.replacement_message();
    let info = opt_get(options, "-errorinfo").map(|info| match &replacement {
        Some(text) => Value::string(format!("{text}{}", info.to_str())),
        None => info,
    });
    publish_report(vm, info.as_ref(), opt_get(options, "-errorcode").as_ref());
    let message = replacement.map_or_else(|| message.clone(), Value::string);
    let shift = vm.enter_level(0);
    let code = invoke_bgerror(vm, message);
    vm.leave_level(shift);
    Completion::new(code, Value::empty(), Value::empty())
}

/// Call the script's `bgerror`. One that fails is answered by a safe
/// interpreter's hidden `bgerror`, and otherwise reported to stderr.
fn invoke_bgerror(vm: &mut Vm, message: Value) -> Code {
    let result = vm.invoke_command("::bgerror", std::slice::from_ref(&message));
    let _ = vm.take_error_info();
    if result.code != Code::Error {
        return result.code;
    }
    if vm.is_safe() {
        let _ = vm.invoke_hidden_in_child("", "bgerror", &[message], None);
        let _ = vm.take_error_info();
    } else if vm.lookup_command("::bgerror").is_some() {
        vm.report_stderr_text(&format!(
            "bgerror failed to handle background error.\n    Original error: {}\n    Error in bgerror: {}",
            message.to_str(),
            result.result.to_str()
        ));
    } else if let Some(info) = vm.get_var("::errorInfo") {
        vm.report_stderr_text(&info.to_str());
    }
    Code::Ok
}

/// Join the script words with single spaces (a command *prefix*, exactly as C's
/// `after`/`Tcl_ConcatObj` does — NOT list-quoted, so `after 0 {set x 1}` runs
/// the body `set x 1`, and `after 0 puts hi` runs `puts hi`).
fn join_args(args: &[Value]) -> String {
    args.iter()
        .map(|v| v.to_str().to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The `after#<id>` token C returns for a scheduled event.
fn after_id(id: u64) -> Value {
    Value::string(event::after_id(id))
}
