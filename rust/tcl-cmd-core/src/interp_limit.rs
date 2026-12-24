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

//! `interp limit`: reading its options, one interpreter's settings, and the
//! callbacks an exceeded limit runs.

use tcl_dialect::TclVersion;
use tcl_syntax::value::ValueOps;

use crate::{CmdError, prefix::OptionTable};

/// The limit types, in C's table order.
pub const LIMIT_TYPES: OptionTable<'static> =
    OptionTable::abbreviating("limit type", &["commands", "time"]);

/// How often a deadline an embedder sets is compared with the clock.
const EMBEDDED_TIME_INTERVAL: u32 = 4096;

/// What `interp limit` bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitType {
    /// The number of commands run.
    Commands,
    /// A point on the wall clock.
    Time,
}

impl LimitType {
    /// Resolve a limit type word.
    ///
    /// # Errors
    /// C's error for an unknown or ambiguous word.
    pub fn from_word(word: &[u8]) -> Result<Self, CmdError> {
        Ok(match LIMIT_TYPES.index_of_cmd(word)? {
            0 => Self::Commands,
            _ => Self::Time,
        })
    }

    const fn options(self) -> OptionTable<'static> {
        match self {
            Self::Commands => {
                OptionTable::abbreviating("option", &["-command", "-granularity", "-value"])
            }
            Self::Time => OptionTable::abbreviating(
                "option",
                &["-command", "-granularity", "-milliseconds", "-seconds"],
            ),
        }
    }

    /// The error code of a script that outran this limit.
    #[must_use]
    pub fn error_code(self, version: TclVersion) -> Vec<u8> {
        match self {
            _ if version < TclVersion::V8_6 => b"NONE".to_vec(),
            Self::Commands => b"TCL LIMIT COMMANDS".to_vec(),
            Self::Time => b"TCL LIMIT TIME".to_vec(),
        }
    }
}

/// The refusal to read or change the calling interpreter's own limits.
#[must_use]
pub fn own_limits_error() -> CmdError {
    CmdError::with_error_code(
        "limits on current interpreter inaccessible",
        "TCL OPERATION INTERP SELF",
    )
}

/// The operands both forms of the command take after the limit type.
#[must_use]
pub fn option_usage(version: TclVersion) -> &'static [u8] {
    if version < TclVersion::V8_6 {
        b"?-option? ?value? ?-option value ...?"
    } else {
        b"?-option value ...?"
    }
}

/// The operands both forms of the command take when the limit type is missing.
#[must_use]
pub fn type_usage(version: TclVersion) -> &'static [u8] {
    if version < TclVersion::V8_6 {
        b"limitType ?options?"
    } else {
        b"limitType ?-option value ...?"
    }
}

/// The error of an event wait that a time limit ended.
#[must_use]
pub fn wait_error(version: TclVersion) -> CmdError {
    CmdError::with_error_code(
        "limit exceeded",
        if version >= TclVersion::V9_0 {
            "TCL EVENT LIMIT"
        } else {
            "NONE"
        },
    )
}

/// One limit as its interpreter holds it, with the caller's own callback.
pub struct LimitView<V> {
    command: Option<V>,
    granularity: i32,
    value: LimitValue,
}

/// A limit's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LimitValue {
    Commands(Option<i64>),
    /// Whether the limit is on, and its last seconds and milliseconds, which
    /// outlive turning it off.
    Time(bool, i64, i64),
}

/// What one `interp limit` call asks for.
pub enum LimitRequest<V> {
    /// A query, with its result.
    Answer(V),
    /// New settings.
    Change(LimitChange<V>),
    /// An option without a value.
    MissingValue,
}

/// The value one option of `interp limit` is given; an empty word resets it.
#[derive(Clone, Copy)]
enum Setting<T> {
    Reset,
    To(T),
}

impl<T> Setting<T> {
    fn value(self) -> Option<T> {
        match self {
            Self::Reset => None,
            Self::To(value) => Some(value),
        }
    }
}

/// The settings one `interp limit` call makes.
pub struct LimitChange<V> {
    command: Option<Setting<V>>,
    granularity: Option<i32>,
    value: Option<LimitValue>,
}

fn bad_value(message: &str) -> CmdError {
    CmdError::with_error_code(message, "TCL OPERATION INTERP BADVALUE")
}

fn bad_usage(message: &str) -> CmdError {
    CmdError::with_error_code(message, "TCL OPERATION INTERP BADUSAGE")
}

/// The new limit `interp recursionlimit` is given: a wide from 9.0
/// (`TclGetWideIntFromObj`), a C `int` before.
///
/// # Errors
///
/// The typed read's, or `recursion limit must be > 0`.
pub fn read_recursion_limit<O: ValueOps>(
    ops: &mut O,
    version: TclVersion,
    word: &O::Value,
) -> Result<i64, CmdError> {
    let limit = if version >= TclVersion::V9_0 {
        ops.as_int(word)?
    } else {
        i64::from(ops.as_c_int(word)?)
    };
    if limit <= 0 {
        return Err(CmdError::with_error_code(
            "recursion limit must be > 0",
            "TCL OPERATION INTERP BADLIMIT",
        ));
    }
    Ok(limit)
}

/// Read the option words of `interp limit`.
///
/// # Errors
/// C's error for an unknown option or a value outside its range.
pub fn read_request<O: ValueOps>(
    ops: &mut O,
    version: TclVersion,
    limit: LimitType,
    view: &LimitView<O::Value>,
    words: &[O::Value],
) -> Result<LimitRequest<O::Value>, CmdError> {
    let table = limit.options();
    if words.is_empty() {
        let mut fields = Vec::new();
        for (index, name) in table.names().iter().enumerate() {
            fields.push(ops.new_str(name));
            fields.push(view.option(ops, index));
        }
        return Ok(LimitRequest::Answer(ops.new_list(fields)));
    }
    if let [option] = words {
        let index = table.index_of_cmd(&ops.native_string_bytes(option)?)?;
        return Ok(LimitRequest::Answer(view.option(ops, index)));
    }
    if !words.len().is_multiple_of(2) {
        return Ok(LimitRequest::MissingValue);
    }
    let mut change = LimitChange {
        command: None,
        granularity: None,
        value: None,
    };
    let mut milliseconds = None;
    let mut seconds = None;
    for [option, value] in words.as_chunks::<2>().0 {
        let index = table.index_of_cmd(&ops.native_string_bytes(option)?)?;
        if index == 1 {
            let granularity = ops.as_c_int(value)?;
            if granularity < 1 {
                return Err(bad_value("granularity must be at least 1"));
            }
            change.granularity = Some(granularity);
            continue;
        }
        let empty = ops.native_string_bytes(value)?.is_empty();
        match (index, limit) {
            (0, _) if empty => change.command = Some(Setting::Reset),
            (0, _) => change.command = Some(Setting::To(value.clone())),
            (_, LimitType::Commands) => {
                let count = match (empty, version >= TclVersion::V9_0) {
                    (true, _) => None,
                    (false, true) => Some(ops.as_int(value)?),
                    (false, false) => Some(i64::from(ops.as_c_int(value)?)),
                };
                if count.is_some_and(|count| count < 0) {
                    return Err(bad_value("command limit value must be at least 0"));
                }
                change.value = Some(LimitValue::Commands(count));
            }
            (_, LimitType::Time) => {
                let (slot, name) = if index == 2 {
                    (&mut milliseconds, "milliseconds")
                } else {
                    (&mut seconds, "seconds")
                };
                let time = match (empty, version < TclVersion::V8_6) {
                    (true, _) => Setting::Reset,
                    (false, false) => Setting::To(ops.as_int(value)?),
                    (false, true) => Setting::To(i64::from(ops.as_c_int(value)?)),
                };
                if time.value().is_some_and(|time| time < 0) {
                    return Err(bad_value(&if version >= TclVersion::V9_0 {
                        format!("{name} must be non-negative")
                    } else {
                        format!("{name} must be at least 0")
                    }));
                }
                *slot = Some(time);
            }
        }
    }
    if seconds.is_some() || milliseconds.is_some() {
        change.value = Some(view.time_value(seconds, milliseconds)?);
    }
    Ok(LimitRequest::Change(change))
}

impl<V> LimitView<V> {
    /// The same view with its callback in another form.
    pub fn map_command<W>(&self, map: impl FnOnce(&V) -> W) -> LimitView<W> {
        LimitView {
            command: self.command.as_ref().map(map),
            granularity: self.granularity,
            value: self.value,
        }
    }
}

impl<V: Clone> LimitView<V> {
    /// The value of the option at `index` of the limit's table.
    fn option<O: ValueOps<Value = V>>(&self, ops: &mut O, index: usize) -> V {
        let number = match (index, self.value) {
            (0, _) => return self.command.clone().unwrap_or_else(|| ops.empty()),
            (1, _) => Some(i64::from(self.granularity)),
            (_, LimitValue::Commands(count)) => count,
            (2, LimitValue::Time(on, _, milliseconds)) => on.then_some(milliseconds),
            (_, LimitValue::Time(on, seconds, _)) => on.then_some(seconds),
        };
        match number {
            Some(number) => ops.new_int(number),
            None => ops.empty(),
        }
    }

    fn time_value(
        &self,
        seconds: Option<Setting<i64>>,
        milliseconds: Option<Setting<i64>>,
    ) -> Result<LimitValue, CmdError> {
        let LimitValue::Time(_, old_seconds, old_milliseconds) = self.value else {
            return Ok(self.value);
        };
        match (seconds, milliseconds) {
            (Some(Setting::Reset), Some(Setting::To(_))) => {
                return Err(bad_usage(
                    "may only set -milliseconds if -seconds is not also being reset",
                ));
            }
            (None | Some(Setting::To(_)), Some(Setting::Reset)) => {
                return Err(bad_usage(
                    "may only reset -milliseconds if -seconds is also being reset",
                ));
            }
            _ => {}
        }
        let (seconds, milliseconds) = (
            seconds.and_then(Setting::value),
            milliseconds.and_then(Setting::value),
        );
        if seconds.is_none() && milliseconds.is_none() {
            return Ok(LimitValue::Time(false, old_seconds, old_milliseconds));
        }
        let milliseconds = milliseconds.unwrap_or(old_milliseconds);
        Ok(LimitValue::Time(
            true,
            seconds
                .unwrap_or(old_seconds)
                .saturating_add(milliseconds / 1000),
            milliseconds % 1000,
        ))
    }
}

/// A callback one interpreter set on another's limit.
struct LimitHandler<I, S> {
    id: u64,
    limit: LimitType,
    owner: I,
    script: S,
    active: bool,
}

/// One interpreter's limits. `I` names the interpreters that set callbacks and
/// `S` holds their scripts.
pub struct InterpLimits<I, S> {
    commands: Option<i64>,
    commands_granularity: i32,
    embedded_commands: bool,
    embedded_time: bool,
    time_on: bool,
    time: (i64, i64),
    time_granularity: i32,
    time_interval: u32,
    ticks: u32,
    handlers: Vec<LimitHandler<I, S>>,
    next_handler: u64,
}

impl<I, S> Default for InterpLimits<I, S> {
    fn default() -> Self {
        Self {
            commands: None,
            commands_granularity: 1,
            embedded_commands: false,
            embedded_time: false,
            time_on: false,
            time: (0, 0),
            time_granularity: 10,
            time_interval: 10,
            ticks: 0,
            handlers: Vec::new(),
            next_handler: 0,
        }
    }
}

impl<I: PartialEq + Clone, S: Clone> InterpLimits<I, S> {
    /// The limits a child of this interpreter starts with: no commands of its
    /// own, and the same deadline.
    #[must_use]
    pub fn inherited(&self) -> Self {
        let mut child = Self::default();
        if self.commands.is_some() {
            child.commands = Some(0);
            child.commands_granularity = self.commands_granularity;
        }
        if self.time_on {
            child.time_on = true;
            child.time = self.time;
            child.time_granularity = self.time_granularity;
            child.time_interval = self.time_interval;
        }
        child
    }

    /// The limit as `caller` sees it.
    pub fn view<V>(
        &self,
        caller: &I,
        limit: LimitType,
        script: impl FnOnce(&S) -> V,
    ) -> LimitView<V> {
        LimitView {
            command: self
                .handlers
                .iter()
                .find(|handler| handler.limit == limit && handler.owner == *caller)
                .map(|handler| script(&handler.script)),
            granularity: match limit {
                LimitType::Commands => self.commands_granularity,
                LimitType::Time => self.time_granularity,
            },
            value: match limit {
                LimitType::Commands => LimitValue::Commands(self.commands),
                LimitType::Time => LimitValue::Time(self.time_on, self.time.0, self.time.1),
            },
        }
    }

    /// Make the settings `caller` asked for.
    pub fn apply<V>(
        &mut self,
        caller: &I,
        limit: LimitType,
        change: LimitChange<V>,
        script: impl FnOnce(V) -> S,
    ) {
        if let Some(command) = change.command.map(Setting::value) {
            self.handlers
                .retain(|handler| handler.limit != limit || handler.owner != *caller);
            if let Some(command) = command {
                self.next_handler += 1;
                self.handlers.push(LimitHandler {
                    id: self.next_handler,
                    limit,
                    owner: caller.clone(),
                    script: script(command),
                    active: false,
                });
            }
        }
        if let Some(granularity) = change.granularity {
            match limit {
                LimitType::Commands => self.commands_granularity = granularity,
                LimitType::Time => {
                    self.time_granularity = granularity;
                    self.time_interval = granularity.unsigned_abs();
                }
            }
        }
        match change.value {
            Some(LimitValue::Commands(commands)) => {
                self.commands = commands;
                self.embedded_commands = false;
            }
            Some(LimitValue::Time(on, seconds, milliseconds)) => {
                self.embedded_time = false;
                self.time_on = on;
                self.time = (seconds, milliseconds);
                self.time_interval = self.time_granularity.unsigned_abs();
            }
            None => {}
        }
    }

    /// The commands limit, if it is on.
    #[must_use]
    pub const fn commands(&self) -> Option<i64> {
        self.commands
    }

    /// Set the commands limit for an embedder.
    pub fn set_commands(&mut self, commands: Option<i64>) {
        self.commands = commands;
        self.embedded_commands = commands.is_some();
    }

    /// Whether an embedder rather than a script set `limit`.
    #[must_use]
    pub const fn is_embedded(&self, limit: LimitType) -> bool {
        match limit {
            LimitType::Commands => self.embedded_commands,
            LimitType::Time => self.embedded_time,
        }
    }

    /// Whether `run` commands pass the commands limit.
    #[must_use]
    pub fn commands_exceeded(&self, run: u64) -> bool {
        self.commands
            .is_some_and(|limit| run > u64::try_from(limit).unwrap_or(0))
    }

    /// Whether the time limit is on.
    #[must_use]
    pub const fn has_deadline(&self) -> bool {
        self.time_on
    }

    /// Set the deadline for an embedder, which is compared with the clock less
    /// often than a script's.
    pub fn set_deadline_millis(&mut self, deadline: Option<i128>) {
        self.time_on = deadline.is_some();
        self.embedded_time = deadline.is_some();
        if let Some(deadline) = deadline {
            self.time = (
                i64::try_from(deadline / 1000).unwrap_or(i64::MAX),
                i64::try_from(deadline % 1000).unwrap_or(0),
            );
            self.time_interval = EMBEDDED_TIME_INTERVAL;
        }
    }

    /// The deadline in milliseconds since the Unix epoch, if there is one.
    #[must_use]
    pub fn deadline_millis(&self) -> Option<i128> {
        self.time_on
            .then(|| i128::from(self.time.0) * 1000 + i128::from(self.time.1))
    }

    /// Count one step towards the next comparison with the clock, and say
    /// whether it is due.
    pub fn time_check_due(&mut self) -> bool {
        if !self.time_on {
            return false;
        }
        self.ticks = self.ticks.wrapping_add(1);
        self.ticks.is_multiple_of(self.time_interval.max(1))
    }

    /// The newest callback for `limit` older than `after` that is not already
    /// running, marked as running until [`Self::finish_handler`].
    pub fn start_handler(&mut self, limit: LimitType, after: Option<u64>) -> Option<(u64, I, S)> {
        let handler = self.handlers.iter_mut().rev().find(|handler| {
            handler.limit == limit
                && !handler.active
                && after.is_none_or(|after| handler.id < after)
        })?;
        handler.active = true;
        Some((handler.id, handler.owner.clone(), handler.script.clone()))
    }

    /// A callback has returned. One it removed is gone already.
    pub fn finish_handler(&mut self, id: u64) {
        if let Some(handler) = self.handlers.iter_mut().find(|handler| handler.id == id) {
            handler.active = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(value: LimitValue, command: Option<&'static str>) -> LimitChange<&'static str> {
        LimitChange {
            command: Some(command.map_or(Setting::Reset, Setting::To)),
            granularity: None,
            value: Some(value),
        }
    }

    #[test]
    fn a_running_callback_is_not_started_again() {
        let mut limits = InterpLimits::<u8, &str>::default();
        limits.apply(
            &1,
            LimitType::Commands,
            change(LimitValue::Commands(Some(3)), Some("first")),
            |script| script,
        );
        limits.apply(
            &2,
            LimitType::Commands,
            change(LimitValue::Commands(Some(3)), Some("second")),
            |script| script,
        );
        let (second, owner, script) = limits.start_handler(LimitType::Commands, None).unwrap();
        assert_eq!((owner, script), (2, "second"));
        let (first, owner, _) = limits
            .start_handler(LimitType::Commands, Some(second))
            .unwrap();
        assert_eq!(owner, 1);
        assert!(limits.start_handler(LimitType::Commands, None).is_none());
        limits.finish_handler(first);
        assert!(limits.start_handler(LimitType::Commands, None).is_some());
        assert!(limits.start_handler(LimitType::Time, None).is_none());
    }

    #[test]
    fn a_child_inherits_the_deadline_and_an_empty_command_budget() {
        let mut limits = InterpLimits::<u8, &str>::default();
        assert!(limits.inherited().commands().is_none());
        limits.set_commands(Some(100));
        limits.apply(
            &1,
            LimitType::Time,
            change(LimitValue::Time(true, 7, 250), None),
            |script| script,
        );
        let child = limits.inherited();
        assert_eq!(child.commands(), Some(0));
        assert_eq!(child.deadline_millis(), Some(7250));
    }
}
