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

//! `after`, `vwait` and `update` over the queue every interpreter of a VM
//! shares, and the background errors its callbacks report.

use crate::interp::{InterpId, Vm, err, ok};
use crate::value::Value;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use tcl_cmd_core::ensemble::select_subcommand;
use tcl_cmd_core::event::{
    Deadline, EventCallback, EventKind, EventTime, EventTrigger, TIMER_SUBCOMMANDS, TimerCall,
};
use tcl_native_model::native_event::{NativeEventProtocol, NativeEventWait};
use tcl_runtime_api::native_variable_trace::{
    NativeVariableObserver, NativeVariableTraceAccess, NativeVariableTraceOperation,
};
use tcl_runtime_api::{Code, Completion};
use tcl_syntax::value::{ValueError, ValueOps};

pub(crate) type EventQueue = tcl_cmd_core::event::EventQueue<Value, InterpId>;
pub(crate) type BackgroundErrors = tcl_cmd_core::event::BackgroundErrors<BackgroundReport>;
pub(crate) fn register(vm: &mut Vm) {
    vm.register_stock_builtin("after", cmd_after);
    vm.register_stock_builtin("timer", cmd_timer);
    vm.register_stock_builtin("vwait", cmd_vwait);
    vm.register_stock_builtin("update", cmd_update);
}
fn selected(vm: &mut Vm) -> Result<NativeEventProtocol, Completion<Value>> {
    vm.actual_native_invocation_dialect()
        .native_event_protocol()
        .ok_or_else(|| {
            failure(
                vm,
                ValueError::CommandProtocolUnavailable("native event purpose"),
            )
        })
}
fn failure(vm: &mut Vm, error: ValueError) -> Completion<Value> {
    crate::command::completion_from_cmd_error(vm, error.into())
}
fn wrong(vm: &mut Vm, usage: &str) -> Completion<Value> {
    crate::command::native_wrong_arguments_message(vm, usage)
}
fn now(vm: &Vm) -> EventTime {
    EventTime::read(vm.host_rc().clock())
}
/// The deadline `delay` from now, where the release can represent it.
fn deadline(
    vm: &mut Vm,
    p: NativeEventProtocol,
    delay: Duration,
) -> Result<Deadline, Completion<Value>> {
    let now = now(vm);
    if p.refuses_distant_deadline() {
        Deadline::checked_after(now, delay)
            .map_err(|error| crate::command::completion_from_cmd_error(vm, error))
    } else {
        Ok(Deadline::after(now, delay))
    }
}
fn script(vm: &mut Vm, p: NativeEventProtocol, args: &[Value]) -> Result<Value, Completion<Value>> {
    if p.retains_single_script() && args.len() == 1 {
        return Ok(args[0].clone().into_native_reference());
    }
    tcl_cmd_core::list::concat_selected(vm, args)
        .map(Value::into_native_reference)
        .map_err(|e| crate::command::completion_from_cmd_error(vm, e))
}
fn numeric(vm: &mut Vm, p: NativeEventProtocol, original: &Value) -> Result<Duration, ValueError> {
    let ops = crate::interp::native_numeric_ops::OriginalNumericOps::entered_value(vm)?;
    if let Some(ms) = p.cached_number_ms(&original.native_object_snapshot()) {
        ops.current_value()?;
        return Ok(Duration::from_millis(ms));
    }
    let value = ops.getter_value(original, p.number_kind())?;
    if p.number_kind() == tcl_syntax::scalar_getter::NativeScalarGetterKind::Double {
        let tcl_syntax::scalar_getter::NativeScalarGetterValue::Double(value) = value else {
            return Err(ValueError::ScalarNumericInputUnavailable);
        };
        ops.current_value()?;
        return Duration::try_from_secs_f64(value.max(0.0) / 1000.0)
            .map_err(|_| ValueError::CommandProtocolUnavailable("host timer capacity"));
    }
    let tcl_syntax::scalar_getter::NativeScalarGetterValue::Wide(ms) = value else {
        return Err(ValueError::ScalarNumericInputUnavailable);
    };
    ops.current_value()?;
    Ok(Duration::from_millis(u64::try_from(ms).unwrap_or(0)))
}

fn option(vm: &mut Vm, p: NativeEventProtocol, first: &Value) -> Result<Option<usize>, ValueError> {
    let table = tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(
        p.after_options(),
    );
    if p.after_options_exact() {
        vm.native_jim_enum_from_original_checked(
            first,
            &table,
            tcl_native_model::native_jim_enum::NativeJimEnumFlags::options(true),
            Some(b"argument"),
        )
        .map(Result::ok)
    } else {
        vm.native_index_from_original_checked(first, &table, false, "argument")
            .map(Result::ok)
    }
}
fn after_miss(vm: &mut Vm, p: NativeEventProtocol, first: &Value) -> Completion<Value> {
    if p.after_options_exact() {
        return match vm.native_static_option_index_checked(
            first,
            p.after_options(),
            true,
            "argument",
        ) {
            Err(e) => crate::command::completion_from_cmd_error(vm, e),
            Ok(_) => unreachable!("prior enum miss"),
        };
    }
    let bytes = match vm.native_string_bytes(first) {
        Ok(b) => b,
        Err(e) => return failure(vm, e),
    };
    let mut details =
        tcl_cmd_core::CmdError::new_bytes(p.after_miss_message(&bytes).expect("C after miss"))
            .into_byte_details();
    details.error_code =
        tcl_cmd_core::CmdErrorCodeUpdate::Set(p.after_miss_code(&bytes).expect("C after code"));
    crate::command::completion_from_cmd_error(
        vm,
        tcl_cmd_core::CmdError::from_byte_details(details),
    )
}
fn cmd_after(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some(first) = args.first() else {
        return wrong(vm, "wrong # args: should be \"after option ?arg ...?\"");
    };
    let p = match selected(vm) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let object = first.native_object_snapshot();
    let first_byte = if p.number_kind() == tcl_syntax::scalar_getter::NativeScalarGetterKind::Int
        && !matches!(
            object.cache,
            tcl_syntax::native_object::NativeObjectCacheSnapshot::Numeric(_)
        ) {
        match vm.native_string_bytes(first) {
            Ok(b) => b.first().copied(),
            Err(e) => return failure(vm, e),
        }
    } else {
        None
    };
    let numeric_first = p.number_before_options(&object, first_byte);
    let mut delay = None;
    let member = if numeric_first {
        match numeric(vm, p, first) {
            Ok(ms) => {
                delay = Some(ms);
                None
            }
            Err(e) if e.native_access_refusal().is_some() || p.reports_number_error() => {
                return failure(vm, e);
            }
            Err(_) => match option(vm, p, first) {
                Ok(i) => i,
                Err(e) => return failure(vm, e),
            },
        }
    } else {
        match option(vm, p, first) {
            Ok(Some(i)) => Some(i),
            Ok(None) => match numeric(vm, p, first) {
                Ok(ms) => {
                    delay = Some(ms);
                    None
                }
                Err(e) if e.native_access_refusal().is_some() => return failure(vm, e),
                Err(_) => return after_miss(vm, p, first),
            },
            Err(e) => return failure(vm, e),
        }
    };
    if let Some(ms) = delay {
        let deadline = match deadline(vm, p, ms) {
            Ok(deadline) => deadline,
            Err(completion) => return completion,
        };
        if args.len() == 1 {
            let now = std::time::Instant::now();
            let end = now
                .checked_add(ms)
                .unwrap_or_else(|| now + Duration::from_secs(u64::from(u32::MAX)));
            return vm
                .sleep_within_limit(end)
                .unwrap_or_else(|| ok(Value::empty()));
        }
        let reported = if ms.is_zero() && p.zero_timer_reports_idle() {
            EventKind::Idle
        } else {
            EventKind::Timer
        };
        return schedule(vm, p, &args[1..], EventTrigger::At(deadline), reported);
    }
    let Some(member) = member else {
        return after_miss(vm, p, first);
    };
    match p.after_options()[member] {
        "idle" => {
            if args.len() < 2 {
                return wrong(
                    vm,
                    "wrong # args: should be \"after idle script ?script ...?\"",
                );
            }
            let trigger = if p.idle_is_timer() {
                EventTrigger::At(Deadline::after(now(vm), Duration::ZERO))
            } else {
                EventTrigger::Idle
            };
            schedule(vm, p, &args[1..], trigger, EventKind::Idle)
        }
        "cancel" => cancel(vm, p, &args[1..]),
        "info" => match &args[1..] {
            [] => info(vm, p, None, false),
            [id] => info(vm, p, Some(id), false),
            _ => wrong(vm, "wrong # args: should be \"after info ?id?\""),
        },
        _ => unreachable!("selected after table"),
    }
}
fn schedule(
    vm: &mut Vm,
    p: NativeEventProtocol,
    args: &[Value],
    trigger: EventTrigger,
    reported: EventKind,
) -> Completion<Value> {
    let original = match script(vm, p, args) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let owner = vm.cur_interp();
    let id = vm
        .events
        .push(owner, p.first_id(), trigger, reported, original);
    ok(Value::string(format!("after#{id}")))
}
fn after_id(p: NativeEventProtocol, bytes: &[u8]) -> Result<Option<u64>, ValueError> {
    p.after_id(
        bytes,
        tcl_runtime_api::native_hash_abi::supported_backend_array_search_abi(),
    )
}
fn cancel(vm: &mut Vm, p: NativeEventProtocol, args: &[Value]) -> Completion<Value> {
    let Some(first) = args.first() else {
        return wrong(vm, "wrong # args: should be \"after cancel id|command\"");
    };
    let owner = vm.cur_interp();
    let mut id = None;
    if p.cancel_id_first() {
        let bytes = match vm.native_string_bytes(first) {
            Ok(b) => b,
            Err(e) => return failure(vm, e),
        };
        id = match after_id(p, &bytes) {
            Ok(id) => id.filter(|id| *id > 0),
            Err(error) => return failure(vm, error),
        };
    }
    if id.is_none() {
        let original = match script(vm, p, args) {
            Ok(s) => s,
            Err(c) => return c,
        };
        let bytes = match vm.native_string_bytes(&original) {
            Ok(b) => b,
            Err(e) => return failure(vm, e),
        };
        for candidate in vm.events.ids(&owner, p.deadline_order()) {
            let Some((s, _)) = vm.events.script(&owner, candidate) else {
                continue;
            };
            let s = s.clone();
            let other = match vm.native_string_bytes(&s) {
                Ok(b) => b,
                Err(e) => return failure(vm, e),
            };
            if bytes == other {
                id = Some(candidate);
                break;
            }
        }
        if id.is_none() && !p.cancel_id_first() {
            id = match after_id(p, &bytes) {
                Ok(id) => id,
                Err(error) => return failure(vm, error),
            };
        }
    }
    if let Some(id) = id {
        let deadline = vm.events.deadline(&owner, id);
        let cancelled = vm.events.cancel(&owner, id);
        if p.cancel_id_first()
            && cancelled.is_some()
            && let Some(deadline) = deadline
        {
            let remaining = deadline.remaining(now(vm));
            return ok(Value::int(
                i64::try_from(remaining.as_micros()).expect("selected Jim event deadline"),
            ));
        }
    }
    ok(Value::empty())
}
/// Tcl 9.1's `timer`, over the queue `after` uses.
fn cmd_timer(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let p = match selected(vm) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let command = crate::command::invoked_usage_name(vm, "timer");
    let word = args.first().map(Value::to_str);
    let now = now(vm);
    let call = select_subcommand(&command, TIMER_SUBCOMMANDS, word.as_deref()).and_then(|sub| {
        tcl_cmd_core::event::timer(vm, &format!("{command} {sub}"), sub, &args[1..], now)
    });
    match call {
        Ok(TimerCall::Schedule(trigger, script)) => {
            let reported = match trigger {
                EventTrigger::At(_) => EventKind::Timer,
                EventTrigger::Idle => EventKind::Idle,
            };
            schedule(vm, p, &[script], trigger, reported)
        }
        Ok(TimerCall::Cancel(id)) => {
            let id = match event_id(vm, p, &id) {
                Ok((_, id)) => id,
                Err(error) => return failure(vm, error),
            };
            if let Some(id) = id {
                let owner = vm.cur_interp();
                vm.events.cancel(&owner, id);
            }
            ok(Value::empty())
        }
        Ok(TimerCall::Info(id)) => info(vm, p, id.as_ref(), true),
        Ok(TimerCall::Sleep(deadline)) => {
            tcl_cmd_core::event::sleep_until(deadline, vm.host_rc().clock());
            ok(Value::empty())
        }
        Err(error) => crate::command::completion_from_cmd_error(vm, error),
    }
}
/// The bytes of an event identifier, and the identifier they spell.
fn event_id(
    vm: &mut Vm,
    p: NativeEventProtocol,
    original: &Value,
) -> Result<(Rc<[u8]>, Option<u64>), ValueError> {
    let bytes = vm.native_string_bytes(original)?;
    let id = after_id(p, &bytes)?;
    Ok((bytes, id))
}
/// `after info`, or `timer info` where `timer` asks which clock an event is on.
fn info(vm: &mut Vm, p: NativeEventProtocol, id: Option<&Value>, timer: bool) -> Completion<Value> {
    let owner = vm.cur_interp();
    let Some(original) = id else {
        let values = vm
            .events
            .ids(&owner, p.deadline_order())
            .into_iter()
            .map(|i| Value::string(format!("after#{i}")))
            .collect();
        return ok(vm.new_list(values));
    };
    let (bytes, id) = match event_id(vm, p, original) {
        Ok(event) => event,
        Err(error) => return failure(vm, error),
    };
    if let Some(id) = id
        && let Some((script, kind)) = vm.events.script(&owner, id)
    {
        let script = script.clone();
        let deadline = vm.events.deadline(&owner, id).filter(|_| timer);
        let mut words = vec![script];
        match (kind, deadline) {
            (EventKind::Idle, _) => words.push(Value::string("idle")),
            (EventKind::Timer, None) => words.push(Value::string("timer")),
            (EventKind::Timer, Some(Deadline::Monotonic { micros, .. })) => {
                words.extend([Value::string("monotonic"), Value::int(micros)]);
            }
            (EventKind::Timer, Some(Deadline::Wallclock(micros))) => {
                words.extend([Value::string("wallclock"), Value::int(micros)]);
            }
        }
        return ok(vm.new_list(words));
    }
    let reported = tcl_core_types::c_string_extent(&bytes);
    let mut message = b"event \"".to_vec();
    message.extend_from_slice(reported);
    message.extend_from_slice(b"\" doesn't exist");
    let mut detail = tcl_cmd_core::CmdError::new_bytes(message).into_byte_details();
    if let Some(code) = p.missing_event_code(&bytes) {
        detail.error_code = tcl_cmd_core::CmdErrorCodeUpdate::Set(code);
    }
    crate::command::completion_from_cmd_error(vm, tcl_cmd_core::CmdError::from_byte_details(detail))
}
struct WaitFlag(Rc<Cell<bool>>);
impl NativeVariableObserver<Vm> for WaitFlag {
    type Error = tcl_cmd_core::CmdError;
    fn observe(&self, _: &mut Vm, _: NativeVariableTraceAccess<'_>) -> Result<(), Self::Error> {
        self.0.set(true);
        Ok(())
    }
}
fn cmd_vwait(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    // Implementation contract: naming.event.original-vwait-operand-boundaries
    // docs/design/analysis/name-resolution-proofs/event-original-vwait-operand-boundaries.md
    let p = match selected(vm) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let form = match p
        .vwait()
        .form(args.len(), |index| vm.native_string_bytes(&args[index]))
    {
        Ok(form) => form,
        Err(error) => return failure(vm, error),
    };
    match form {
        tcl_native_model::native_vwait::NativeVwaitForm::Basic => {}
        tcl_native_model::native_vwait::NativeVwaitForm::Extended => {
            return failure(
                vm,
                ValueError::CommandProtocolUnavailable("extended native vwait grammar"),
            );
        }
        tcl_native_model::native_vwait::NativeVwaitForm::WrongArity => {
            return wrong(vm, p.vwait().wrong_arguments());
        }
    }
    let original = &args[0];
    if p.wait() == NativeEventWait::GlobalValueComparison {
        return jim_wait(vm, original);
    }
    let flag = Rc::new(Cell::new(false));
    let token = match vm.with_event_global_frame(|vm| {
        vm.add_native_variable_observer(
            original,
            &[
                NativeVariableTraceOperation::Write,
                NativeVariableTraceOperation::Unset,
            ],
            Rc::new(WaitFlag(flag.clone())),
        )
    }) {
        Ok(t) => t,
        Err(c) => return c,
    };
    let mut completion = None;
    while !flag.get() {
        if vm.events.is_empty() && !vm.thread.awaits_reply() && vm.time_until_limit().is_none() {
            completion = Some(failure(
                vm,
                ValueError::CommandProtocolUnavailable("host event-source inventory"),
            ));
            break;
        }
        process_one(vm);
        if let Some(c) = vm.refused_completion() {
            completion = Some(c);
            break;
        }
        if let Some(exceeded) = vm.check_time_limit() {
            queue_background_error(vm, exceeded, Some(b"\n    (while waiting for event)"));
            let error = tcl_cmd_core::interp_limit::wait_error(vm.runtime_version());
            completion = Some(crate::command::completion_from_cmd_error(vm, error));
            break;
        }
    }
    vm.remove_native_variable_observer(&token);
    completion.unwrap_or_else(|| ok(Value::empty()))
}
fn jim_wait(vm: &mut Vm, original: &Value) -> Completion<Value> {
    let before = match vm.original_global_event_value(original) {
        Ok(value) => value.map(Value::into_native_reference),
        Err(error) => return error,
    };
    while !vm.events.is_empty() {
        process_one(vm);
        if let Some(c) = vm.refused_completion() {
            return c;
        }
        let current = match vm.original_global_event_value(original) {
            Ok(value) => value,
            Err(error) if vm.refused_completion().is_some() => return error,
            Err(_) => None,
        };
        match (&before, current) {
            (None, None) => {}
            (Some(old), Some(new)) => {
                let a = match vm.native_string_bytes(old) {
                    Ok(b) => b,
                    Err(e) => return failure(vm, e),
                };
                let b = match vm.native_string_bytes(&new) {
                    Ok(b) => b,
                    Err(e) => return failure(vm, e),
                };
                if a != b {
                    break;
                }
            }
            _ => break,
        }
    }
    ok(Value::empty())
}
fn cmd_update(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let p = match selected(vm) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let idle = match args {
        [] => false,
        [option] if p.after_options_exact() => {
            let table =
                tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(
                    &["idletasks"],
                );
            match vm.native_jim_enum_from_original_checked(
                option,
                &table,
                tcl_native_model::native_jim_enum::NativeJimEnumFlags(
                    tcl_native_model::native_jim_enum::NativeJimEnumFlags::ABBREVIATE,
                ),
                None,
            ) {
                Ok(Ok(_)) => true,
                Ok(Err(_)) => return wrong(vm, "wrong # args: should be \"update ?idletasks?\""),
                Err(error) => return failure(vm, error),
            }
        }
        [option] => {
            match vm.native_static_option_index_checked(option, &["idletasks"], false, "option") {
                Ok(_) => true,
                Err(e) => return crate::command::completion_from_cmd_error(vm, e),
            }
        }
        _ => return wrong(vm, "wrong # args: should be \"update ?idletasks?\""),
    };
    while service_ready(vm, idle && !p.idle_update_runs_timers()) {
        if let Some(c) = vm.refused_completion() {
            return c;
        }
    }
    if p.clears_update_result() {
        ok(Value::empty())
    } else {
        match vm.with_native_interp_result(|value| value.clone().into_native_reference()) {
            Ok(value) => ok(value),
            Err(e) => failure(vm, e),
        }
    }
}
fn service_ready(vm: &mut Vm, idle_only: bool) -> bool {
    if crate::cmd_thread::deliver_async_replies(vm) {
        return true;
    }
    let Some(turn) = vm.events.begin_turn(now(vm), idle_only) else {
        return false;
    };
    while let Some((owner, callback)) = vm.events.pop_turn(turn) {
        run_event(vm, owner, &callback);
        if vm.refused_completion().is_some() {
            break;
        }
    }
    true
}
fn process_one(vm: &mut Vm) {
    if service_ready(vm, false) {
        return;
    }
    let due = vm.events.next_due(now(vm));
    if let Some(remaining) = due.into_iter().chain(vm.time_until_limit()).min() {
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
        service_ready(vm, false);
    } else if vm.thread.awaits_reply() {
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn run_event(vm: &mut Vm, owner: InterpId, callback: &EventCallback<Value>) {
    vm.in_interp(owner, |vm| match callback {
        EventCallback::Script(script) => run_script(vm, script),
        EventCallback::BackgroundErrors => handle_background_errors(vm, owner),
    });
}
fn run_script(vm: &mut Vm, script: &Value) {
    let completion = vm.eval_original_event(script);
    let Ok(p) = selected(vm) else {
        return;
    };
    if vm.refused_completion().is_some() || !p.reports_callback_code(completion.code.as_int()) {
        return;
    }
    if p.after_options_exact() {
        report_jim_background_error(vm, completion.result.into_native_reference());
    } else {
        queue_background_error(vm, completion, Some(b"\n    (\"after\" script)"));
    }
}

/// One callback completion awaiting its interpreter's background-error handler.
pub(crate) struct BackgroundReport {
    code: Code,
    message: Value,
    options: Value,
    error_info: Option<Vec<u8>>,
    error_code: Option<Value>,
}

/// Report a callback's completion as `Tcl_BackgroundException` does, once an
/// idle handler of the current interpreter runs. `frame` ends its trace.
pub(crate) fn queue_background_error(
    vm: &mut Vm,
    completion: Completion<Value>,
    frame: Option<&[u8]>,
) {
    if let Some(frame) = frame {
        let message = completion.result.string_bytes();
        vm.seed_error_info_frame(&*message, frame);
    }
    let report = match background_report(vm, completion) {
        Ok(report) => report,
        Err(error) => {
            let _ = crate::command::completion_from_tcl_error(vm, error);
            return;
        }
    };
    if vm.background_errors.push(report) {
        let owner = vm.cur_interp();
        vm.events.push_background_errors(owner);
    }
}
fn background_report(
    vm: &mut Vm,
    completion: Completion<Value>,
) -> Result<BackgroundReport, crate::TclError> {
    use crate::command::{opt_get_checked, with_return_option};
    let mut options = vm.completion_options_snapshot(&completion)?;
    let traced = opt_get_checked(vm, &options, b"-errorinfo")?;
    let mut error_code = opt_get_checked(vm, &options, b"-errorcode")?;
    let mut error_info = traced.map(|info| info.string_bytes().to_vec());
    if error_info.is_none()
        && let Some(info) = vm.take_error_info()
    {
        let code = error_code
            .take()
            .unwrap_or_else(|| vm.native_default_error_code(b"NONE"));
        let value = Value::from_native_string_bytes(info.clone());
        options = with_return_option(vm, &options, "-errorcode", code.clone())?;
        options = with_return_option(vm, &options, "-errorinfo", value)?;
        error_code = Some(code);
        error_info = Some(info);
    }
    vm.reset_native_error_result();
    let _ = vm.take_error_info();
    Ok(BackgroundReport {
        code: completion.code,
        message: completion.result.into_native_reference(),
        options: options.into_native_reference(),
        error_info,
        error_code,
    })
}

/// C's `HandleBgErrors`: hand every report to the handler, those the handler
/// adds included, until one ends in `break`.
fn handle_background_errors(vm: &mut Vm, owner: InterpId) {
    let prefixed = vm.runtime_version() >= tcl_dialect::TclVersion::V8_5;
    while let Some(report) = vm.background_errors.next_report() {
        if !prefixed && !vm.interp_alive(owner) {
            return;
        }
        let code = if prefixed {
            run_background_handler(vm, owner, report)
        } else {
            run_bgerror(vm, &report)
        };
        if vm.refused_completion().is_some() {
            return;
        }
        if code == Code::Break {
            vm.background_errors.discard();
            return;
        }
    }
}
fn run_background_handler(vm: &mut Vm, owner: InterpId, report: BackgroundReport) -> Code {
    let Ok(prefix) = vm.bgerror_apply(&[]) else {
        return Code::Error;
    };
    let mut words = match vm.list_elements(&prefix) {
        Ok(words) => words,
        Err(error) => {
            let _ = failure(vm, error);
            return Code::Error;
        }
    };
    let alive = vm.interp_alive(owner);
    let mut exceeded = None;
    if alive && is_default_handler(vm, &words) {
        exceeded = vm.check_script_limits();
        if exceeded.is_none() {
            return run_bgerror(vm, &report);
        }
    }
    let native = !alive || exceeded.is_some();
    let silent = exceeded.is_some() && vm.runtime_version() < tcl_dialect::TclVersion::V8_6;
    words.push(report.message);
    words.push(report.options);
    let completion = if let Some(exceeded) = exceeded {
        exceeded
    } else if alive {
        invoke_global(vm, &words)
    } else {
        err("attempt to call eval in deleted interpreter")
    };
    if completion.code == Code::Error
        && !silent
        && vm.refused_completion().is_none()
        && !vm.is_safe()
    {
        let message = completion.result.string_bytes();
        if native {
            let command = Value::list(words);
            vm.log_command_info_with_context(command.string_bytes(), command, &*message, 0);
        }
        let info = vm.take_error_info().unwrap_or_else(|| message.to_vec());
        report_stderr(vm, &tcl_cmd_core::event::failed_handler_report(&info));
    }
    completion.code
}

/// Whether `prefix` is `::tcl::Bgerror`, with no command of a script's own
/// under that name.
fn is_default_handler(vm: &mut Vm, prefix: &[Value]) -> bool {
    let [head] = prefix else { return false };
    head.string_bytes().as_ref() == b"::tcl::Bgerror" && !global_command_exists(vm, head)
}
fn global_command_exists(vm: &mut Vm, head: &Value) -> bool {
    match vm.lookup_original_command_at(tcl_core_types::ROOT_NS, head) {
        Ok(found) => found.is_some(),
        Err(error) => {
            let _ = crate::command::completion_from_cmd_error(vm, error);
            false
        }
    }
}
fn invoke_global(vm: &mut Vm, words: &[Value]) -> Completion<Value> {
    vm.with_event_global_frame(|vm| vm.invoke_host_original_object_vector(&words[0], &words[1..]))
}

/// C's `TclDefaultBgErrorHandlerObjCmd`, 8.4's only handler: publish the error
/// and call the application's `bgerror`.
fn run_bgerror(vm: &mut Vm, report: &BackgroundReport) -> Code {
    let mut message = report.message.clone();
    let mut info = report.error_info.clone();
    if vm.runtime_version() >= tcl_dialect::TclVersion::V8_5
        && let Some(text) = tcl_cmd_core::event::background_message(report.code)
    {
        if let Some(info) = &mut info {
            info.splice(..0, text.bytes());
        }
        message = Value::string(text);
    }
    if let Some(info) = &info {
        let _ = vm.set_var_bytes(
            b"::errorInfo",
            Value::from_native_string_bytes(info.clone()),
        );
    }
    if let Some(code) = &report.error_code {
        let _ = vm.set_var_bytes(b"::errorCode", code.clone());
    }
    let words = [
        Value::new_native_string_bytes(b"bgerror".as_slice()),
        message,
    ];
    if !global_command_exists(vm, &words[0]) {
        if vm.refused_completion().is_none() && !vm.is_safe() {
            let text = info.unwrap_or_else(|| words[1].string_bytes().to_vec());
            report_stderr(vm, &text);
        }
        return Code::Ok;
    }
    let completion = invoke_global(vm, &words);
    if completion.code != Code::Error {
        return completion.code;
    }
    if vm.refused_completion().is_none() && !vm.is_safe() {
        let failure = tcl_cmd_core::event::failed_bgerror_report(
            &words[1].string_bytes(),
            &completion.result.string_bytes(),
        );
        report_stderr(vm, &failure);
    }
    Code::Ok
}
fn report_stderr(vm: &mut Vm, bytes: &[u8]) {
    match tcl_syntax::raw_string::RawString::from_bytes(bytes).unicode() {
        Ok(text) => vm.report_stderr_text(&text),
        Err(_) => vm.report_stderr_text(&format!("native Tcl error bytes: {bytes:?}")),
    }
}
fn report_jim_background_error(vm: &mut Vm, message: Value) {
    let head = Value::new_native_string_bytes(b"bgerror".as_slice());
    match vm.lookup_original_command_at(vm.current_ns_id(), &head) {
        Ok(Some(_)) => {
            let _ = vm.invoke_host_original_object_vector(&head, &[message]);
        }
        Err(error) => {
            let _ = crate::command::completion_from_cmd_error(vm, error);
        }
        Ok(None) => {
            let bytes = match vm.native_string_bytes(&message) {
                Ok(bytes) => bytes,
                Err(error) => {
                    let _ = failure(vm, error);
                    return;
                }
            };
            let mut info = vm.take_error_info().unwrap_or_else(|| bytes.to_vec());
            info.extend_from_slice(b"\n    (\"after\" script)");
            report_stderr(vm, &info);
        }
    }
}
