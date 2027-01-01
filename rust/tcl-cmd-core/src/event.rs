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

//! The pending `after` and `timer` callbacks and the Tcl 9.1 timer ensemble.

use std::ops::ControlFlow;
use std::time::Duration;

use tcl_dialect::TclVersion;
use tcl_syntax::list::join_list;
use tcl_syntax::value::ValueError;

use std::collections::VecDeque;

use crate::CmdError;
use crate::prefix::{OptionTable, Resolution, scan};

const MICROS_PER_MILLISECOND: i64 = 1_000;
const MICROS_PER_SECOND: i64 = 1_000_000;
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Default handler prefix reported by `interp bgerror`.
pub const DEFAULT_BGERROR_PREFIX: &str = "::tcl::Bgerror";

/// What running a handler whose interpreter an earlier report deleted fails with.
pub const DELETED_INTERPRETER: &str = "attempt to call eval in deleted interpreter";

/// The frame `after` adds to the trace of a script that did not complete normally.
pub const AFTER_SCRIPT_FRAME: &str = "\"after\" script";

/// The frame `vwait` adds to the report of a time limit that ended its wait.
pub const WAIT_FRAME: &str = "while waiting for event";

/// The event completion [`DEFAULT_BGERROR_PREFIX`] is handed, read from its
/// message and return-options arguments.
pub struct BackgroundCompletion {
    code: i32,
}

impl BackgroundCompletion {
    /// Read the `-level` and `-code` options, in the order C checks them.
    /// `None` when the event completed normally and there is nothing to report.
    ///
    /// # Errors
    ///
    /// Returns an error for a missing option or one `integer` cannot read.
    pub fn read<V>(
        level: Option<V>,
        code: Option<V>,
        release: tcl_dialect::TclVersion,
        mut integer: impl FnMut(V) -> Result<i32, CmdError>,
    ) -> Result<Option<Self>, CmdError> {
        let mut read = |value: Option<V>, name| {
            value
                .ok_or_else(|| missing_return_option(name, release))
                .and_then(&mut integer)
        };
        let level = read(level, "-level")?;
        let code = read(code, "-code")?;
        let code = if level == 0 { code } else { 2 };
        Ok((code != 0).then_some(Self { code }))
    }

    /// The text to report in place of the completion's own result, which only
    /// an error's result is. It also leads the published `errorInfo`.
    #[must_use]
    pub fn replacement_message(&self) -> Option<String> {
        (self.code != 1).then(|| crate::error::unexpected_result_message(self.code.into()))
    }
}

fn missing_return_option(name: &str, release: tcl_dialect::TclVersion) -> CmdError {
    let message = format!("missing return option \"{name}\"");
    if release < tcl_dialect::TclVersion::V8_6 {
        CmdError::new(message)
    } else {
        CmdError::with_error_code(message, "TCL ARGUMENT MISSING")
    }
}

/// Tcl requires a nonempty list for a configured background-error handler.
#[must_use]
pub fn invalid_bgerror_prefix(release: tcl_dialect::TclVersion) -> CmdError {
    let message = "cmdPrefix must be list of length >= 1";
    if release < tcl_dialect::TclVersion::V8_6 {
        CmdError::new(message)
    } else {
        CmdError::with_error_code(message, "TCL OPERATION INTERP BGERRORFORMAT")
    }
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub(crate) fn monotonic_now() -> i64 {
    use std::sync::OnceLock;
    use std::time::Instant;

    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let elapsed = ORIGIN.get_or_init(Instant::now).elapsed().as_micros();
    i64::try_from(elapsed).unwrap_or(i64::MAX).saturating_add(1)
}

// Bare WASM has neither an OS monotonic clock nor a synchronous wait.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub(crate) const fn monotonic_now() -> i64 {
    1
}

const CAN_WAIT: bool = !cfg!(all(target_arch = "wasm32", target_os = "unknown"));

fn unsupported() -> CmdError {
    CmdError::with_error_code(
        "timed waits are unsupported on this platform",
        "TCL UNSUPPORTED",
    )
}

/// Wait without handling events.
///
/// # Errors
///
/// Returns an error if the target cannot block.
pub fn wait(duration: Duration) -> Result<(), CmdError> {
    if duration.is_zero() {
        return Ok(());
    }
    if !CAN_WAIT {
        return Err(unsupported());
    }
    std::thread::sleep(duration);
    Ok(())
}

/// A scheduling deadline in microseconds on one of the two independent clocks.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Deadline {
    Monotonic(i64),
    Wallclock(i64),
}

impl Deadline {
    fn remaining(self, monotonic: i64, wallclock: i128) -> Duration {
        let micros = match self {
            Self::Monotonic(time) => i128::from(time) - i128::from(monotonic),
            Self::Wallclock(time) => i128::from(time).saturating_sub(wallclock),
        };
        Duration::from_micros(u64::try_from(micros.clamp(0, i128::from(u64::MAX))).unwrap_or(0))
    }

    fn description(self) -> (&'static str, i64) {
        match self {
            Self::Monotonic(time) => ("monotonic", time),
            Self::Wallclock(time) => ("wallclock", time),
        }
    }
}

struct Event<S, I> {
    interp: I,
    id: Option<u64>,
    /// Its place in the order of registration, which decides what a [`Round`]
    /// that is under way may still run.
    sequence: u64,
    deadline: Option<Deadline>,
    callback: EventCallback<S>,
}

impl<S, I> Event<S, I> {
    fn is_due(&self, monotonic: i64, wallclock: i128) -> bool {
        self.deadline
            .is_none_or(|deadline| deadline.remaining(monotonic, wallclock).is_zero())
    }
}

/// One ready callback from the shared event queue.
pub enum EventCallback<S> {
    /// Script registered by `after` or `timer`.
    Script(S),
    /// Internal idle callback for an interpreter's pending background errors.
    BackgroundErrors,
}

/// C's three handler lists, in the order an event loop serves them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Queue {
    Monotonic,
    Wallclock,
    Idle,
}

impl Queue {
    const fn of(deadline: Option<Deadline>) -> Self {
        match deadline {
            Some(Deadline::Monotonic(_)) => Self::Monotonic,
            Some(Deadline::Wallclock(_)) => Self::Wallclock,
            None => Self::Idle,
        }
    }
}

/// The callbacks one call of C's `Tcl_DoOneEvent` runs: every timer that is
/// due, or every idle callback where none is. Callbacks registered while a
/// queue is being served wait for the next round.
pub struct Round {
    waiting: std::vec::IntoIter<Queue>,
    serving: Option<Serving>,
}

#[derive(Clone, Copy)]
struct Serving {
    queue: Queue,
    /// The first sequence number that is too new for this round.
    end: u64,
    monotonic: i64,
    wallclock: i128,
}

/// Reports share one idle callback from the first report until the drain ends.
pub struct BackgroundErrors<E> {
    pending: VecDeque<E>,
    scheduled: bool,
}

impl<E> Default for BackgroundErrors<E> {
    fn default() -> Self {
        Self {
            pending: VecDeque::new(),
            scheduled: false,
        }
    }
}

impl<E> BackgroundErrors<E> {
    /// Queue a report and return whether the caller needs to schedule an idle callback.
    pub fn push(&mut self, error: E) -> bool {
        self.pending.push_back(error);
        !std::mem::replace(&mut self.scheduled, true)
    }

    /// Take the next report. An empty queue ends the active drain.
    pub fn next_report(&mut self) -> Option<E> {
        let report = self.pending.pop_front();
        if report.is_none() {
            self.scheduled = false;
        }
        report
    }

    /// Discard the remaining reports when a handler returns `break`.
    pub fn discard(&mut self) {
        self.pending.clear();
        self.scheduled = false;
    }
}

/// A shared timer and idle queue whose entries are owned by interpreters.
pub struct EventQueue<S, I> {
    pending: Vec<Event<S, I>>,
    next_id: u64,
    next_sequence: u64,
}

impl<S: Clone + PartialEq, I: PartialEq> EventQueue<S, I> {
    /// Start with the engine's initial event ID.
    #[must_use]
    pub const fn new(first_id: u64) -> Self {
        Self {
            pending: Vec::new(),
            next_id: first_id,
            next_sequence: 0,
        }
    }

    fn push(
        &mut self,
        interp: I,
        id: Option<u64>,
        deadline: Option<Deadline>,
        callback: EventCallback<S>,
    ) {
        let sequence = self.next_sequence;
        self.next_sequence += 1;
        self.pending.push(Event {
            interp,
            id,
            sequence,
            deadline,
            callback,
        });
    }

    fn schedule(&mut self, interp: I, deadline: Option<Deadline>, script: S) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.push(interp, Some(id), deadline, EventCallback::Script(script));
        id
    }

    /// Schedule the internal background-error handler without allocating a Tcl event ID.
    pub fn schedule_background_errors(&mut self, interp: I) {
        self.push(interp, None, None, EventCallback::BackgroundErrors);
    }

    /// Schedule an `after` script or idle callback.
    pub fn schedule_after(&mut self, interp: I, delay_ms: Option<u64>, script: S) -> u64 {
        let deadline = delay_ms.map(|ms| {
            let delay = i64::try_from(ms).unwrap_or(i64::MAX);
            Deadline::Monotonic(
                monotonic_now().saturating_add(delay.saturating_mul(MICROS_PER_MILLISECOND)),
            )
        });
        self.schedule(interp, deadline, script)
    }

    /// Remove the newest callback with this script, falling back to an ID.
    pub fn cancel_after(&mut self, interp: &I, script: &S, id: Option<u64>) {
        if let Some(index) = self.pending.iter().rposition(|event| {
            &event.interp == interp
                && matches!(&event.callback, EventCallback::Script(s) if s == script)
        }) {
            self.pending.remove(index);
        } else if let Some(id) = id {
            self.cancel_id(interp, id);
        }
    }

    fn cancel_id(&mut self, interp: &I, id: u64) {
        if let Some(index) = self
            .pending
            .iter()
            .position(|event| &event.interp == interp && event.id == Some(id))
        {
            self.pending.remove(index);
        }
    }

    /// Drop callbacks for interpreters that can no longer run them.
    pub fn retain_interpreters(&mut self, mut retain: impl FnMut(&I) -> bool) {
        self.pending.retain(|event| retain(&event.interp));
    }

    /// The list of IDs, or an individual callback's script and kind.
    ///
    /// # Errors
    ///
    /// Returns a lookup error for a specified ID with no pending callback.
    pub fn info(
        &self,
        interp: &I,
        id: Option<&str>,
        timer: bool,
    ) -> Result<EventInfo<S>, CmdError> {
        let Some(id) = id else {
            let ids = self
                .pending
                .iter()
                .rev()
                .filter(|event| &event.interp == interp)
                .filter_map(|event| event.id)
                .map(after_id);
            return Ok(EventInfo::Ids(join_list(ids)));
        };
        if let Some(event) = parse_after_id(id).and_then(|id| {
            self.pending
                .iter()
                .find(|event| &event.interp == interp && event.id == Some(id))
        }) && let EventCallback::Script(script) = &event.callback
        {
            let (kind, time) = match event.deadline {
                None => ("idle", None),
                Some(deadline) if timer => {
                    let (kind, time) = deadline.description();
                    (kind, Some(time))
                }
                Some(_) => ("timer", None),
            };
            return Ok(EventInfo::Callback {
                script: script.clone(),
                kind,
                time,
            });
        }
        Err(CmdError::with_error_code(
            format!("event \"{id}\" doesn't exist"),
            join_list(["TCL", "LOOKUP", "EVENT", id]),
        ))
    }

    /// Whether there are any pending callbacks.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Time to wait before polling again. Taking a new wall-clock reading
    /// each poll lets the event loop observe clock adjustments.
    #[must_use]
    pub fn next_wait(&self, wallclock: i128) -> Option<Duration> {
        let monotonic = monotonic_now();
        self.pending
            .iter()
            .filter_map(|event| event.deadline)
            .map(|deadline| deadline.remaining(monotonic, wallclock).min(POLL_INTERVAL))
            .min()
    }

    /// Start a round over the timers that are due, or over the idle callbacks
    /// where none is.
    #[must_use]
    pub fn round(&self, wallclock: i128) -> Round {
        let monotonic = monotonic_now();
        let timers: Vec<_> = [Queue::Monotonic, Queue::Wallclock]
            .into_iter()
            .filter(|&queue| {
                self.first(queue)
                    .is_some_and(|index| self.pending[index].is_due(monotonic, wallclock))
            })
            .collect();
        if timers.is_empty() {
            return Self::idle_round();
        }
        Round {
            waiting: timers.into_iter(),
            serving: None,
        }
    }

    /// Start a round over the idle callbacks without servicing timers.
    #[must_use]
    pub fn idle_round() -> Round {
        Round {
            waiting: vec![Queue::Idle].into_iter(),
            serving: None,
        }
    }

    /// Take the next callback of `round`. Each queue reads its clock once, as
    /// the round comes to it.
    pub fn next(&mut self, round: &mut Round, wallclock: i128) -> Option<(I, EventCallback<S>)> {
        loop {
            let serving = match round.serving {
                Some(serving) => serving,
                None => *round.serving.insert(Serving {
                    queue: round.waiting.next()?,
                    end: self.next_sequence,
                    monotonic: monotonic_now(),
                    wallclock,
                }),
            };
            if let Some(index) = self.first(serving.queue)
                && self.pending[index].sequence < serving.end
                && self.pending[index].is_due(serving.monotonic, serving.wallclock)
            {
                let event = self.pending.remove(index);
                return Some((event.interp, event.callback));
            }
            round.serving = None;
        }
    }

    /// Where the callback `queue` runs first is pending. Equal deadlines keep
    /// the order of registration.
    fn first(&self, queue: Queue) -> Option<usize> {
        self.pending
            .iter()
            .enumerate()
            .filter(|(_, event)| Queue::of(event.deadline) == queue)
            .min_by_key(|(_, event)| event.deadline)
            .map(|(index, _)| index)
    }
}

/// Result of querying the shared event queue.
pub enum EventInfo<S> {
    Ids(String),
    Callback {
        script: S,
        kind: &'static str,
        time: Option<i64>,
    },
}

/// Tcl's printable identifier for an `after` or `timer` callback.
#[must_use]
pub fn after_id(id: u64) -> String {
    format!("after#{id}")
}

/// The milliseconds `after`'s first argument `word`, no subcommand, delays
/// by, `read` being its integer read. 8.4 reads one that starts with a sign
/// or a digit, passing its refusal on, and later releases any. 9.1 refuses a
/// delay whose end its clock can't hold.
///
/// # Errors
/// Returns the release's refusal of a `word` that is no delay.
pub fn after_delay(
    word: &str,
    read: Result<i64, ValueError>,
    release: TclVersion,
) -> Result<i64, CmdError> {
    if release == TclVersion::V8_4 {
        return if word.starts_with(|first: char| matches!(first, '+' | '-' | '0'..='9')) {
            Ok(read?)
        } else {
            Err(CmdError::new(format!(
                "bad argument \"{word}\": must be cancel, idle, info, or a number"
            )))
        };
    }
    let delay = read.map_err(|_| {
        let message = format!("bad argument \"{word}\": must be cancel, idle, info, or an integer");
        if release == TclVersion::V8_5 {
            CmdError::new(message)
        } else {
            CmdError::with_error_code(
                message,
                join_list(["TCL", "LOOKUP", "INDEX", "argument", word]),
            )
        }
    })?;
    if release >= TclVersion::V9_1 {
        let micros = duration_us(delay, None, MICROS_PER_MILLISECOND)?;
        monotonic_deadline(micros)?;
    }
    Ok(delay)
}

/// Interpret a printable callback ID from the shared queue.
#[must_use]
pub fn parse_after_id(id: &str) -> Option<u64> {
    id.strip_prefix("after#")?.parse().ok()
}

/// An immediate command result or a request to block without servicing events.
pub enum TimerResult<S> {
    Empty,
    Scheduled(u64),
    Info(EventInfo<S>),
    Sleep(Deadline),
}

const SUBCOMMANDS: &[&str] = &["at", "cancel", "idle", "in", "info", "sleep"];
const UNITS: OptionTable<'_> = OptionTable::abbreviating(
    "unit",
    &["us", "microseconds", "milliseconds", "ms", "s", "seconds"],
);
const SLEEP_MODES: OptionTable<'_> = OptionTable::exact_only("option", &["for", "until"]);

fn wrong_args(usage: &str) -> CmdError {
    CmdError::with_error_code(
        format!("wrong # args: should be \"{usage}\""),
        "TCL WRONGARGS",
    )
}

fn too_far() -> CmdError {
    CmdError::with_error_code("time too far away", "TCL TIME OVERFLOW")
}

fn duration_us(time: i64, unit: Option<&str>, default_scale: i64) -> Result<i64, CmdError> {
    let scale = if let Some(unit) = unit {
        let index = UNITS
            .index_of_str(unit)
            .map_err(|error| CmdError::lookup_index(error.into_message(), "unit", unit))?;
        [
            1,
            1,
            MICROS_PER_MILLISECOND,
            MICROS_PER_MILLISECOND,
            MICROS_PER_SECOND,
            MICROS_PER_SECOND,
        ][index]
    } else {
        default_scale
    };
    let time = time.max(0);
    if scale > 1 && time >= i64::MAX / scale {
        return Err(too_far());
    }
    Ok(time * scale)
}

fn monotonic_deadline(time_us: i64) -> Result<Deadline, CmdError> {
    monotonic_now()
        .checked_add(time_us)
        .map(Deadline::Monotonic)
        .ok_or_else(too_far)
}

fn deadline(time_us: i64, monotonic: bool) -> Result<Deadline, CmdError> {
    if monotonic {
        if !CAN_WAIT && time_us != 0 {
            return Err(unsupported());
        }
        monotonic_deadline(time_us)
    } else {
        Ok(Deadline::Wallclock(time_us))
    }
}

/// Execute the portable part of the Tcl 9.1 `timer` ensemble.
///
/// # Errors
///
/// Reports invalid subcommands, arity, times, units, sleep modes and event IDs.
pub fn timer<V, S: Clone + PartialEq, I: PartialEq>(
    events: &mut EventQueue<S, I>,
    interp: I,
    args: &[V],
    word: impl Fn(&V) -> String,
    wide_int: impl Fn(&V) -> Result<i64, CmdError>,
    script: impl Fn(&V) -> S,
) -> Result<TimerResult<S>, CmdError> {
    let Some((subcommand, args)) = args.split_first() else {
        return Err(wrong_args("timer subcommand ?arg ...?"));
    };
    let subcommand = word(subcommand);
    let index = match scan(SUBCOMMANDS, subcommand.as_bytes(), false) {
        Resolution::Exact(index) | Resolution::UniquePrefix(index) => index,
        Resolution::Ambiguous | Resolution::NoMatch => {
            return Err(CmdError::with_error_code(
                format!(
                    "unknown or ambiguous subcommand \"{subcommand}\": must be at, cancel, idle, in, info, or sleep"
                ),
                join_list(["TCL", "LOOKUP", "SUBCOMMAND", &subcommand]),
            ));
        }
    };
    let subcommand = SUBCOMMANDS[index];
    match (subcommand, args) {
        ("at" | "in", [time, unit, body]) => {
            let time = duration_us(wide_int(time)?, Some(&word(unit)), 1)?;
            let deadline = deadline(time, subcommand == "in")?;
            Ok(TimerResult::Scheduled(events.schedule(
                interp,
                Some(deadline),
                script(body),
            )))
        }
        ("at" | "in", _) => Err(wrong_args(&format!("timer {subcommand} time unit script"))),
        ("cancel", [id]) => {
            if let Some(id) = parse_after_id(&word(id)) {
                events.cancel_id(&interp, id);
            }
            Ok(TimerResult::Empty)
        }
        ("cancel", _) => Err(wrong_args("timer cancel id|script")),
        ("idle", [body]) => Ok(TimerResult::Scheduled(events.schedule(
            interp,
            None,
            script(body),
        ))),
        ("idle", _) => Err(wrong_args("timer idle script")),
        ("info", [] | [_]) => {
            let id = args.first().map(word);
            events
                .info(&interp, id.as_deref(), true)
                .map(TimerResult::Info)
        }
        ("info", _) => Err(wrong_args("timer info ?id?")),
        ("sleep", [mode, time] | [mode, time, _]) => {
            let mode = word(mode);
            let mode = SLEEP_MODES
                .index_of_str(&mode)
                .map_err(|error| CmdError::lookup_index(error.into_message(), "option", &mode))?;
            let unit = args.get(2).map(word);
            let scale = [MICROS_PER_MILLISECOND, MICROS_PER_SECOND][mode];
            let time = duration_us(wide_int(time)?, unit.as_deref(), scale)?;
            Ok(TimerResult::Sleep(deadline(time, mode == 0)?))
        }
        ("sleep", _) => Err(wrong_args("timer sleep option time ?unit?")),
        _ => unreachable!("resolved timer subcommand"),
    }
}

/// Block the calling interpreter for `length` without running events. `next`
/// is asked before each part of the wait how long that part may be, or to end
/// it.
///
/// # Errors
///
/// Returns an error if there is time to wait and the target cannot block.
pub fn delay<B>(
    length: Duration,
    mut next: impl FnMut() -> ControlFlow<B, Option<Duration>>,
) -> Result<ControlFlow<B>, CmdError> {
    let length = i64::try_from(length.as_micros()).unwrap_or(i64::MAX);
    let deadline = Deadline::Monotonic(monotonic_now().saturating_add(length));
    loop {
        let longest = match next() {
            ControlFlow::Continue(longest) => longest,
            ControlFlow::Break(end) => return Ok(ControlFlow::Break(end)),
        };
        let remaining = deadline.remaining(monotonic_now(), 0);
        if remaining.is_zero() {
            return Ok(ControlFlow::Continue(()));
        }
        wait(longest.map_or(remaining, |longest| longest.min(remaining)))?;
    }
}

/// Block the calling interpreter until the deadline without running events.
///
/// # Errors
///
/// Returns an error if the deadline is in the future and the target cannot block.
pub fn sleep(deadline: Deadline, wallclock: impl Fn() -> i128) -> Result<(), CmdError> {
    loop {
        let remaining = deadline.remaining(monotonic_now(), wallclock());
        if remaining.is_zero() {
            return Ok(());
        }
        wait(match deadline {
            Deadline::Monotonic(_) => remaining,
            Deadline::Wallclock(_) => remaining.min(POLL_INTERVAL),
        })?;
    }
}
