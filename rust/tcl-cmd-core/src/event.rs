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

//! The event queue an interpreter tree shares, over original port-owned script
//! objects, and the background errors its callbacks report.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use tcl_core_types::Code;
use tcl_platform::Clock;
use tcl_syntax::value::ValueOps;

use crate::CmdError;
use crate::prefix::OptionTable;

/// The actual registered kind, independently of source or script shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// A deadline-driven event.
    Timer,
    /// An idle handler.
    Idle,
}

/// One reading of the clocks that deadlines are measured against.
#[derive(Debug, Clone, Copy)]
pub struct EventTime {
    instant: Instant,
    monotonic_micros: i64,
    wallclock_micros: i64,
}

impl EventTime {
    /// Read the host's clocks.
    #[must_use]
    pub fn read(clock: &dyn Clock) -> Self {
        let micros = |value| i64::try_from(value).unwrap_or(i64::MAX);
        Self {
            instant: Instant::now(),
            monotonic_micros: micros(clock.monotonic_micros()),
            wallclock_micros: micros(clock.now_micros()),
        }
    }
}

/// When a timer event is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deadline {
    /// A point on the monotonic clock, and the `clock monotonic` it stands for.
    Monotonic { at: Instant, micros: i64 },
    /// Microseconds since the Unix epoch, however the clock is set meanwhile.
    Wallclock(i64),
}

impl Deadline {
    /// `delay` from `now`. A delay past what the clock can represent
    /// saturates (to `u32::MAX` seconds, else now) instead of overflowing the
    /// clock, so `after 9223372036854775807 script` is accepted as C's is.
    #[must_use]
    pub fn after(now: EventTime, delay: Duration) -> Self {
        Self::Monotonic {
            at: now
                .instant
                .checked_add(delay)
                .or_else(|| {
                    now.instant
                        .checked_add(Duration::from_secs(u64::from(u32::MAX)))
                })
                .unwrap_or(now.instant),
            micros: now
                .monotonic_micros
                .saturating_add(i64::try_from(delay.as_micros()).unwrap_or(i64::MAX)),
        }
    }

    /// [`Self::after`] for a release that refuses a time its microsecond
    /// count cannot hold.
    ///
    /// # Errors
    /// The deadline is out of range.
    pub fn checked_after(now: EventTime, delay: Duration) -> Result<Self, CmdError> {
        i64::try_from(delay.as_micros())
            .ok()
            .and_then(|micros| now.monotonic_micros.checked_add(micros))
            .map(|_| Self::after(now, delay))
            .ok_or_else(too_far)
    }

    /// The time left, zero once the deadline is due.
    #[must_use]
    pub fn remaining(self, now: EventTime) -> Duration {
        match self {
            Self::Monotonic { at, .. } => at.saturating_duration_since(now.instant),
            Self::Wallclock(at) => Duration::from_micros(
                u64::try_from(at.saturating_sub(now.wallclock_micros)).unwrap_or(0),
            ),
        }
    }

    fn is_due(self, now: EventTime) -> bool {
        self.remaining(now).is_zero()
    }

    /// Monotonic timers run before wall-clock ones, each clock's earliest first.
    fn rank(self) -> (bool, Option<Instant>, i64) {
        match self {
            Self::Monotonic { at, .. } => (false, Some(at), 0),
            Self::Wallclock(at) => (true, None, at),
        }
    }
}

/// What makes a registered event ready.
#[derive(Debug, Clone, Copy)]
pub enum EventTrigger {
    At(Deadline),
    Idle,
}

/// What a ready event runs in the interpreter that registered it.
#[derive(Debug)]
pub enum EventCallback<S> {
    /// A script `after` registered.
    Script(S),
    /// The idle handler of the interpreter's pending background errors.
    BackgroundErrors,
}

/// One native event-service turn; callbacks may cancel still-live later entries.
#[derive(Clone, Copy)]
pub struct EventTurn {
    now: EventTime,
    next_order: u64,
    kind: EventKind,
}

struct Timer<S, O> {
    id: u64,
    order: u64,
    deadline: Deadline,
    reported: EventKind,
    owner: O,
    script: S,
}

struct Idle<S, O> {
    /// The `after` identifier; an internal handler has none.
    id: Option<u64>,
    order: u64,
    owner: O,
    callback: EventCallback<S>,
}

/// Shared timer ordering and storage. The script handle is never parsed here.
/// Identifiers are the tree's, while an interpreter names, lists and cancels
/// only the events it registered.
pub struct EventQueue<S, O> {
    timers: Vec<Timer<S, O>>,
    idle: VecDeque<Idle<S, O>>,
    next_id: Option<u64>,
    next_order: u64,
}

impl<S, O> Default for EventQueue<S, O> {
    fn default() -> Self {
        Self {
            timers: Vec::new(),
            idle: VecDeque::new(),
            next_id: None,
            next_order: 0,
        }
    }
}

impl<S, O: PartialEq> EventQueue<S, O> {
    fn take_order(&mut self) -> u64 {
        let order = self.next_order;
        self.next_order += 1;
        order
    }

    /// Register an original script under the selected first-id rule. `reported`
    /// is the kind `after info` names.
    pub fn push(
        &mut self,
        owner: O,
        first_id: u64,
        trigger: EventTrigger,
        reported: EventKind,
        script: S,
    ) -> u64 {
        let id = self.next_id.unwrap_or(first_id);
        self.next_id = Some(id + 1);
        let order = self.take_order();
        match trigger {
            EventTrigger::At(deadline) => self.timers.push(Timer {
                id,
                order,
                deadline,
                reported,
                owner,
                script,
            }),
            EventTrigger::Idle => self.idle.push_back(Idle {
                id: Some(id),
                order,
                owner,
                callback: EventCallback::Script(script),
            }),
        }
        id
    }

    /// Register `owner`'s background-error handler, which has no identifier.
    pub fn push_background_errors(&mut self, owner: O) {
        let order = self.take_order();
        self.idle.push_back(Idle {
            id: None,
            order,
            owner,
            callback: EventCallback::BackgroundErrors,
        });
    }

    /// Drop the events of interpreters that can no longer run them.
    pub fn retain_owners(&mut self, mut retain: impl FnMut(&O) -> bool) {
        self.timers.retain(|timer| retain(&timer.owner));
        self.idle.retain(|idle| retain(&idle.owner));
    }

    /// Remove `owner`'s live event and return its original script handle.
    pub fn cancel(&mut self, owner: &O, id: u64) -> Option<S> {
        if let Some(i) = self
            .timers
            .iter()
            .position(|t| t.id == id && t.owner == *owner)
        {
            return Some(self.timers.remove(i).script);
        }
        let i = self
            .idle
            .iter()
            .position(|idle| idle.id == Some(id) && idle.owner == *owner)?;
        match self.idle.remove(i)?.callback {
            EventCallback::Script(script) => Some(script),
            EventCallback::BackgroundErrors => None,
        }
    }

    /// Deadline of a current time event, before releasing its original script.
    #[must_use]
    pub fn deadline(&self, owner: &O, id: u64) -> Option<Deadline> {
        self.timers
            .iter()
            .find(|timer| timer.id == id && timer.owner == *owner)
            .map(|timer| timer.deadline)
    }

    /// Observe an original retained script; its getters remain port-owned.
    #[must_use]
    pub fn script(&self, owner: &O, id: u64) -> Option<(&S, EventKind)> {
        self.timers
            .iter()
            .find(|t| t.id == id && t.owner == *owner)
            .map(|t| (&t.script, t.reported))
            .or_else(|| {
                self.idle
                    .iter()
                    .find(|idle| idle.id == Some(id) && idle.owner == *owner)
                    .and_then(|idle| match &idle.callback {
                        EventCallback::Script(script) => Some((script, EventKind::Idle)),
                        EventCallback::BackgroundErrors => None,
                    })
            })
    }

    /// `owner`'s current identifiers in selected deadline order or newest registration first.
    #[must_use]
    pub fn ids(&self, owner: &O, deadline_order: bool) -> Vec<u64> {
        let timers = self.timers.iter().filter(|t| t.owner == *owner);
        if deadline_order {
            let mut timers: Vec<_> = timers.collect();
            timers.sort_unstable_by_key(|t| (t.deadline.rank(), t.order));
            return timers.into_iter().map(|t| t.id).collect();
        }
        let idle = self.idle.iter().filter(|idle| idle.owner == *owner);
        let mut ids: Vec<_> = timers
            .map(|t| t.id)
            .chain(idle.filter_map(|idle| idle.id))
            .collect();
        ids.sort_unstable_by(|a, b| b.cmp(a));
        ids
    }

    /// Whether a wait has any timer or idle event source.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.timers.is_empty() && self.idle.is_empty()
    }

    /// The time until the next timer is due, without running it.
    #[must_use]
    pub fn next_due(&self, now: EventTime) -> Option<Duration> {
        self.timers.iter().map(|t| t.deadline.remaining(now)).min()
    }

    /// Select the current due timer batch or idle generation without removing scripts.
    #[must_use]
    pub fn begin_turn(&self, now: EventTime, idle_only: bool) -> Option<EventTurn> {
        let kind = if !idle_only && self.timers.iter().any(|t| t.deadline.is_due(now)) {
            EventKind::Timer
        } else if !self.idle.is_empty() {
            EventKind::Idle
        } else {
            return None;
        };
        Some(EventTurn {
            now,
            next_order: self.next_order,
            kind,
        })
    }

    /// Remove the next still-live entry in the selected turn. Later registrations
    /// belong to a new turn, and a cancelled entry cannot execute from a copied batch.
    pub fn pop_turn(&mut self, turn: EventTurn) -> Option<(O, EventCallback<S>)> {
        match turn.kind {
            EventKind::Timer => {
                let next = self
                    .timers
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.order < turn.next_order && t.deadline.is_due(turn.now))
                    .min_by_key(|(_, t)| (t.deadline.rank(), t.order))
                    .map(|(i, _)| i)?;
                let timer = self.timers.remove(next);
                Some((timer.owner, EventCallback::Script(timer.script)))
            }
            EventKind::Idle => {
                let idle = self
                    .idle
                    .pop_front_if(|idle| idle.order < turn.next_order)?;
                Some((idle.owner, idle.callback))
            }
        }
    }
}

/// How long a wait for a wall-clock time sleeps before it reads the clock again.
const WALLCLOCK_SLICE: Duration = Duration::from_millis(50);

/// Block until `deadline`, without running events.
pub fn sleep_until(deadline: Deadline, clock: &dyn Clock) {
    loop {
        let remaining = deadline.remaining(EventTime::read(clock));
        if remaining.is_zero() {
            return;
        }
        std::thread::sleep(match deadline {
            Deadline::Monotonic { .. } => remaining,
            Deadline::Wallclock(_) => remaining.min(WALLCLOCK_SLICE),
        });
    }
}

/// `timer`'s subcommands, in the order its lookup error lists them.
pub const TIMER_SUBCOMMANDS: &[&str] = &["at", "cancel", "idle", "in", "info", "sleep"];

const MICROS_PER_MILLISECOND: i64 = 1_000;
const MICROS_PER_SECOND: i64 = 1_000_000;
const UNITS: OptionTable<'static> = OptionTable::abbreviating(
    "unit",
    &["us", "microseconds", "milliseconds", "ms", "s", "seconds"],
);
/// Microseconds in each of [`UNITS`].
const UNIT_MICROS: [i64; 6] = [
    1,
    1,
    MICROS_PER_MILLISECOND,
    MICROS_PER_MILLISECOND,
    MICROS_PER_SECOND,
    MICROS_PER_SECOND,
];
const SLEEP_MODES: OptionTable<'static> = OptionTable::exact_only("option", &["for", "until"]);

/// What a `timer` subcommand asks of the interpreter that owns the queue.
pub enum TimerCall<V> {
    Schedule(EventTrigger, V),
    /// Forget the event with this identifier.
    Cancel(V),
    /// List every identifier, or describe the event with this one.
    Info(Option<V>),
    Sleep(Deadline),
}

fn too_far() -> CmdError {
    CmdError::with_error_code("time too far away", "TCL TIME OVERFLOW")
}

/// A time in microseconds; a negative one is zero.
fn micros<O: ValueOps>(
    ops: &mut O,
    time: &O::Value,
    unit: Option<&O::Value>,
    default_scale: i64,
) -> Result<i64, CmdError> {
    let time = ops.as_int(time)?.max(0);
    let scale = match unit {
        Some(unit) => UNIT_MICROS[UNITS.index_of_original(ops, unit)?],
        None => default_scale,
    };
    if scale > 1 && time >= i64::MAX / scale {
        return Err(too_far());
    }
    Ok(time * scale)
}

fn delayed(now: EventTime, micros: i64) -> Result<Deadline, CmdError> {
    Deadline::checked_after(
        now,
        Duration::from_micros(u64::try_from(micros).unwrap_or(0)),
    )
}

/// Parse a call of Tcl 9.1's `timer` subcommand `sub`, which usage messages
/// name `command`.
///
/// # Errors
/// The wrong number of arguments, or an invalid time, unit or sleep mode.
pub fn timer<O: ValueOps>(
    ops: &mut O,
    command: &str,
    sub: &str,
    args: &[O::Value],
    now: EventTime,
) -> Result<TimerCall<O::Value>, CmdError> {
    let usage = |tail: &str| Err(CmdError::wrong_args(&format!("{command} {tail}")));
    Ok(match (sub, args) {
        ("at", [time, unit, script]) => {
            let at = Deadline::Wallclock(micros(ops, time, Some(unit), 1)?);
            TimerCall::Schedule(EventTrigger::At(at), script.clone())
        }
        ("in", [time, unit, script]) => {
            let delay = micros(ops, time, Some(unit), 1)?;
            TimerCall::Schedule(EventTrigger::At(delayed(now, delay)?), script.clone())
        }
        ("at" | "in", _) => return usage("time unit script"),
        ("cancel", [id]) => TimerCall::Cancel(id.clone()),
        ("cancel", _) => return usage("id|script"),
        ("idle", [script]) => TimerCall::Schedule(EventTrigger::Idle, script.clone()),
        ("idle", _) => return usage("script"),
        ("info", [] | [_]) => TimerCall::Info(args.first().cloned()),
        ("info", _) => return usage("?id?"),
        (_, [mode, time] | [mode, time, _]) => {
            let until = SLEEP_MODES.index_of_original(ops, mode)? == 1;
            let unit = args.get(2);
            TimerCall::Sleep(if until {
                Deadline::Wallclock(micros(ops, time, unit, MICROS_PER_SECOND)?)
            } else {
                delayed(now, micros(ops, time, unit, MICROS_PER_MILLISECOND)?)?
            })
        }
        _ => return usage("option time ?unit?"),
    })
}

/// One interpreter's reported background errors. They share an idle handler
/// from the first report until it has handled the last.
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
    /// Add a report. Returns whether its idle handler must be registered.
    pub fn push(&mut self, report: E) -> bool {
        self.pending.push_back(report);
        !std::mem::replace(&mut self.scheduled, true)
    }

    /// Take the next report; none ends the handler.
    pub fn next_report(&mut self) -> Option<E> {
        let report = self.pending.pop_front();
        self.scheduled = report.is_some();
        report
    }

    /// Forget the remaining reports, as a handler's `break` asks.
    pub fn discard(&mut self) {
        self.pending.clear();
        self.scheduled = false;
    }
}

/// The message `bgerror` is given for a callback that completed with `code`,
/// or none for an error, whose own message it is given.
#[must_use]
pub fn background_message(code: Code) -> Option<String> {
    (code != Code::Error).then(|| crate::error::unexpected_completion_text(code))
}

/// What the default handler reports on stderr where `bgerror` itself fails.
#[must_use]
pub fn failed_bgerror_report(original: &[u8], failure: &[u8]) -> Vec<u8> {
    [
        b"bgerror failed to handle background error.\n    Original error: ".as_slice(),
        original,
        b"\n    Error in bgerror: ",
        failure,
    ]
    .concat()
}

/// What an `interp bgerror` handler's own error reports on stderr.
#[must_use]
pub fn failed_handler_report(error_info: &[u8]) -> Vec<u8> {
    [
        b"error in background error handler:\n".as_slice(),
        error_info,
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn popped<S: std::fmt::Debug>(queue: &mut EventQueue<S, ()>, turn: EventTurn) -> S {
        let Some(((), EventCallback::Script(script))) = queue.pop_turn(turn) else {
            panic!("a script event is ready");
        };
        script
    }

    fn now() -> EventTime {
        EventTime {
            instant: Instant::now(),
            monotonic_micros: 1_000,
            wallclock_micros: 2_000,
        }
    }

    #[test]
    fn issue_2754_monotonic_timers_run_before_wall_clock_timers() {
        let mut queue = EventQueue::default();
        let start = now();
        for (deadline, script) in [
            (Deadline::Wallclock(1), "wall"),
            (Deadline::Wallclock(0), "earlier wall"),
            (Deadline::after(start, Duration::ZERO), "monotonic"),
            (Deadline::Wallclock(2_001), "not due"),
        ] {
            queue.push((), 0, EventTrigger::At(deadline), EventKind::Timer, script);
        }
        assert_eq!(queue.next_due(start), Some(Duration::ZERO));
        let turn = queue.begin_turn(start, false).unwrap();
        for expected in ["monotonic", "earlier wall", "wall"] {
            assert_eq!(popped(&mut queue, turn), expected);
        }
        assert!(queue.pop_turn(turn).is_none());
        assert_eq!(queue.next_due(start), Some(Duration::from_micros(1)));
    }

    #[test]
    fn distant_deadlines_saturate_or_are_refused() {
        let distant = Duration::from_millis(u64::MAX);
        assert!(!Deadline::after(now(), distant).is_due(now()));
        assert!(Deadline::checked_after(now(), distant).is_err());
        assert!(Deadline::checked_after(now(), Duration::from_micros(i64::MAX as u64)).is_err());
    }

    #[test]
    fn interpreters_share_one_queue_and_see_only_their_own_events() {
        let mut queue = EventQueue::default();
        let idle = |queue: &mut EventQueue<&str, u8>, owner, script| {
            queue.push(owner, 0, EventTrigger::Idle, EventKind::Idle, script)
        };
        let parent = idle(&mut queue, 0, "parent");
        queue.push_background_errors(1);
        let child = idle(&mut queue, 1, "child");
        assert_eq!((parent, child), (0, 1));
        assert_eq!(queue.ids(&0, false), [parent]);
        assert!(queue.script(&0, child).is_none());
        assert!(queue.cancel(&0, child).is_none());

        let turn = queue.begin_turn(now(), true).unwrap();
        assert!(matches!(
            queue.pop_turn(turn),
            Some((0, EventCallback::Script("parent")))
        ));
        assert!(matches!(
            queue.pop_turn(turn),
            Some((1, EventCallback::BackgroundErrors))
        ));
        queue.retain_owners(|owner| *owner != 1);
        assert!(queue.is_empty());
    }

    #[test]
    fn reports_made_while_a_handler_runs_need_no_second_handler() {
        let mut errors = BackgroundErrors::default();
        assert!(errors.push("first"));
        assert!(!errors.push("second"));
        assert_eq!(errors.next_report(), Some("first"));
        assert!(!errors.push("third"));
        assert_eq!(errors.next_report(), Some("second"));
        assert_eq!(errors.next_report(), Some("third"));
        assert_eq!(errors.next_report(), None);
        assert!(errors.push("fourth"));
        errors.discard();
        assert!(errors.push("fifth"));
    }

    #[test]
    fn current_event_turn_preserves_original_scripts_and_live_cancellation() {
        // Implementation proof: naming.event.original-queue-and-port-transport
        // docs/design/analysis/name-resolution-proofs/event-original-queue-and-port-transport.md
        use std::rc::Rc;
        let first = Rc::new(vec![0, 255]);
        let second = Rc::new(vec![192, 128]);
        let mut queue = EventQueue::default();
        assert_eq!(
            queue.push(
                (),
                0,
                EventTrigger::At(Deadline::after(now(), Duration::ZERO)),
                EventKind::Timer,
                Rc::clone(&first)
            ),
            0
        );
        let id = queue.push(
            (),
            0,
            EventTrigger::At(Deadline::after(now(), Duration::ZERO)),
            EventKind::Timer,
            Rc::clone(&second),
        );
        let turn = queue.begin_turn(now(), false).unwrap();
        assert!(Rc::ptr_eq(&popped(&mut queue, turn), &first));
        assert!(Rc::ptr_eq(&queue.cancel(&(), id).unwrap(), &second));
        queue.push(
            (),
            0,
            EventTrigger::At(Deadline::after(now(), Duration::ZERO)),
            EventKind::Timer,
            Rc::clone(&second),
        );
        assert!(queue.pop_turn(turn).is_none());
        let next = queue.begin_turn(now(), false).unwrap();
        assert!(Rc::ptr_eq(&popped(&mut queue, next), &second));
        assert!(queue.is_empty());
    }
}
