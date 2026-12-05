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

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use tcl_runtime_api::{Code, Completion};

use crate::interp::{Vm, err, ok};
use crate::value::Value;

/// A scheduled timer event (`after ms script`); `after 0` has a now-deadline.
struct TimerEv {
    id: u64,
    deadline: Instant,
    seq: u64,
    script: String,
}

/// An idle-queue entry: an `after idle` script, or a background error
/// waiting for its handler (C's `HandleBgErrors` idle callback).
enum Idle {
    Script(String),
    BgError { message: Value, options: Value },
}

/// What the loop runs next.
enum Ready {
    Script(String),
    BgError { message: Value, options: Value },
}

impl From<Idle> for Ready {
    fn from(idle: Idle) -> Self {
        match idle {
            Idle::Script(script) => Self::Script(script),
            Idle::BgError { message, options } => Self::BgError { message, options },
        }
    }
}

/// The pending event set: due-ordered timers + a FIFO idle queue.
#[derive(Default)]
pub(crate) struct EventQueue {
    timers: Vec<TimerEv>,
    idle: VecDeque<(u64, Idle)>,
    next_id: u64,
    seq: u64,
}

impl EventQueue {
    fn fresh_id(&mut self) -> u64 {
        // C's `after` ids are 0-based (the first scheduled event is `after#0`).
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Schedule a timer event `ms` from now; returns its `after#<id>` number.
    fn push_timer(&mut self, ms: u64, script: String) -> u64 {
        let id = self.fresh_id();
        self.seq += 1;
        self.timers.push(TimerEv {
            id,
            deadline: Instant::now() + Duration::from_millis(ms),
            seq: self.seq,
            script,
        });
        id
    }

    /// Schedule an idle event; returns its id.
    fn push_idle(&mut self, script: String) -> u64 {
        let id = self.fresh_id();
        self.idle.push_back((id, Idle::Script(script)));
        id
    }

    /// Queue a background error for the handler (`Tcl_BackgroundException`).
    pub(crate) fn push_bg_error(&mut self, message: Value, options: Value) {
        let id = self.fresh_id();
        self.idle
            .push_back((id, Idle::BgError { message, options }));
    }

    fn remove_idle_script(&mut self, matches: impl Fn(u64, &str) -> bool) -> Option<String> {
        let p = self
            .idle
            .iter()
            .position(|(i, e)| matches!(e, Idle::Script(s) if matches(*i, s)))?;
        match self.idle.remove(p) {
            Some((_, Idle::Script(s))) => Some(s),
            _ => None,
        }
    }

    /// Cancel by id (`after#<id>`); returns the removed script, if any.
    fn cancel_id(&mut self, id: u64) -> Option<String> {
        if let Some(p) = self.timers.iter().position(|t| t.id == id) {
            return Some(self.timers.remove(p).script);
        }
        self.remove_idle_script(|i, _| i == id)
    }

    /// Cancel by exact script text; returns the removed script, if any.
    fn cancel_script(&mut self, script: &str) -> Option<String> {
        if let Some(p) = self.timers.iter().position(|t| t.script == script) {
            return Some(self.timers.remove(p).script);
        }
        self.remove_idle_script(|_, s| s == script)
    }

    fn is_empty(&self) -> bool {
        self.timers.is_empty() && self.idle.is_empty()
    }

    /// The earliest timer deadline (to know how long `vwait` may sleep).
    fn earliest_deadline(&self) -> Option<Instant> {
        self.timers.iter().map(|t| t.deadline).min()
    }

    /// Pop the next event whose time has come: a due timer (earliest deadline,
    /// then scheduling order), else an idle event. `None` if nothing is ready
    /// yet (a future timer remains) or the queue is empty.
    fn pop_ready(&mut self, now: Instant) -> Option<Ready> {
        let due = self
            .timers
            .iter()
            .enumerate()
            .filter(|(_, t)| t.deadline <= now)
            .min_by_key(|(_, t)| (t.deadline, t.seq))
            .map(|(i, _)| i);
        if let Some(i) = due {
            return Some(Ready::Script(self.timers.remove(i).script));
        }
        // No due timer: an idle event runs only when no timer is *due*.
        self.pop_idle()
    }

    /// Pop the next idle event only (never a timer) — `update idletasks` drains
    /// idle handlers but must not run due timer events.
    fn pop_idle(&mut self) -> Option<Ready> {
        self.idle.pop_front().map(|(_, e)| e.into())
    }
}

pub(crate) fn register(vm: &mut Vm) {
    vm.register("after", cmd_after);
    vm.register("vwait", cmd_vwait);
    vm.register("update", cmd_update);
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
            let id = vm.events.push_idle(script);
            ok(after_id(id))
        }
        "cancel" => {
            if args.len() < 2 {
                return err("wrong # args: should be \"after cancel id|command\"");
            }
            let arg = args[1].to_str();
            if let Some(id) = parse_after_id(&arg) {
                vm.events.cancel_id(id);
            } else {
                let script = join_args(&args[1..]);
                vm.events.cancel_script(&script);
            }
            ok(Value::empty())
        }
        // Minimal `after info`: C lists pending ids / a given id's handler; we
        // report empty (nothing depends on the detail, and it never lies about
        // scheduling — a cancelled/fired event is simply absent).
        "info" => ok(Value::empty()),
        _ => {
            // A wide-integer delay, a negative one taken as 0.
            let Ok(ms) = args[0].as_int() else {
                return crate::command::err_with_code(
                    format!("bad argument \"{word}\": must be cancel, idle, info, or an integer"),
                    &tcl_syntax::list::join_list(["TCL", "LOOKUP", "INDEX", "argument", &word]),
                );
            };
            let ms = u64::try_from(ms).unwrap_or(0);
            if args.len() == 1 {
                // Bare delay: block, servicing events, until `ms` elapses.
                return delay(vm, ms);
            }
            let script = join_args(&args[1..]);
            let id = vm.events.push_timer(ms, script);
            ok(after_id(id))
        }
    }
}

/// `vwait varName` — run the event loop until `varName` is written, returning
/// when its value changes. Returns immediately (after draining) if no events
/// remain and the variable never changes, so a missing event source cannot hang.
fn cmd_vwait(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [name] = args else {
        return err("wrong # args: should be \"vwait name\"");
    };
    let name = name.to_str();
    let before = var_snapshot(vm, &name);
    loop {
        if var_snapshot(vm, &name) != before {
            break;
        }
        if vm.events.is_empty() {
            // Nothing left to service and the variable is unchanged: C reports
            // "can't wait … would wait forever"; we return so a missing event
            // source does not hang.
            break;
        }
        if let Some(c) = process_one(vm) {
            return c;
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
    let now = Instant::now();
    loop {
        let script = if idletasks {
            vm.events.pop_idle()
        } else {
            vm.events.pop_ready(now)
        };
        let Some(ready) = script else { break };
        run_ready(vm, ready);
    }
    ok(Value::empty())
}

/// Process exactly one event, sleeping until the earliest timer is due if none
/// is ready yet. Returns `Some(error)` only if an event handler's error should
/// propagate (it never does today — handler errors go to `bgerror`), else `None`.
fn process_one(vm: &mut Vm) -> Option<Completion<Value>> {
    let now = Instant::now();
    if let Some(ready) = vm.events.pop_ready(now) {
        run_ready(vm, ready);
        return None;
    }
    // Nothing ready: wait until the earliest timer deadline, then retry.
    if let Some(d) = vm.events.earliest_deadline() {
        let wait = d.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            std::thread::sleep(wait.min(Duration::from_millis(50)));
        }
        let now = Instant::now();
        if let Some(ready) = vm.events.pop_ready(now) {
            run_ready(vm, ready);
        }
    }
    None
}

/// Bare `after ms`: block, servicing events, until `ms` has elapsed.
fn delay(vm: &mut Vm, ms: u64) -> Completion<Value> {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        if vm.events.is_empty() {
            let remaining = end.saturating_duration_since(Instant::now());
            std::thread::sleep(remaining.min(Duration::from_millis(50)));
        } else {
            process_one(vm);
        }
    }
    ok(Value::empty())
}

fn run_ready(vm: &mut Vm, ready: Ready) {
    match ready {
        Ready::Script(script) => run_event(vm, &script),
        Ready::BgError { message, options } => report_bg_error(vm, &message, &options),
    }
}

/// Evaluate one event script at the global level; a script error is reported as
/// a background error (C routes event-handler errors to `bgerror`), never
/// propagated out of the loop.
fn run_event(vm: &mut Vm, script: &str) {
    match vm.eval_source(script) {
        Ok(c) if c.code == Code::Error => {
            vm.append_error_frame_text("\n    (\"after\" script)");
            let options = vm.digest_catch_options(&c);
            report_bg_error(vm, &c.result, &options);
        }
        Ok(_) => {}
        Err(e) => {
            let message = Value::string(e.message);
            let options = Value::list(vec![
                Value::string("-code"),
                Value::int(1),
                Value::string("-level"),
                Value::int(0),
                Value::string("-errorinfo"),
                message.clone(),
            ]);
            report_bg_error(vm, &message, &options);
        }
    }
}

/// Report a background error the way C's `HandleBgErrors` does: call an
/// `interp bgerror` prefix with the message and options; else C's default
/// `::tcl::Bgerror`, which sets `errorInfo`/`errorCode` and calls a `bgerror`
/// command, or prints the `errorInfo` to stderr when there is none. An error
/// from the handler itself is swallowed — it must not escape the loop.
fn report_bg_error(vm: &mut Vm, message: &Value, options: &Value) {
    let field = |key: &str| crate::command::opt_get(options, key).map(|v| v.to_str().to_string());
    let info = field("-errorinfo").unwrap_or_else(|| message.to_str().to_string());
    match vm.bgerror_handler_prefix() {
        Some(prefix) => {
            let script = format!(
                "{prefix} {} {}",
                tcl_syntax::list::list_element(&message.to_str()),
                tcl_syntax::list::list_element(&options.to_str())
            );
            let _ = vm.eval_source(&script);
        }
        None if vm.lookup_command("bgerror").is_some() => {
            let code = field("-errorcode").unwrap_or_else(|| "NONE".to_string());
            vm.publish_error(&info, &Value::string(code));
            let script = format!(
                "bgerror {}",
                tcl_syntax::list::list_element(&message.to_str())
            );
            let _ = vm.eval_source(&script);
        }
        None => vm.report_stderr_text(&info),
    }
    let _ = vm.take_error_info();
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
    Value::string(format!("after#{id}"))
}

fn parse_after_id(s: &str) -> Option<u64> {
    s.strip_prefix("after#")?.parse::<u64>().ok()
}

/// A variable's current value for `vwait` change detection (`None` = unset).
fn var_snapshot(vm: &Vm, name: &str) -> Option<String> {
    vm.get_var(name).map(|v| v.to_str().to_string())
}
