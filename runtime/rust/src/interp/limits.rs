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

//! `interp limit`, `interp recursionlimit` and `interp debug`: the limit set, the evaluation depth bounds and the time-limit tick.

use super::{drop_fresh, Code, Interp, WeakInterp};
use crate::obj;
use crate::obj::{Owned, TclObj};
use std::time::{Duration, Instant};
use tcl_cmd_core::interp_limit::{self, InterpLimits, LimitChange, LimitRequest, LimitType};
use tcl_core_types::RecursionLimit;

/// One interpreter's `interp limit` settings.
pub(crate) type LimitSet = InterpLimits<WeakInterp, Owned>;

/// The proc-call recursion bound (C Tcl's default `interp recursionlimit`).
pub(super) const RECURSION_LIMIT: usize = 1000;

/// A native-stack safety net over **every** script-body evaluation and nested
/// command-dispatch entry —
/// control-flow bodies (`if`/`while`/`for`/`foreach`/…), proc bodies,
/// `eval`/`uplevel`/`source`, and command substitution — checked against
/// [`Interp::eval_depth`] in [`Interp::eval_script_mode`] and the actual nested
/// dispatch depth, independently of
/// [`RECURSION_LIMIT`]/[`Interp::recursion_limit`].
///
/// This is a genuinely different concern from `recursion_limit`:
/// `recursion_limit` is the user-configurable, Tcl-visible `interp
/// recursionlimit` budget (bounding *proc-call* nesting only, matching C
/// Tcl's `iPtr->numLevels`), whereas this crate's interpreter is a
/// tree-walking evaluator — unlike C Tcl's bytecode-compiled control
/// structures (which execute via a flat instruction loop, no per-nesting-
/// level native recursion), *every* nested body here costs one more group
/// of native Rust stack frames (`eval_command` → command dispatch →
/// `eval_control_body`/`run_proc` → `eval_framed`/`eval_shared_located_body`
/// → `eval_script_mode`, recursively). C Tcl has no equivalent native-stack
/// hazard for compiled control flow, so there is no directly-analogous
/// upstream constant to match here.
///
/// Empirically measured on this crate's native (non-WASM) build, run on a
/// plain 2 MiB thread stack (`cargo test`'s per-test default — the same
/// class of ambient stack budget the analyser also runs under): unguarded
/// nested `foreach` bodies overflow the stack (SIGABRT)
/// between depth 200 and 250, and — more surprisingly — plain unbounded
/// recursive *proc calls* overflow **before ever reaching the existing
/// `RECURSION_LIMIT` of 1000**, meaning that pre-existing, purely
/// Tcl-semantic cap was never actually a safe backstop against a native
/// crash on an ordinary thread stack, let alone the smaller stack a WASM
/// host may give this module (this crate is `#[cfg(not(target_arch =
/// "wasm32"))]`-agnostic and, per this crate's `Cargo.toml`, "eventually
/// builds for wasm32 as a cdylib" — a WASM host's stack budget is entirely
/// outside this crate's control, unlike a native embedding where a caller
/// can choose to run `eval_str` on a generously-sized thread the way
/// `tcl-lsp-server`/`tcl-debugger`/etc. do).
///
/// 128 is deliberately conservative — comfortably under half the measured
/// 2 MiB-stack crash threshold, so it holds real margin even against a
/// meaningfully smaller WASM stack, while still being far more headroom
/// than realistic (even generated/templated) Tcl needs: legitimate scripts
/// essentially never combine proc-call depth, control-flow nesting, and
/// command-substitution nesting to a combined total anywhere near 128.
/// Tripping it raises the same catchable `"too many nested evaluations
/// (infinite loop?)"` error `RECURSION_LIMIT` uses — the failure mode is
/// conceptually identical (too much nesting), just caught earlier for
/// native-safety reasons independent of the user-configurable budget.
pub(super) const NATIVE_EVAL_DEPTH_LIMIT: RecursionLimit = RecursionLimit(128);

/// Whether an evaluation may not run at `depth`. Every thread allows
/// [`NATIVE_EVAL_DEPTH_LIMIT`] levels, and one with a larger stack goes on
/// while that has room, so that a script reaches its own `interp recursionlimit`.
pub(super) fn evaluation_too_deep(depth: u32) -> bool {
    NATIVE_EVAL_DEPTH_LIMIT.exceeded(depth) && !super::native_stack::has_room()
}

#[cfg(debug_assertions)]
pub(super) fn trace_native_depth_refusal(phase: &str, eval: u32, dispatch: u32) {
    if std::env::var("TCL_LSP_NATIVE_ADMISSION_DIAGNOSTIC").as_deref() == Ok("first-decline-v1") {
        eprintln!(
            "CCG_NATIVE_DEPTH_REFUSAL phase={phase} eval={eval} dispatch={dispatch} limit={}",
            NATIVE_EVAL_DEPTH_LIMIT.0
        );
    }
}

/// Build a Tcl dict (flat key/value list) object from `pairs`, releasing the
/// builder's references once the list has taken its own.
fn dict_obj(interp: &Interp, pairs: &[(&[u8], Vec<u8>)]) -> *mut TclObj {
    let mut elems: Vec<*mut TclObj> = Vec::with_capacity(pairs.len() * 2);
    for (k, v) in pairs {
        elems.push(obj::new_string_bytes(k));
        elems.push(obj::new_string_bytes(v));
    }
    let list = interp.new_list_object(&elems);
    for e in elems {
        drop_fresh(e);
    }
    list
}

/// `interp debug`'s one option word (`debugTypes[]`, `tclInterp.c`): C resolves
/// it with `Tcl_GetIndexFromObj(…, "debug option", 0)`, so `-f`/`-fr`
/// abbreviate and a miss is `bad debug option "…": must be -frame` — a
/// one-entry table is never `ambiguous`, not even for the empty word. Shared
/// with the bytecode VM through the one `tcl-cmd-core::prefix` matcher.
const DEBUG_OPTIONS: tcl_cmd_core::prefix::OptionTable<'static, &[u8]> =
    tcl_cmd_core::prefix::OptionTable::abbreviating("debug option", &[b"-frame"]);

impl Interp {
    /// `interp debug ?-frame ?bool??` on this interp. Returns the fresh result
    /// object (the `-frame N` dict, or the bool), or the error-message bytes.
    /// `-frame` is a one-way latch: setting it to false once true keeps it true.
    pub(crate) fn debug_apply(
        &mut self,
        opts: &[*mut TclObj],
    ) -> Result<*mut TclObj, tcl_cmd_core::CmdError> {
        let frame_byte: &[u8] = if self.debug_frame.get() { b"1" } else { b"0" };
        match opts.len() {
            0 => Ok(dict_obj(self, &[(b"-frame", frame_byte.to_vec())])),
            1 => {
                self.native_static_option_index(
                    opts[0],
                    DEBUG_OPTIONS.names(),
                    false,
                    "debug option",
                )?;
                Ok(obj::new_string_bytes(frame_byte))
            }
            _ => {
                self.native_static_option_index(
                    opts[0],
                    DEBUG_OPTIONS.names(),
                    false,
                    "debug option",
                )?;
                if crate::typed_value::native_boolean(opts[1], self.native_invocation_dialect())? {
                    self.invalidate_interpreter_policy();
                    self.debug_frame.set(true);
                }
                let frame_byte: &[u8] = if self.debug_frame.get() { b"1" } else { b"0" };
                Ok(obj::new_string_bytes(frame_byte))
            }
        }
    }

    /// `interp recursionlimit` get / set on this interp. `newlimit` is the
    /// optional new limit, read as the release reads it;
    /// returns the resulting limit, or the error the caller should raise (the
    /// typed read's, or `recursion limit must be > 0`). Each interp keeps its
    /// own limit, so a child raising its limit leaves the parent's untouched.
    pub(crate) fn recursion_limit_apply(
        &mut self,
        newlimit: Option<*mut TclObj>,
    ) -> Result<i64, tcl_cmd_core::CmdError> {
        match newlimit {
            None => Ok(self.recursion_limit.get() as i64),
            Some(word) => {
                let version = self.runtime_version();
                let n = interp_limit::read_recursion_limit(self, version, &word)?;
                self.invalidate_interpreter_policy();
                self.recursion_limit
                    .set(usize::try_from(n).unwrap_or(usize::MAX));
                Ok(n)
            }
        }
    }

    /// Query or change `limit` of the interpreter at `path`. `None` means that
    /// an option has no value.
    pub(crate) fn limit_apply(
        &mut self,
        path: &[Vec<u8>],
        limit: LimitType,
        words: &[*mut TclObj],
    ) -> Option<Result<LimitRequest<*mut TclObj>, tcl_cmd_core::CmdError>> {
        if path.is_empty() {
            return Some(Err(interp_limit::own_limits_error()));
        }
        let caller = self.downgrade();
        let view = self.with_child_path(path, |child| {
            child.limits.borrow().view(&caller, limit, Clone::clone)
        })?;
        let view = view.map_command(|script| script.as_ptr());
        let version = self.runtime_version();
        let request = match interp_limit::read_request(self, version, limit, &view, words) {
            Ok(LimitRequest::Change(change)) => change,
            answer => return Some(answer),
        };
        self.with_child_path(path, |child| child.adopt_limits(&caller, limit, request))?;
        Some(Ok(LimitRequest::Answer(obj::new_string_bytes(b""))))
    }

    fn adopt_limits(
        &self,
        caller: &WeakInterp,
        limit: LimitType,
        change: LimitChange<*mut TclObj>,
    ) {
        self.invalidate_interpreter_policy();
        self.invalidate_ordinary_entry_observation();
        self.cancellation.borrow_mut().lift_limit();
        self.limits
            .borrow_mut()
            .apply(caller, limit, change, Owned::retain);
    }

    /// Give this interpreter a command limit of its own, as its parent could.
    #[cfg(test)]
    pub(crate) fn limit_commands(&mut self, count: &[u8]) {
        let caller = self.downgrade();
        let limit = LimitType::Commands;
        let words =
            [b"-value".as_slice(), count].map(|word| Owned::fresh(obj::new_string_bytes(word)));
        let words = words.each_ref().map(Owned::as_ptr);
        let view = self
            .limits
            .borrow()
            .view(&caller, limit, Clone::clone)
            .map_command(|script| script.as_ptr());
        let version = self.runtime_version();
        let Ok(LimitRequest::Change(change)) =
            interp_limit::read_request(self, version, limit, &view, &words)
        else {
            panic!("command limit of {count:?}");
        };
        self.adopt_limits(&caller, limit, change);
    }

    fn time_limit_passed(&self, now: i128) -> bool {
        let deadline = self.limits.borrow().deadline_millis();
        deadline.is_some_and(|deadline| now >= deadline)
    }

    /// Count one loop iteration or command, and compare the clock with the
    /// `time` limit when that is due.
    pub(crate) fn limit_check_tick(&mut self) -> Option<Code> {
        if let Some(code) = self.charge_tick() {
            return Some(code);
        }
        self.charge_script_limits()
    }

    /// Charge one command or loop iteration against this interpreter's
    /// `interp limit` settings.
    pub(crate) fn charge_script_limits(&mut self) -> Option<Code> {
        let count = self.cmd_count();
        let (commands, time) = {
            let mut limits = self.limits.borrow_mut();
            (limits.commands_exceeded(count), limits.time_check_due())
        };
        if commands {
            self.run_limit_handlers(LimitType::Commands);
            if self.limits.borrow().commands_exceeded(self.cmd_count()) {
                return Some(self.exceed_script_limit(LimitType::Commands));
            }
        }
        if time {
            self.check_time_limit()
        } else {
            None
        }
    }

    /// Compare the clock with the `time` limit now.
    pub(crate) fn check_time_limit(&mut self) -> Option<Code> {
        self.limits.borrow().deadline_millis()?;
        let now = self.host().clock().now_millis();
        if !self.time_limit_passed(now) {
            return None;
        }
        self.run_limit_handlers(LimitType::Time);
        self.time_limit_passed(now)
            .then(|| self.exceed_script_limit(LimitType::Time))
    }

    /// The breach of a limit this interpreter has already outrun.
    pub(crate) fn check_script_limits(&mut self) -> Option<Code> {
        if self.limits.borrow().commands_exceeded(self.cmd_count()) {
            return Some(self.exceed_script_limit(LimitType::Commands));
        }
        self.check_time_limit()
    }

    /// Sleep until `deadline`, or fail once the `time` limit passes.
    pub(crate) fn sleep_within_limit(&mut self, deadline: Instant) -> Option<Code> {
        loop {
            if let Some(exceeded) = self.check_time_limit() {
                return Some(exceeded);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            std::thread::sleep(
                self.time_until_limit()
                    .map_or(left, |limit| limit.min(left)),
            );
        }
    }

    /// The time left before the `time` limit, if one is set.
    pub(crate) fn time_until_limit(&self) -> Option<Duration> {
        let deadline = self.limits.borrow().deadline_millis()?;
        let left = deadline - self.host().clock().now_millis();
        Some(Duration::from_millis(
            u64::try_from(left.max(0)).unwrap_or(u64::MAX),
        ))
    }

    /// Run the callbacks other interpreters set on `limit`, each in its own
    /// interpreter, where a failure becomes a background error.
    #[cold]
    fn run_limit_handlers(&mut self, limit: LimitType) {
        let mut after = None;
        loop {
            let handler = self.limits.borrow_mut().start_handler(limit, after);
            let Some((id, owner, script)) = handler else {
                return;
            };
            after = Some(id);
            if let Some(mut owner) = owner.upgrade() {
                owner.while_active(|owner| {
                    let code = owner.eval_original_event(script.as_ptr());
                    if code != Code::Ok && !owner.host_refusal_pending() {
                        owner.queue_background_error(code, None);
                    }
                });
            }
            self.limits.borrow_mut().finish_handler(id);
        }
    }

    /// Fail the running evaluation past a `commands` or `time` limit. Nothing
    /// it runs can catch the error.
    #[cold]
    fn exceed_script_limit(&mut self, limit: LimitType) -> Code {
        let message = match limit {
            LimitType::Commands => crate::budget::LimitKind::Commands,
            LimitType::Time => crate::budget::LimitKind::WallClock,
        }
        .message();
        let code = limit.error_code(self.runtime_version());
        self.cancellation
            .borrow_mut()
            .exceed_limit(message.to_vec(), code.clone());
        self.error_with_code(message, &code)
    }
}
