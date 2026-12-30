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

//! The Tcl event loop: `after`, `vwait`, and `update` (T-event).
//!
//! A minimal but faithful single-threaded event loop. `after` schedules timer
//! and idle events; `vwait` runs the loop until a named variable is written;
//! `update` drains the currently-ready events once. Timer events fire in
//! deadline order (then scheduling order); idle events fire after all due
//! timers. This is the scheduler half of the coroutine subsystem (`cmd_coro`):
//! `after 0 $coro` schedules a coroutine resume, and `vwait`/`update` drives it.
//!
//! C refs: `tclEvent.c` (`Tcl_DoOneEvent`, `Tcl_AfterObjCmd`, `vwait`),
//! `tclTimer.c`.

use std::ops::ControlFlow;
use std::time::Duration;

use tcl_cmd_core::event::{self, EventInfo, TimerResult};

use crate::interp::{obj_bytes, Code, Interp};
use crate::obj::TclObj;

pub(crate) type EventQueue = event::EventQueue<Vec<u8>, crate::interp::EventOwner>;

/// Register the event-loop commands.
pub fn install(interp: &mut Interp) {
    interp.register_builtin(b"after", after_cmd);
    interp.register_builtin(b"timer", timer_cmd);
    interp.register_builtin(b"vwait", vwait_cmd);
    interp.register_builtin(b"update", update_cmd);
    interp.register_builtin(
        event::DEFAULT_BGERROR_PREFIX.as_bytes(),
        default_bgerror_cmd,
    );
}

/// `::tcl::Bgerror msg options`: publish the error variables and hand the
/// message to the script's `bgerror`.
fn default_bgerror_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let &[_, message, options] = argv else {
        return interp.wrong_args(b"::tcl::Bgerror msg options");
    };
    let option = |name: &[u8]| crate::dict::dict_get(options, name).ok().flatten();
    let release = interp.runtime_version();
    let completion =
        event::BackgroundCompletion::read(option(b"-level"), option(b"-code"), release, |value| {
            tcl_cmd_core::index::read_c_int(interp, &value, release)
        });
    let completion = match completion {
        Ok(Some(completion)) => completion,
        Ok(None) => {
            interp.set_result_bytes(b"");
            return Code::Ok;
        }
        Err(error) => return interp.report_cmd_error(error),
    };
    let replacement = completion.replacement_message().map(String::into_bytes);
    if let Some(info) = option(b"-errorinfo") {
        let mut text = replacement.clone().unwrap_or_default();
        text.extend_from_slice(&obj_bytes(info));
        interp.set_global_raw(b"errorInfo", &text);
    }
    if let Some(code) = option(b"-errorcode") {
        interp.set_global_raw(b"errorCode", &obj_bytes(code));
    }
    let message = replacement.unwrap_or_else(|| obj_bytes(message));
    let code = interp.invoke_bgerror(&message);
    interp.set_result_bytes(b"");
    code
}

fn err(interp: &mut Interp, m: &[u8]) -> Code {
    interp.set_error(m)
}

/// `after`'s subcommand words, in C table order (`afterSubCmds[]`,
/// `tclTimer.c`). C scans them at flags `0` with a NULL interp, so
/// abbreviations resolve (`in` → `info`, `ca` → `cancel`) but the miss is
/// silent and `after` composes its own `bad argument …, or an integer`
/// sentence — an `OptionTable` message must never surface here, only the scan
/// is shared. `i` is ambiguous (idle/info) and so lands on the integer path,
/// exactly as in tclsh.
const AFTER_SUBCOMMANDS: &[&[u8]] = &[b"cancel", b"idle", b"info"];

/// `after ms ?script ...?` / `after idle ?script ...?` / `after cancel id|script`
/// / `after info ?id?`. A bare `after ms` sleeps without processing events.
/// Multiple script args are concatenated as a
/// command prefix (C joins them with spaces).
fn after_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() < 2 {
        return err(
            interp,
            b"wrong # args: should be \"after option ?arg ...?\"",
        );
    }
    let first = obj_bytes(argv[1]);
    let scanned = match tcl_cmd_core::prefix::scan(AFTER_SUBCOMMANDS, &first, false) {
        tcl_cmd_core::prefix::Resolution::Exact(i)
        | tcl_cmd_core::prefix::Resolution::UniquePrefix(i) => AFTER_SUBCOMMANDS[i],
        tcl_cmd_core::prefix::Resolution::Ambiguous | tcl_cmd_core::prefix::Resolution::NoMatch => {
            b""
        }
    };
    let owner = interp.event_owner();
    match scanned {
        b"idle" => {
            if argv.len() < 3 {
                return err(
                    interp,
                    b"wrong # args: should be \"after idle script ?script ...?\"",
                );
            }
            let script = join_args(&argv[2..]);
            let id = interp.events_mut().schedule_after(owner, None, script);
            set_after_id(interp, id);
            Code::Ok
        }
        b"cancel" => {
            if argv.len() < 3 {
                return err(
                    interp,
                    b"wrong # args: should be \"after cancel id|command\"",
                );
            }
            let script = join_args(&argv[2..]);
            let id = event::parse_after_id(&String::from_utf8_lossy(&script));
            interp.events_mut().cancel_after(&owner, &script, id);
            interp.set_result_bytes(b"");
            Code::Ok
        }
        b"info" => {
            if argv.len() > 3 {
                return err(interp, b"wrong # args: should be \"after info ?id?\"");
            }
            let id = argv.get(2).map(word);
            let result = interp.events_mut().info(&owner, id.as_deref(), false);
            report_event_info(interp, result)
        }
        _ => {
            // `after ms ?script?`: a wide-integer delay, a negative one taken as 0.
            let read = tcl_syntax::value::ValueOps::as_int(interp, &argv[1]);
            let word = String::from_utf8_lossy(&first);
            let ms = match event::after_delay(&word, read, interp.runtime_version()) {
                Ok(ms) => u64::try_from(ms).unwrap_or(0),
                Err(error) => return interp.report_cmd_error(error),
            };
            if argv.len() == 2 {
                // Bare delay: process events until `ms` elapses (Tcl blocks the
                // event loop for the delay, still servicing other events).
                return delay(interp, ms);
            }
            let script = join_args(&argv[2..]);
            let id = interp.events_mut().schedule_after(owner, Some(ms), script);
            set_after_id(interp, id);
            Code::Ok
        }
    }
}

fn word(obj: &*mut TclObj) -> String {
    String::from_utf8_lossy(&obj_bytes(*obj)).into_owned()
}

fn timer_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let result = event::timer(
        &mut interp.events_mut(),
        interp.event_owner(),
        &argv[1..],
        word,
        |&obj| {
            crate::typed_value::wide_int(obj).map_err(|error| {
                tcl_cmd_core::CmdError::with_error_code(
                    String::from_utf8_lossy(&error.message),
                    String::from_utf8_lossy(error.code),
                )
            })
        },
        |&obj| obj_bytes(obj),
    );
    match result {
        Ok(TimerResult::Scheduled(id)) => {
            set_after_id(interp, id);
            Code::Ok
        }
        Ok(TimerResult::Info(info)) => report_event_info(interp, Ok(info)),
        Ok(TimerResult::Sleep(deadline)) => {
            if let Err(error) = event::sleep(deadline, || interp.host().clock().now_micros()) {
                return interp.report_cmd_error(error);
            }
            interp.set_result_bytes(b"");
            Code::Ok
        }
        Ok(TimerResult::Empty) => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
    }
}

fn report_event_info(
    interp: &mut Interp,
    result: Result<EventInfo<Vec<u8>>, tcl_cmd_core::CmdError>,
) -> Code {
    match result {
        Ok(EventInfo::Ids(ids)) => interp.set_result_bytes(ids.as_bytes()),
        Ok(EventInfo::Callback { script, kind, time }) => {
            let mut list = Vec::new();
            tcl_syntax::list::append_list_element(&mut list, &script, true);
            list.push(b' ');
            list.extend_from_slice(kind.as_bytes());
            if let Some(time) = time {
                list.push(b' ');
                list.extend_from_slice(time.to_string().as_bytes());
            }
            interp.set_result_bytes(&list);
        }
        Err(error) => return interp.report_cmd_error(error),
    }
    Code::Ok
}

/// `vwait varName` — run the event loop until `varName` is written (set/unset),
/// returning when its value changes. Returns immediately (after draining) if no
/// events remain and the variable never changes (C reports nothing to wait on).
fn vwait_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() != 2 {
        return err(interp, b"wrong # args: should be \"vwait name\"");
    }
    let var = obj_bytes(argv[1]);
    let before = read_var_snapshot(interp, &var);
    loop {
        // Stop as soon as the watched variable has changed.
        let now = read_var_snapshot(interp, &var);
        if now != before {
            break;
        }
        if interp.ready_event_queue().is_empty() && interp.time_until_limit().is_none() {
            // Nothing left to service and the variable hasn't changed: C would
            // report "can't wait … would wait forever"; we return so a missing
            // event source doesn't hang the test runner.
            break;
        }
        if process_one(interp) == Code::Error {
            return Code::Error;
        }
        if let Some(exceeded) = interp.check_time_limit() {
            report_callback(interp, exceeded, Some(event::WAIT_FRAME));
            let error = tcl_cmd_core::interp_limit::wait_error(interp.runtime_version());
            return interp.report_cmd_error(error);
        }
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// `update`'s one option word (`tclCmdIL.c`): `Tcl_GetIndexFromObj(…,
/// "option", 0)`, so `i` abbreviates `idletasks` and a one-entry table's miss
/// is always `bad`, never `ambiguous`. This reported `wrong # args` for a
/// misspelled option, where C reports `bad option`.
const UPDATE_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static, &[u8]> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("option", &[b"idletasks"]);

/// `update` / `update idletasks` — service the events that are ready now, then
/// return. `idletasks` services *only* idle events — it must not run timer
/// events (C's `Tcl_UpdateObjCmd`: `TCL_IDLE_EVENTS` excludes timers).
fn update_cmd(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    if argv.len() > 2 {
        return err(interp, b"wrong # args: should be \"update ?idletasks?\"");
    }
    let idletasks = argv.len() == 2;
    if idletasks {
        if let Err(m) = UPDATE_OPTIONS.index_of(&obj_bytes(argv[1])) {
            return err(interp, &m);
        }
    }
    // Drain everything ready *now* (does not wait for future timers); for
    // `idletasks`, only idle handlers.
    loop {
        let script = if idletasks {
            interp.ready_event_queue().pop_idle()
        } else {
            interp
                .ready_event_queue()
                .pop_ready(interp.host().clock().now_micros())
        };
        let Some(script) = script else { break };
        run_event(interp, script);
    }
    interp.set_result_bytes(b"");
    Code::Ok
}

/// Process exactly one event, sleeping until the earliest timer is due if no
/// event is ready yet. Returns `Ok` even when nothing ran.
fn process_one(interp: &mut Interp) -> Code {
    let host = interp.host();
    let script = interp
        .ready_event_queue()
        .pop_ready(host.clock().now_micros());
    if let Some(script) = script {
        run_event(interp, script);
        return Code::Ok;
    }
    let wait = interp
        .ready_event_queue()
        .next_wait(host.clock().now_micros());
    if let Some(wait) = wait.into_iter().chain(interp.time_until_limit()).min() {
        if let Err(error) = event::wait(wait) {
            return interp.report_cmd_error(error);
        }
        let script = interp
            .ready_event_queue()
            .pop_ready(host.clock().now_micros());
        if let Some(script) = script {
            run_event(interp, script);
        }
    }
    Code::Ok
}

fn run_event(
    interp: &mut Interp,
    (owner, callback): (crate::interp::EventOwner, event::EventCallback<Vec<u8>>),
) {
    interp.run_event_for(owner, |target| {
        let event::EventCallback::Script(script) = callback else {
            target.process_bg_errors();
            return;
        };
        run_callback(target, &script, Some(event::AFTER_SCRIPT_FRAME));
    });
}

/// Evaluate a callback's script, reporting a failure as a background error
/// whose trace ends in `frame`.
pub(crate) fn run_callback(interp: &mut Interp, script: &[u8], frame: Option<&str>) {
    let code = interp.eval_event_script(script);
    if code != Code::Ok {
        report_callback(interp, code, frame);
    }
}

/// Report what no command waits for, which ended in `code`, in the background.
pub(crate) fn report_failure(interp: &mut Interp, code: Code) {
    report_callback(interp, code, None);
}

fn report_callback(interp: &mut Interp, code: Code, frame: Option<&str>) {
    let message = interp.result_bytes();
    let options = match frame {
        Some(frame) => crate::cmd_error::traced_completion_options(interp, code, frame),
        None => crate::cmd_error::completion_options(interp, code),
    };
    interp.report_bg_error(&message, &obj_bytes(options));
    crate::interp::drop_fresh(options);
    interp.end_error_episode();
}

fn delay(interp: &mut Interp, ms: u64) -> Code {
    let waited = event::delay(Duration::from_millis(ms), || {
        match interp.check_time_limit() {
            Some(exceeded) => ControlFlow::Break(exceeded),
            None => ControlFlow::Continue(interp.time_until_limit()),
        }
    });
    match waited {
        Ok(ControlFlow::Continue(())) => {
            interp.set_result_bytes(b"");
            Code::Ok
        }
        Ok(ControlFlow::Break(exceeded)) => exceeded,
        Err(error) => interp.report_cmd_error(error),
    }
}

// helpers

fn join_args(args: &[*mut TclObj]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, &a) in args.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        out.extend_from_slice(&obj_bytes(a));
    }
    out
}

/// Set the result to the `after#<id>` token C returns for a scheduled event.
fn set_after_id(interp: &mut Interp, id: u64) {
    interp.set_result_bytes(event::after_id(id).as_bytes());
}

/// Read a variable's current `(exists, value)` snapshot for `vwait` change
/// detection (a missing variable and an empty one are distinguished).
fn read_var_snapshot(interp: &mut Interp, name: &[u8]) -> Option<Vec<u8>> {
    interp.var_get(name).map(obj_bytes)
}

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

    #[test]
    fn background_errors_use_the_configured_prefix_and_completion_options() {
        let mut interp = Interp::new();
        let result = ok(
            &mut interp,
            br"
                set events {}
                proc bgerror {message} {lappend ::events [list default $message]}
                proc record {tag message options} {
                    lappend ::events [list $tag $message [dict get $options -code] [dict get $options -errorcode]]
                }
                set default [interp bgerror {}]
                after 0 {error first}
                update
                set first $events
                set custom [interp bgerror {} {record custom}]
                after 0 {error {second message} {} EXAMPLE}
                update
                list $default $first $custom $events
            ",
        );
        assert_eq!(
            String::from_utf8_lossy(&result),
            "::tcl::Bgerror {{default first}} {record custom} {{default first} {custom {second message} 1 EXAMPLE}}"
        );
    }

    #[test]
    fn background_errors_run_at_their_idle_position() {
        assert_eq!(
            ok(
                &mut Interp::new(),
                b"set events {}; proc bgerror {msg} {lappend ::events [list default $msg]}; \
                  after 0 {error first}; after 0 {lappend ::events timer}; \
                  after idle {lappend ::events idle}; update; set events"
            ),
            b"timer idle {default first}"
        );
    }

    #[test]
    fn timer_shares_the_after_queue_on_tcl_91() {
        use tcl_dialect::TclVersion;

        let mut i = Interp::new();
        i.set_runtime_version(TclVersion::V9_0);
        assert!(ok(&mut i, b"info commands timer").is_empty());
        i.set_runtime_version(TclVersion::V9_1);
        assert_eq!(
            ok(
                &mut i,
                br"
                    set ordered {}
                    set wall [timer at 1 us {lappend ordered wall}]
                    set mono [timer in 0 micro {lappend ordered monotonic}]
                    set idle [after idle {lappend ordered idle}]
                    set discard [timer idle {error cancelled}]
                    after cancel $discard
                    set discard [after idle {error cancelled}]
                    timer cancel $discard
                    set before [list [lindex [timer info $idle] 1] [lindex [after info $mono] 1] \
                        [lrange [timer info $wall] 1 end] [llength [timer info]]]
                    timer sleep for 1 ms
                    set slept $ordered
                    proc pump {} {update}
                    pump
                    list $before $slept $ordered [timer info]
                ",
            ),
            b"{idle timer {wallclock 1} 3} {} {monotonic wall idle} {}",
        );
        assert_eq!(
            ok(
                &mut i,
                b"timer sleep until 1; timer in 1 ms {set timed yes}; vwait timed; set timed"
            ),
            b"yes"
        );
        for (script, expected) in [
            (
                "catch {timer in 1 m {}} m o; dict get $o -errorcode",
                "TCL LOOKUP INDEX unit m",
            ),
            (
                "catch {timer sleep f 0} m o; dict get $o -errorcode",
                "TCL LOOKUP INDEX option f",
            ),
            (
                "catch {timer in 9223372036854775807 us {}} m o; dict get $o -errorcode",
                "TCL TIME OVERFLOW",
            ),
            (
                "catch {timer info after#999} m o; dict get $o -errorcode",
                "TCL LOOKUP EVENT after#999",
            ),
        ] {
            assert_eq!(ok(&mut i, script.as_bytes()), expected.as_bytes());
        }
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
        let mut i = Interp::new();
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
