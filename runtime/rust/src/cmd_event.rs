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

//! Original-object event callbacks and independently selected global wait subjects.

use crate::interp::{new_string, Code, Interp};
use crate::obj::{self, TclObj};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use tcl_cmd_core::ensemble::select_subcommand;
use tcl_cmd_core::event::{
    Deadline, EventCallback, EventKind, EventTime, EventTrigger, TimerCall, TIMER_SUBCOMMANDS,
};
use tcl_native_model::native_event::{NativeEventProtocol, NativeEventWait};
use tcl_runtime_api::native_variable_trace::{
    NativeVariableObserver, NativeVariableTraceAccess, NativeVariableTraceOperation,
};
use tcl_syntax::value::{ValueError, ValueOps};

/// Pending events retain actual owning references to their script objects.
pub(crate) type EventQueue = tcl_cmd_core::event::EventQueue<obj::Owned, crate::interp::WeakInterp>;
pub(crate) type BackgroundErrors =
    tcl_cmd_core::event::BackgroundErrors<background::BackgroundReport>;
/// Register the selected after, vwait and update handlers.
pub fn install(interp: &mut Interp) {
    interp.register_stock_builtin(b"after", after_cmd);
    interp.register_stock_builtin(b"timer", timer_cmd);
    interp.register_stock_builtin(b"vwait", vwait_cmd);
    interp.register_stock_builtin(b"update", update_cmd);
}
fn selected(interp: &mut Interp) -> Result<NativeEventProtocol, Code> {
    interp
        .native_invocation_dialect()
        .native_event_protocol()
        .ok_or_else(|| {
            failure(
                interp,
                ValueError::CommandProtocolUnavailable("native event purpose"),
            )
        })
}
fn failure(interp: &mut Interp, error: ValueError) -> Code {
    interp.report_cmd_error(error.into())
}
fn empty() -> *mut TclObj {
    new_string(b"")
}
fn finish(interp: &mut Interp, value: Result<*mut TclObj, Code>) -> Code {
    match value {
        Ok(value) => {
            unsafe { interp.set_obj_result(value) };
            Code::Ok
        }
        Err(code) => code,
    }
}
fn now(interp: &Interp) -> EventTime {
    EventTime::read(interp.host().clock())
}
/// The deadline `delay` from now, where the release can represent it.
fn deadline(
    interp: &mut Interp,
    p: NativeEventProtocol,
    delay: Duration,
) -> Result<Deadline, Code> {
    let now = now(interp);
    if p.refuses_distant_deadline() {
        Deadline::checked_after(now, delay).map_err(|error| interp.report_cmd_error(error))
    } else {
        Ok(Deadline::after(now, delay))
    }
}
fn script(
    interp: &mut Interp,
    p: NativeEventProtocol,
    args: &[*mut TclObj],
) -> Result<obj::Owned, Code> {
    if p.retains_single_script() && args.len() == 1 {
        return Ok(obj::Owned::retain(args[0]));
    }
    interp
        .concat_original_arguments(args)
        .map(obj::Owned::fresh)
        .map_err(|e| interp.report_cmd_error(e))
}
fn numeric(
    interp: &mut Interp,
    p: NativeEventProtocol,
    original: *mut TclObj,
) -> Result<Duration, ValueError> {
    let snapshot = obj::native_object_snapshot(original)?;
    if let Some(ms) = p.cached_number_ms(&snapshot) {
        return Ok(Duration::from_millis(ms));
    }
    if p.number_kind() == tcl_syntax::scalar_getter::NativeScalarGetterKind::Double {
        let value = interp.as_double(&original)?;
        return Duration::try_from_secs_f64(value.max(0.0) / 1000.0)
            .map_err(|_| ValueError::CommandProtocolUnavailable("host timer capacity"));
    }
    let value = crate::typed_value::native_scalar_getter_with_environment(
        original,
        interp.native_invocation_dialect(),
        p.number_kind(),
        interp.host().numeric_environment(),
    )?;
    let tcl_syntax::scalar_getter::NativeScalarGetterValue::Wide(ms) = value else {
        return Err(ValueError::ScalarNumericInputUnavailable);
    };
    Ok(Duration::from_millis(u64::try_from(ms).unwrap_or(0)))
}
fn option(
    interp: &mut Interp,
    p: NativeEventProtocol,
    first: *mut TclObj,
) -> Result<Option<usize>, ValueError> {
    let table = tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(
        p.after_options(),
    );
    if p.after_options_exact() {
        interp
            .native_jim_enum_from_original(
                first,
                &table,
                tcl_native_model::native_jim_enum::NativeJimEnumFlags::options(true),
                Some(b"argument"),
            )
            .map(|r| r.ok())
    } else {
        interp
            .native_index_from_original(first, &table, false, "argument")
            .map(|r| r.ok())
    }
}
fn after_miss(interp: &mut Interp, p: NativeEventProtocol, first: *mut TclObj) -> Code {
    if p.after_options_exact() {
        return match interp.native_static_string_option_index(
            first,
            p.after_options(),
            true,
            "argument",
        ) {
            Err(e) => interp.report_cmd_error(e),
            Ok(_) => unreachable!("prior enum miss"),
        };
    }
    let bytes = match interp.native_string_bytes(&first) {
        Ok(b) => b,
        Err(e) => return failure(interp, e),
    };
    interp.error_with_code(
        &p.after_miss_message(&bytes).expect("C after miss"),
        &p.after_miss_code(&bytes).expect("C after code"),
    )
}
fn after_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let result = after(interp, &argv[1..]);
    finish(interp, result)
}
fn after(interp: &mut Interp, args: &[*mut TclObj]) -> Result<*mut TclObj, Code> {
    let Some(&first) = args.first() else {
        return Err(
            interp.wrong_arguments_message(b"wrong # args: should be \"after option ?arg ...?\"")
        );
    };
    let p = selected(interp)?;
    let object = obj::native_object_snapshot(first).map_err(|e| failure(interp, e))?;
    let first_byte = if p.number_kind() == tcl_syntax::scalar_getter::NativeScalarGetterKind::Int
        && !matches!(
            object.cache,
            tcl_syntax::native_object::NativeObjectCacheSnapshot::Numeric(_)
        ) {
        interp
            .native_string_bytes(&first)
            .map_err(|e| failure(interp, e))?
            .first()
            .copied()
    } else {
        None
    };
    let numeric_first = p.number_before_options(&object, first_byte);
    let mut delay = None;
    let member = if numeric_first {
        match numeric(interp, p, first) {
            Ok(ms) => {
                delay = Some(ms);
                None
            }
            Err(e) if e.native_access_refusal().is_some() || p.reports_number_error() => {
                return Err(failure(interp, e));
            }
            Err(_) => option(interp, p, first).map_err(|e| failure(interp, e))?,
        }
    } else {
        match option(interp, p, first).map_err(|e| failure(interp, e))? {
            Some(i) => Some(i),
            None => match numeric(interp, p, first) {
                Ok(ms) => {
                    delay = Some(ms);
                    None
                }
                Err(e) if e.native_access_refusal().is_some() => return Err(failure(interp, e)),
                Err(_) => return Err(after_miss(interp, p, first)),
            },
        }
    };
    if let Some(ms) = delay {
        let deadline = deadline(interp, p, ms)?;
        if args.len() == 1 {
            let now = std::time::Instant::now();
            let end = now
                .checked_add(ms)
                .unwrap_or_else(|| now + Duration::from_secs(u64::from(u32::MAX)));
            return interp
                .sleep_within_limit(end)
                .map_or_else(|| Ok(empty()), Err);
        }
        let reported = if ms.is_zero() && p.zero_timer_reports_idle() {
            EventKind::Idle
        } else {
            EventKind::Timer
        };
        return schedule(interp, p, &args[1..], EventTrigger::At(deadline), reported);
    }
    let Some(member) = member else {
        return Err(after_miss(interp, p, first));
    };
    match p.after_options()[member] {
        "idle" => {
            if args.len() < 2 {
                return Err(interp.wrong_arguments_message(
                    b"wrong # args: should be \"after idle script ?script ...?\"",
                ));
            }
            let trigger = if p.idle_is_timer() {
                EventTrigger::At(Deadline::after(now(interp), Duration::ZERO))
            } else {
                EventTrigger::Idle
            };
            schedule(interp, p, &args[1..], trigger, EventKind::Idle)
        }
        "cancel" => cancel(interp, p, &args[1..]),
        "info" => match args[1..] {
            [] => info(interp, p, None, false),
            [id] => info(interp, p, Some(id), false),
            _ => {
                Err(interp.wrong_arguments_message(b"wrong # args: should be \"after info ?id?\""))
            }
        },
        _ => unreachable!("selected after table"),
    }
}
fn schedule(
    interp: &mut Interp,
    p: NativeEventProtocol,
    args: &[*mut TclObj],
    trigger: EventTrigger,
    reported: EventKind,
) -> Result<*mut TclObj, Code> {
    let original = script(interp, p, args)?;
    let owner = interp.downgrade();
    let id = interp
        .events_mut()
        .push(owner, p.first_id(), trigger, reported, original);
    Ok(new_string(format!("after#{id}").as_bytes()))
}
fn after_id(p: NativeEventProtocol, bytes: &[u8]) -> Result<Option<u64>, ValueError> {
    p.after_id(
        bytes,
        tcl_runtime_api::native_hash_abi::supported_backend_array_search_abi(),
    )
}
fn cancel(
    interp: &mut Interp,
    p: NativeEventProtocol,
    args: &[*mut TclObj],
) -> Result<*mut TclObj, Code> {
    let Some(&first) = args.first() else {
        return Err(
            interp.wrong_arguments_message(b"wrong # args: should be \"after cancel id|command\"")
        );
    };
    let owner = interp.downgrade();
    let mut id = None;
    if p.cancel_id_first() {
        let bytes = interp
            .native_string_bytes(&first)
            .map_err(|e| failure(interp, e))?;
        id = after_id(p, &bytes)
            .map_err(|error| failure(interp, error))?
            .filter(|id| *id > 0);
    }
    if id.is_none() {
        let original = script(interp, p, args)?;
        let bytes = interp
            .native_string_bytes(&original.as_ptr())
            .map_err(|e| failure(interp, e))?;
        let ids = interp.events_mut().ids(&owner, p.deadline_order());
        for candidate in ids {
            let owned = interp
                .events_mut()
                .script(&owner, candidate)
                .map(|(s, _)| s.clone());
            let Some(owned) = owned else { continue };
            let other = interp
                .native_string_bytes(&owned.as_ptr())
                .map_err(|e| failure(interp, e))?;
            if bytes == other {
                id = Some(candidate);
                break;
            }
        }
        if id.is_none() && !p.cancel_id_first() {
            id = after_id(p, &bytes).map_err(|error| failure(interp, error))?;
        }
    }
    if let Some(id) = id {
        let deadline = interp.events_mut().deadline(&owner, id);
        let cancelled = interp.events_mut().cancel(&owner, id);
        if p.cancel_id_first() && cancelled.is_some() {
            if let Some(deadline) = deadline {
                let remaining = deadline.remaining(now(interp));
                return Ok(interp.new_int(
                    i64::try_from(remaining.as_micros()).expect("selected Jim event deadline"),
                ));
            }
        }
    }
    Ok(empty())
}
/// Tcl 9.1's `timer`, over the queue `after` uses.
fn timer_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let result = timer(interp, argv);
    finish(interp, result)
}
fn timer(interp: &mut Interp, argv: &[*mut TclObj]) -> Result<*mut TclObj, Code> {
    let p = selected(interp)?;
    let command = interp.argument_usage_prefix(argv, 1)?;
    let command = String::from_utf8_lossy(&command);
    let word = argv
        .get(1)
        .map(|&word| String::from_utf8_lossy(&crate::interp::obj_bytes(word)).into_owned());
    let now = now(interp);
    let call = select_subcommand(&command, TIMER_SUBCOMMANDS, word.as_deref()).and_then(|sub| {
        tcl_cmd_core::event::timer(interp, &format!("{command} {sub}"), sub, &argv[2..], now)
    });
    match call.map_err(|error| interp.report_cmd_error(error))? {
        TimerCall::Schedule(trigger, script) => {
            let reported = match trigger {
                EventTrigger::At(_) => EventKind::Timer,
                EventTrigger::Idle => EventKind::Idle,
            };
            schedule(interp, p, &[script], trigger, reported)
        }
        TimerCall::Cancel(id) => {
            let (_, id) = event_id(interp, p, id)?;
            if let Some(id) = id {
                let owner = interp.downgrade();
                let cancelled = interp.events_mut().cancel(&owner, id);
                drop(cancelled);
            }
            Ok(empty())
        }
        TimerCall::Info(id) => info(interp, p, id, true),
        TimerCall::Sleep(deadline) => {
            tcl_cmd_core::event::sleep_until(deadline, interp.host().clock());
            Ok(empty())
        }
    }
}
/// The bytes of an event identifier, and the identifier they spell.
fn event_id(
    interp: &mut Interp,
    p: NativeEventProtocol,
    original: *mut TclObj,
) -> Result<(Rc<[u8]>, Option<u64>), Code> {
    let bytes = interp
        .native_string_bytes(&original)
        .map_err(|e| failure(interp, e))?;
    let id = after_id(p, &bytes).map_err(|error| failure(interp, error))?;
    Ok((bytes, id))
}
/// `after info`, or `timer info` where `timer` asks which clock an event is on.
fn info(
    interp: &mut Interp,
    p: NativeEventProtocol,
    id: Option<*mut TclObj>,
    timer: bool,
) -> Result<*mut TclObj, Code> {
    let owner = interp.downgrade();
    let Some(original) = id else {
        let values = interp
            .events_mut()
            .ids(&owner, p.deadline_order())
            .into_iter()
            .map(|i| obj::Owned::fresh(new_string(format!("after#{i}").as_bytes())))
            .collect::<Vec<_>>();
        return Ok(interp.new_list(values.iter().map(obj::Owned::as_ptr).collect()));
    };
    let (bytes, id) = event_id(interp, p, original)?;
    if let Some(id) = id {
        let script = interp
            .events_mut()
            .script(&owner, id)
            .map(|(s, k)| (s.clone(), k));
        if let Some((script, kind)) = script {
            let deadline = interp.events_mut().deadline(&owner, id).filter(|_| timer);
            let (kind, micros) = match (kind, deadline) {
                (EventKind::Idle, _) => (&b"idle"[..], None),
                (EventKind::Timer, None) => (&b"timer"[..], None),
                (EventKind::Timer, Some(Deadline::Monotonic { micros, .. })) => {
                    (&b"monotonic"[..], Some(micros))
                }
                (EventKind::Timer, Some(Deadline::Wallclock(micros))) => {
                    (&b"wallclock"[..], Some(micros))
                }
            };
            let mut words = vec![script, obj::Owned::fresh(new_string(kind))];
            if let Some(micros) = micros {
                words.push(obj::Owned::fresh(interp.new_int(micros)));
            }
            return Ok(interp.new_list(words.iter().map(obj::Owned::as_ptr).collect()));
        }
    }
    let reported = tcl_core_types::c_string_extent(&bytes);
    let mut message = b"event \"".to_vec();
    message.extend_from_slice(reported);
    message.extend_from_slice(b"\" doesn't exist");
    let mut detail = tcl_cmd_core::CmdError::new_bytes(message).into_byte_details();
    if let Some(code) = p.missing_event_code(&bytes) {
        detail.error_code = tcl_cmd_core::CmdErrorCodeUpdate::Set(code);
    }
    Err(interp.report_cmd_error(tcl_cmd_core::CmdError::from_byte_details(detail)))
}
struct WaitFlag(Rc<Cell<bool>>);
impl NativeVariableObserver<Interp> for WaitFlag {
    type Error = tcl_cmd_core::CmdError;
    fn observe(&self, _: &mut Interp, _: NativeVariableTraceAccess<'_>) -> Result<(), Self::Error> {
        self.0.set(true);
        Ok(())
    }
}
fn vwait_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    // Implementation contract: naming.event.original-vwait-operand-boundaries
    // docs/design/analysis/name-resolution-proofs/event-original-vwait-operand-boundaries.md
    let p = match selected(interp) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let form = match p.vwait().form(argv.len() - 1, |index| {
        interp.native_string_bytes(&argv[index + 1])
    }) {
        Ok(form) => form,
        Err(error) => return failure(interp, error),
    };
    match form {
        tcl_native_model::native_vwait::NativeVwaitForm::Basic => {}
        tcl_native_model::native_vwait::NativeVwaitForm::Extended => {
            return failure(
                interp,
                ValueError::CommandProtocolUnavailable("extended native vwait grammar"),
            );
        }
        tcl_native_model::native_vwait::NativeVwaitForm::WrongArity => {
            return interp.wrong_arguments_message(p.vwait().wrong_arguments().as_bytes());
        }
    }
    let original = &argv[1];
    if p.wait() == NativeEventWait::GlobalValueComparison {
        return jim_wait(interp, *original);
    }
    let flag = Rc::new(Cell::new(false));
    let token = match interp.with_event_global_frame(|i| {
        i.add_native_variable_observer(
            *original,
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
    let mut completion = Code::Ok;
    while !flag.get() {
        if interp.events_mut().is_empty() && interp.time_until_limit().is_none() {
            completion = failure(
                interp,
                ValueError::CommandProtocolUnavailable("host event-source inventory"),
            );
            break;
        }
        process_one(interp);
        if interp.host_refusal_pending() {
            completion = Code::Error;
            break;
        }
        if let Some(exceeded) = interp.check_time_limit() {
            interp.queue_background_error(exceeded, Some(b"(while waiting for event)"));
            let error = tcl_cmd_core::interp_limit::wait_error(interp.runtime_version());
            completion = interp.report_cmd_error(error);
            break;
        }
    }
    interp.remove_native_variable_observer(&token);
    if interp.check_entered_native_operation().is_err() {
        return Code::Error;
    }
    if completion == Code::Ok {
        interp.set_result_bytes(b"");
    }
    completion
}
fn jim_wait(interp: &mut Interp, original: *mut TclObj) -> Code {
    let before = match interp.original_global_event_value(original) {
        Ok(value) => value.map(obj::Owned::retain),
        Err(code) => return code,
    };
    while !interp.events_mut().is_empty() {
        process_one(interp);
        if interp.host_refusal_pending() {
            return Code::Error;
        }
        let current = match interp.original_global_event_value(original) {
            Ok(value) => value.map(obj::Owned::retain),
            Err(code) if interp.host_refusal_pending() => return code,
            Err(_) => None,
        };
        match (&before, current) {
            (None, None) => {}
            (Some(old), Some(new)) => {
                let a = match interp.native_string_bytes(&old.as_ptr()) {
                    Ok(b) => b,
                    Err(e) => return failure(interp, e),
                };
                let b = match interp.native_string_bytes(&new.as_ptr()) {
                    Ok(b) => b,
                    Err(e) => return failure(interp, e),
                };
                if a != b {
                    break;
                }
            }
            _ => break,
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}
fn update_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let p = match selected(interp) {
        Ok(p) => p,
        Err(c) => return c,
    };
    let idle = match &argv[1..] {
        [] => false,
        [option] if p.after_options_exact() => {
            let table =
                tcl_native_model::native_index_lookup::NativeStaticIndexTable::supported_backend(
                    &["idletasks"],
                );
            match interp.native_jim_enum_from_original(
                *option,
                &table,
                tcl_native_model::native_jim_enum::NativeJimEnumFlags(
                    tcl_native_model::native_jim_enum::NativeJimEnumFlags::ABBREVIATE,
                ),
                None,
            ) {
                Ok(Ok(_)) => true,
                Ok(Err(_)) => {
                    return interp.wrong_arguments_message(
                        b"wrong # args: should be \"update ?idletasks?\"",
                    );
                }
                Err(error) => return failure(interp, error),
            }
        }
        [option] => {
            match interp.native_static_option_index(*option, &[b"idletasks"], false, "option") {
                Ok(_) => true,
                Err(e) => return interp.report_cmd_error(e),
            }
        }
        _ => {
            return interp
                .wrong_arguments_message(b"wrong # args: should be \"update ?idletasks?\"");
        }
    };
    while service_ready(interp, idle && !p.idle_update_runs_timers()) {
        if interp.host_refusal_pending() {
            return Code::Error;
        }
    }
    if p.clears_update_result() {
        interp.set_result_bytes(b"");
    }
    Code::Ok
}
fn service_ready(interp: &mut Interp, idle_only: bool) -> bool {
    let now = now(interp);
    let turn = interp.events_mut().begin_turn(now, idle_only);
    let Some(turn) = turn else { return false };
    loop {
        let event = interp.events_mut().pop_turn(turn);
        let Some((owner, callback)) = event else {
            break;
        };
        let Some(mut owner) = owner.upgrade() else {
            continue;
        };
        owner.while_active(|owner| match callback {
            EventCallback::Script(script) => run_event(owner, script.as_ptr()),
            EventCallback::BackgroundErrors => owner.handle_background_errors(),
        });
        interp.retire_pending_children();
        if owner.host_refusal_pending() && !interp.host_refusal_pending() {
            interp.transport_host_refusal_from(&owner);
        }
        if interp.host_refusal_pending() {
            break;
        }
    }
    true
}
fn process_one(interp: &mut Interp) {
    if service_ready(interp, false) {
        return;
    }
    let now = now(interp);
    let due = interp.events_mut().next_due(now);
    if let Some(remaining) = due.into_iter().chain(interp.time_until_limit()).min() {
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
        service_ready(interp, false);
    }
}
fn run_event(interp: &mut Interp, script: *mut TclObj) {
    let code = interp.eval_original_event(script);
    let p = match selected(interp) {
        Ok(p) => p,
        Err(_) => return,
    };
    if interp.host_refusal_pending() || !p.reports_callback_code(code.as_int()) {
        return;
    }
    if p.after_options_exact() {
        interp.report_jim_background_error();
    } else {
        interp.queue_background_error(code, Some(b"\"after\" script"));
    }
}

mod background;

#[cfg(test)]
mod native_original_tests;

#[cfg(test)]
mod tests {
    use crate::interp::{Code, Interp};

    fn ok(i: &mut Interp, src: &[u8]) -> Vec<u8> {
        assert_eq!(
            i.eval_str(src),
            Code::Ok,
            "eval {:?}",
            String::from_utf8_lossy(src)
        );
        i.result_bytes()
    }

    /// `update`'s option and `after`'s subcommand word both resolve through
    /// the one `Tcl_GetIndexFromObj` matcher. `update`'s is an ordinary
    /// one-entry table, so a miss is always `bad`. `after`'s scan is
    /// *silent* in C (`Tcl_GetIndexFromObj` with a NULL interp), so a miss
    /// falls through to the integer parse and `after` composes its own
    /// sentence — including for the ambiguous `i`.
    ///
    /// tclsh 8.6.16 / 9.0.4:
    ///   update {}  -> bad option "": must be idletasks
    ///   update x   -> bad option "x": must be idletasks
    ///   update i   -> {}     (abbreviation accepted)
    ///   after in   -> {}     (info)      ;  after ca 1 -> {}   (cancel)
    ///   after i    -> bad argument "i": must be cancel, idle, info, or an integer
    ///   after {}   -> bad argument "": must be cancel, idle, info, or an integer
    #[test]
    fn update_and_after_words_resolve_like_tcl_get_index_from_obj() {
        let mut i = Interp::with_native_core(
            crate::interp::default_host(),
            crate::environment::profile_for_dialect("tcl8.6"),
            tcl_registry::special_vars::NativeBootstrapInputs {
                package_path: Vec::new(),
                default_library: None,
            },
        )
        .unwrap();
        assert_eq!(i.eval_str(b"update {}"), Code::Error);
        assert_eq!(i.result_bytes(), b"bad option \"\": must be idletasks");
        assert_eq!(i.eval_str(b"update x"), Code::Error);
        assert_eq!(i.result_bytes(), b"bad option \"x\": must be idletasks");
        assert_eq!(i.eval_str(b"update a b"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            b"wrong # args: should be \"update ?idletasks?\""
        );
        // A unique prefix resolves.
        ok(&mut i, b"update i");
        // `after`'s silent scan: `in` and `ca` resolve; `i` is ambiguous and so
        // reaches the integer parse, where `after` words its own miss.
        assert_eq!(ok(&mut i, b"after in"), b"");
        assert_eq!(ok(&mut i, b"after ca 1"), b"");
        assert_eq!(i.eval_str(b"after i"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            b"bad argument \"i\": must be cancel, idle, info, or an integer"
        );
        assert_eq!(i.eval_str(b"after {}"), Code::Error);
        assert_eq!(
            i.result_bytes(),
            b"bad argument \"\": must be cancel, idle, info, or an integer"
        );
    }
}
