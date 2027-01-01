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

//! `clock` — wall-clock readout + civil-calendar math, shared across runtimes.
//!
//! Neither runtime had `clock`; this implements it once over [`ValueOps`]. The
//! command stays host-free: the adapter reads the current time from the host's
//! [`Clock`](tcl_platform::Clock) and passes it in as [`Now`], with the clock
//! itself for its local zone and its IANA lookups. The [`zone`] module combines
//! those with the zones Tcl describes itself. A host with no zone of its own
//! reports UTC, so local time then equals UTC.
//!
//! Each era of Tcl has its own `scan`, because their results differ on much
//! that is out of range or ambiguous:
//!
//! | Module | Releases | After |
//! | --- | --- | --- |
//! | `free_scan` | 8.4 to 8.6 | `tclGetDate.y` of 8.x |
//! | `format_scan` | 8.5, 8.6 | `clock.tcl` |
//! | `native` | 9.0, 9.1, `clock add` too | `tclClock.c`, `tclGetDate.y`, `tclClockFmt.c` |
//!
//! `conversion` renders `clock format` for all of them and `catalog` has the
//! messages of `-locale`. The calendar stays here rather than in jiff because
//! Tcl's clock range is far wider than jiff's years -9999..=9999; the
//! civil↔days conversions are Howard Hinnant's branch-free algorithms.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::format_push_string,
    clippy::similar_names
)]

use std::convert::identity;

use tcl_dialect::TclVersion;
use tcl_platform::{Clock, Filesystem};
use tcl_runtime_api::VarStore;
use tcl_syntax::value::{ValueError, ValueOps};

use crate::error::CmdError;
use crate::prefix::OptionTable;

/// The clean integer-overflow error tclsh raises when a `clock` computation
/// leaves the wide range (e.g. `clock add 0 9223372036854775807 weeks`). Every
/// timestamp here is user-controlled, so the arithmetic below funnels through
/// `checked_*`/`i128` and returns this rather than panicking (debug) or wrapping
/// (release) — matching tclsh, which reports a catchable error, never a wrap.
fn overflow() -> CmdError {
    CmdError::new("integer value too large to represent")
}

/// The current wall-clock time, read by the adapter from the host's `Clock`.
pub struct Now {
    /// Seconds since the Unix epoch (`clock seconds`).
    pub secs: i64,
    /// Milliseconds since the Unix epoch (`clock milliseconds`).
    pub millis: i64,
    /// Microseconds since the Unix epoch (`clock microseconds`/`clicks`).
    pub micros: i64,
}

/// Where time zones come from.
#[derive(Clone, Copy)]
pub struct ZoneHost<'a> {
    /// The system's zone and its zone database.
    pub clock: &'a dyn Clock,
    /// What reads the directories in `::tcl::clock::ZoneinfoPaths`. A safe
    /// interpreter has none, because the names would tell it which files exist.
    pub files: Option<&'a dyn Filesystem>,
}

/// `clock subcommand ?arg ...?`. `args[0]` is the subcommand. `now` supplies the
/// wall clock; `host` supplies the zones behind `-timezone` and the default (no
/// `-gmt`) paths; `limits` are those of the interpreter's [`Settings`].
///
/// # Errors
/// A bad subcommand, bad option, non-integer argument, or invalid date.
pub fn dispatch<O, V>(
    ops: &mut O,
    args: &[V],
    now: &Now,
    host: &ZoneHost<'_>,
    release: TclVersion,
    limits: Limits,
) -> Result<V, CmdError>
where
    O: ValueOps<Value = V> + VarStore<Value = V>,
{
    let Some((sub, rest)) = args.split_first() else {
        return Err(CmdError::wrong_args("clock subcommand ?arg ...?"));
    };
    let word = ops.as_str(sub).to_string();
    // `clock` is an ensemble, so an exact name wins and a unique prefix
    // resolves (`clock se` → `seconds`); the whole miss sentence — including
    // the ensemble's comma before `or` — belongs to `crate::ensemble`.
    if release == TclVersion::V8_4 {
        // 8.4's `clock` is one command with an option table.
        SUBS_8_4.index_of_in(word.as_bytes(), release)?;
    }
    let subs = subcommands(release);
    let Some(index) = crate::ensemble::resolve_subcommand(subs, word.as_bytes(), true) else {
        return Err(crate::ensemble::shipped_subcommand_error(
            "clock",
            subs,
            word.as_bytes(),
            release,
        ));
    };
    let sub = subs[index];
    let zones = &Zoneinfo::open(ops, host, release);
    match sub {
        "seconds" => nullary(ops, rest, "seconds", now.secs),
        "milliseconds" => nullary(ops, rest, "milliseconds", now.millis),
        "microseconds" => nullary(ops, rest, "microseconds", now.micros),
        "clicks" => clicks(ops, rest, now, release),
        "format" => format(ops, rest, now, zones, release),
        "add" => add(ops, rest, now, zones, release),
        "monotonic" => nullary(ops, rest, "monotonic", crate::event::monotonic_now()),
        // `subcommands` names only `scan` beside the arms here.
        _ => scan(ops, rest, now, zones, release, limits),
    }
}

/// `clock`'s subcommand set, alphabetical as the ensemble sorts it. C also
/// carries `configure`, `mktime` and the internal `::tcl::clock` helpers behind
/// its script implementation; this core names only what it dispatches.
fn subcommands(release: TclVersion) -> &'static [&'static str] {
    if release < TclVersion::V9_1 {
        &[
            "add",
            "clicks",
            "format",
            "microseconds",
            "milliseconds",
            "scan",
            "seconds",
        ]
    } else {
        &[
            "add",
            "clicks",
            "format",
            "microseconds",
            "milliseconds",
            "monotonic",
            "scan",
            "seconds",
        ]
    }
}

const SUBS_8_4: OptionTable =
    OptionTable::abbreviating("option", &["clicks", "format", "scan", "seconds"]);

/// A no-argument time readout (`clock seconds`/`milliseconds`/`microseconds`).
fn nullary<O, V>(ops: &mut O, rest: &[V], name: &str, val: i64) -> Result<V, CmdError>
where
    O: ValueOps<Value = V>,
{
    if !rest.is_empty() {
        return Err(CmdError::wrong_args(&format!("clock {name}")));
    }
    Ok(ops.new_int(val))
}

// `clock clicks`'s switches: 8.4's C `Tcl_ClockObjCmd` knows only
// `-milliseconds` and calls it a switch; 8.5 adds `-microseconds`.
//
//   tclsh8.4.20: clock clicks -microseconds -> bad switch "-microseconds":
//       must be -milliseconds
//   tclsh8.5.19: clock clicks -bogus -> bad option "-bogus": must be
//       -milliseconds or -microseconds
const CLICKS_8_4: OptionTable = OptionTable::abbreviating("switch", &["-milliseconds"]);
const CLICKS: OptionTable =
    OptionTable::abbreviating("option", &["-milliseconds", "-microseconds"]);

fn clicks_options(release: TclVersion) -> &'static OptionTable<'static> {
    if release < TclVersion::V8_5 {
        &CLICKS_8_4
    } else {
        &CLICKS
    }
}

/// The option names `clock sub` accepts under `release`, or `None` for a
/// subcommand this core dispatches without options.
#[must_use]
pub fn option_names(sub: &str, release: TclVersion) -> Option<&'static [&'static str]> {
    match sub {
        "clicks" => Some(clicks_options(release).names()),
        "format" => Some(ClockOp::Format.allowed(release)),
        "scan" => Some(ClockOp::Scan.allowed(release)),
        "add" => Some(ClockOp::Add.allowed(release)),
        _ => None,
    }
}

/// `clock clicks ?-milliseconds|-microseconds?` — a high-resolution counter
/// (microseconds by default).
fn clicks<O, V>(ops: &mut O, rest: &[V], now: &Now, release: TclVersion) -> Result<V, CmdError>
where
    O: ValueOps<Value = V>,
{
    let val = match rest {
        [] => now.micros,
        [opt] => match clicks_options(release).index_of_in(ops.as_str(opt).as_bytes(), release)? {
            0 => now.millis,
            _ => now.micros,
        },
        _ => {
            return Err(CmdError::wrong_args(match release {
                TclVersion::V8_4 => "clock clicks ?-milliseconds?",
                TclVersion::V8_5 => "clock clicks ?option?",
                _ => "clock clicks ?-switch?",
            }));
        }
    };
    Ok(ops.new_int(val))
}

const DEFAULT_FORMAT: &str = "%a %b %d %H:%M:%S %Z %Y";

/// The bounds `ClockParseFmtScnArgs` accepts for a clock value or `-base`
/// (`tclDate.h`: `TCL_MIN_SECONDS`/`TCL_MAX_SECONDS`), which also bound a
/// `clock add` count of hours, minutes or seconds.
const MAX_SECONDS: i64 = 0x00F0_0000_0000_0000;

/// Which of the three commands sharing C's `ClockParseFmtScnArgs` is parsing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClockOp {
    Format,
    Scan,
    Add,
}

impl ClockOp {
    /// The usage `Tcl_WrongNumArgs` reports (with `CLOCK wrongNumArgs`).
    fn usage(self, release: TclVersion, bare: bool) -> &'static str {
        let native = release >= TclVersion::V9_0;
        match self {
            ClockOp::Format if native => {
                "clock format clockval|now ?-format string? ?-gmt boolean? \
                 ?-locale LOCALE? ?-timezone ZONE?"
            }
            ClockOp::Format if release == TclVersion::V8_4 => {
                "clock format clockval ?-format string? ?-gmt boolean?"
            }
            ClockOp::Format => {
                "clock format clockval ?-format string? ?-gmt boolean? \
                 ?-locale LOCALE? ?-timezone ZONE?"
            }
            ClockOp::Scan if native => {
                "clock scan string ?-base seconds? ?-format string? ?-gmt boolean? \
                 ?-locale LOCALE? ?-timezone ZONE? ?-validate boolean?"
            }
            ClockOp::Scan if release == TclVersion::V8_4 => {
                "clock scan dateString ?-base clockValue? ?-gmt boolean?"
            }
            ClockOp::Scan => {
                "clock scan string ?-base seconds? ?-format string? ?-gmt boolean? \
                 ?-locale LOCALE? ?-timezone ZONE?"
            }
            ClockOp::Add if native => {
                "clock add clockval|now ?number units?...?-gmt boolean? \
                 ?-locale LOCALE? ?-timezone ZONE?"
            }
            ClockOp::Add if !bare => {
                "clock add clockval ?number units?... ?-gmt boolean? \
                 ?-locale LOCALE? ?-timezone ZONE?"
            }
            ClockOp::Add if release == TclVersion::V8_6 => "clock add clockval ?arg ...?",
            ClockOp::Add => "clock add clockval ...",
        }
    }

    /// The options this command takes under `release`. 8.4's C clock knows
    /// only `-format`/`-gmt` (format) and `-base`/`-gmt` (scan); 8.5's script
    /// clock adds `-locale`/`-timezone` and `clock add`; 9.0 adds `clock scan
    /// -validate`. `clock add` is not in 8.4, so 8.4 keeps 8.5's table for it.
    fn allowed(self, release: TclVersion) -> &'static [&'static str] {
        match (self, release) {
            (ClockOp::Format, TclVersion::V8_4) => &["-format", "-gmt"],
            (ClockOp::Scan, TclVersion::V8_4) => &["-base", "-gmt"],
            (ClockOp::Format, _) => &["-format", "-gmt", "-locale", "-timezone"],
            (ClockOp::Scan, TclVersion::V8_5 | TclVersion::V8_6) => {
                &["-base", "-format", "-gmt", "-locale", "-timezone"]
            }
            (ClockOp::Scan, _) => &[
                "-base",
                "-format",
                "-gmt",
                "-locale",
                "-timezone",
                "-validate",
            ],
            (ClockOp::Add, _) => &["-gmt", "-locale", "-timezone"],
        }
    }

    /// The error a word outside [`Self::allowed`] raises under `release`:
    ///
    ///   tclsh8.4.20: clock format 0 -bogus 1 -> bad switch "-bogus": must
    ///       be -format or -gmt (no error code)
    ///   tclsh8.5.19: clock scan 0 -bogus x -> bad switch "-bogus", must be
    ///       -base, -format, -gmt, -locale or -timezone (CLOCK badSwitch)
    ///   tclsh8.6.18: clock add 0 -bogus x -> bad option "-bogus", must be
    ///       -gmt, -locale or -timezone (CLOCK badOption)
    ///   tclsh9.0.5: clock scan 0 -bogus x -> bad option "-bogus": must be
    ///       -base, -format, -gmt, -locale, -timezone or -validate
    fn rejection(self, release: TclVersion, word: &str) -> CmdError {
        let (separator, choices) = match (self, release) {
            (ClockOp::Format, TclVersion::V8_4) => (":", "-format or -gmt"),
            (ClockOp::Scan, TclVersion::V8_4) => (":", "-base or -gmt"),
            (ClockOp::Format, _) => (":", "-format, -gmt, -locale, or -timezone"),
            (ClockOp::Scan, TclVersion::V8_5 | TclVersion::V8_6) => {
                (",", "-base, -format, -gmt, -locale or -timezone")
            }
            (ClockOp::Add, TclVersion::V8_4 | TclVersion::V8_5 | TclVersion::V8_6) => {
                (",", "-gmt, -locale or -timezone")
            }
            (ClockOp::Scan, _) => (":", "-base, -format, -gmt, -locale, -timezone or -validate"),
            (ClockOp::Add, _) => (":", "-gmt, -locale, or -timezone"),
        };
        let (noun, code) = match release {
            TclVersion::V8_4 => ("switch", None),
            TclVersion::V8_5 => ("switch", Some("badSwitch")),
            _ => ("option", Some("badOption")),
        };
        let message = format!("bad {noun} \"{word}\"{separator} must be {choices}");
        match code {
            Some(code) => CmdError::with_error_code(
                message,
                tcl_syntax::list::join_list(["CLOCK", code, word]),
            ),
            None => CmdError::new(message),
        }
    }
}

const OPTIONS: OptionTable = OptionTable::abbreviating(
    "option",
    &[
        "-base",
        "-format",
        "-gmt",
        "-locale",
        "-timezone",
        "-validate",
    ],
);
const OPT_BASE: usize = 0;
const OPT_FORMAT: usize = 1;
const OPT_GMT: usize = 2;
const OPT_LOCALE: usize = 3;
const OPT_TIMEZONE: usize = 4;
const OPT_VALIDATE: usize = 5;

/// The options `ClockParseFmtScnArgs` extracted, with the clock value or
/// `-base` already read as seconds.
struct ClockArgs {
    base: i64,
    format: Option<String>,
    gmt: bool,
    locale: Option<String>,
    timezone: Option<String>,
    validate: Option<bool>,
}

impl ClockArgs {
    /// The zone these options select.
    fn zone<O, V>(
        &self,
        ops: &mut O,
        zones: &Zoneinfo<'_>,
        release: TclVersion,
    ) -> Result<Zone, CmdError>
    where
        O: ValueOps<Value = V> + VarStore<Value = V>,
    {
        Zone::for_call(ops, self.gmt, self.timezone.as_deref(), zones, release)
    }

    /// The message catalogue these options select.
    fn catalog<O, V>(&self, ops: &mut O, release: TclVersion) -> Result<Catalog, CmdError>
    where
        O: ValueOps<Value = V> + VarStore<Value = V>,
    {
        match &self.locale {
            Some(name) => Catalog::load(ops, name, release),
            None => Ok(Catalog::root()),
        }
    }
}

/// `CLOCK badOption <word>`, the identity every rejected option, clock value
/// and `-base` carries.
fn bad_option(message: impl Into<String>, word: &str) -> CmdError {
    CmdError::with_error_code(
        message,
        tcl_syntax::list::join_list(["CLOCK", "badOption", word]),
    )
}

/// C's `ClockParseFmtScnArgs`. `rest[0]` is the clock value (format/add) or
/// the input string (scan); the option words sit at the odd positions, and
/// `clock add` passes over any that read as wide integers (its counts).
fn parse_args<O, V>(
    ops: &mut O,
    rest: &[V],
    op: ClockOp,
    now: i64,
    release: TclVersion,
) -> Result<ClockArgs, CmdError>
where
    O: ValueOps<Value = V>,
{
    let old = release == TclVersion::V8_4;
    let uneven = rest.len().is_multiple_of(2);
    let wrong_arguments = || {
        let usage = op.usage(release, rest.is_empty());
        let message = format!("wrong # args: should be \"{usage}\"");
        if old {
            CmdError::new(message)
        } else {
            CmdError::with_error_code(message, "CLOCK wrongNumArgs")
        }
    };
    // 8.4 reads the options that are whole before it counts them.
    if rest.is_empty() || (uneven && !old) || (old && rest.len() > 5) {
        return Err(wrong_arguments());
    }
    let mut args = ClockArgs {
        base: now,
        format: None,
        gmt: false,
        locale: None,
        timezone: None,
        validate: None,
    };
    let mut base = (op != ClockOp::Scan).then_some(0);
    let mut saw: u32 = 0;
    for i in (1..rest.len() - usize::from(uneven)).step_by(2) {
        if op == ClockOp::Add && ops.as_int(&rest[i]).is_ok() {
            continue;
        }
        let word = ops.as_str(&rest[i]).to_string();
        let index = match OPTIONS.index_of_cmd(word.as_bytes()) {
            Ok(index) if op.allowed(release).contains(&OPTIONS.names()[index]) => index,
            _ => return Err(op.rejection(release, &word)),
        };
        if saw & (1 << index) != 0 && release >= TclVersion::V9_0 {
            return Err(bad_option(
                format!("bad option \"{word}\": doubly present"),
                &word,
            ));
        }
        let value = &rest[i + 1];
        match index {
            OPT_FORMAT => args.format = Some(ops.as_str(value).to_string()),
            OPT_GMT => args.gmt = ops.as_bool(value)?,
            OPT_BASE => base = Some(i + 1),
            OPT_VALIDATE => args.validate = Some(ops.as_bool(value)?),
            OPT_TIMEZONE => args.timezone = Some(ops.as_str(value).to_string()),
            OPT_LOCALE => args.locale = Some(ops.as_str(value).to_string()),
            _ => return Err(op.rejection(release, &word)),
        }
        saw |= 1 << index;
    }
    if uneven {
        return Err(wrong_arguments());
    }
    let unchecked = op == ClockOp::Add && release < TclVersion::V8_6;
    if saw & (1 << OPT_GMT) != 0 && saw & (1 << OPT_TIMEZONE) != 0 && !unchecked {
        return Err(CmdError::with_error_code(
            "cannot use -gmt and -timezone in same call",
            "CLOCK gmtWithTimezone",
        ));
    }
    if let Some(at) = base {
        args.base = read_seconds(ops, &rest[at], now, op, release)?;
    }
    Ok(args)
}

/// Read a clock value or `-base` as C does: a wide integer within
/// `±MAX_SECONDS`, or exactly `now`/`-now`. The releases before 9.0 have no
/// `now` and report the integer.
fn read_seconds<O, V>(
    ops: &mut O,
    value: &V,
    now: i64,
    op: ClockOp,
    release: TclVersion,
) -> Result<i64, CmdError>
where
    O: ValueOps<Value = V>,
{
    let word = ops.as_str(value).to_string();
    if release < TclVersion::V9_0 {
        return ops.as_int(value).map_err(|error| {
            if op == ClockOp::Format || matches!(error, ValueError::IntegerOverflow) {
                return error.into();
            }
            match ops.as_double(value) {
                Ok(_) if release >= TclVersion::V8_6 => CmdError::with_error_code(
                    format!("expected integer but got \"{word}\""),
                    "TCL VALUE INTEGER",
                ),
                Err(_) if op == ClockOp::Add => {
                    CmdError::new(format!("expected number but got \"{word}\""))
                }
                _ => CmdError::new(format!("expected integer but got \"{word}\"")),
            }
        });
    }
    match ops.as_int(value) {
        Ok(secs) if (-MAX_SECONDS..=MAX_SECONDS).contains(&secs) => Ok(secs),
        Ok(_) | Err(ValueError::IntegerOverflow) => {
            Err(bad_option("integer value too large to represent", &word))
        }
        Err(_) if word == "now" || word == "-now" => Ok(now),
        Err(_) => Err(bad_option(
            format!("bad seconds \"{word}\": must be now or integer"),
            &word,
        )),
    }
}

/// `clock format clockval|now ?-format string? ?-gmt boolean? ?-locale l? ?-timezone z?`.
fn format<O, V>(
    ops: &mut O,
    rest: &[V],
    now: &Now,
    zones: &Zoneinfo<'_>,
    release: TclVersion,
) -> Result<V, CmdError>
where
    O: ValueOps<Value = V> + VarStore<Value = V>,
{
    let args = parse_args(ops, rest, ClockOp::Format, now.secs, release)?;
    let zone = args.zone(ops, zones, release)?;
    let fmt = args.format.as_deref().unwrap_or(DEFAULT_FORMAT);
    let reading = zone.at(args.base);
    let local = args.base.checked_add(reading.offset).ok_or_else(overflow)?;
    let catalog = args.catalog(ops, release)?;
    let instant = Instant::at(local, conversion::changeover(&catalog, release));
    let rendering = Rendering {
        zone: &reading,
        seconds: args.base,
        catalog: &catalog,
        release,
    };
    Ok(ops.new_str(&conversion::render(&instant, fmt, &rendering)?))
}

/// `clock add`'s units, in C's table order (`week` beside `weeks` so `week`
/// is no ambiguous prefix).
const UNITS: OptionTable = OptionTable::abbreviating(
    "unit",
    &[
        "years", "months", "week", "weeks", "days", "weekdays", "hours", "minutes", "seconds",
    ],
);

/// `word` as `release`'s `clock add` reads a unit. 9.0's C `clock add` takes
/// any unique prefix of [`UNITS`]; 8.5 and 8.6's script `clock add` takes only
/// each unit's singular or plural word and has no `weekdays` (measured: tclsh
/// 8.5.19 and 8.6.18 refuse `d`, `mo`, `weekdays` with `CLOCK badUnit`; 9.0.4
/// and 9.1.0 accept them).
fn unit_under(word: &str, release: TclVersion) -> Result<Unit, CmdError> {
    if release >= TclVersion::V9_0 {
        return Ok(Unit::from_index(UNITS.index_of_cmd(word.as_bytes())?));
    }
    let unit = match word {
        "year" | "years" => Unit::Years,
        "month" | "months" => Unit::Months,
        "week" | "weeks" => Unit::Weeks,
        "day" | "days" => Unit::Days,
        "hour" | "hours" => Unit::Hours,
        "minute" | "minutes" => Unit::Minutes,
        "second" | "seconds" => Unit::Seconds,
        _ => {
            return Err(CmdError::with_error_code(
                format!(
                    "unknown unit \"{word}\", must be  years, months, weeks, days, hours, minutes or seconds"
                ),
                tcl_syntax::list::join_list(["CLOCK", "badUnit", word]),
            ));
        }
    };
    Ok(unit)
}

/// A resolved `clock add` unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Unit {
    Years,
    Months,
    Weeks,
    Days,
    Weekdays,
    Hours,
    Minutes,
    Seconds,
}

impl Unit {
    fn from_index(index: usize) -> Self {
        match index {
            0 => Unit::Years,
            1 => Unit::Months,
            2 | 3 => Unit::Weeks,
            4 => Unit::Days,
            5 => Unit::Weekdays,
            6 => Unit::Hours,
            7 => Unit::Minutes,
            _ => Unit::Seconds,
        }
    }

    /// The largest count magnitude C accepts: a C `int` for the date units,
    /// the clock-value bound for the time units.
    fn max_count(self) -> i64 {
        match self {
            Unit::Hours | Unit::Minutes | Unit::Seconds => MAX_SECONDS,
            _ => 0x7fff_ffff,
        }
    }
}

/// `clock add clockval|now ?count unit ...? ?-gmt boolean? ?-locale l? ?-timezone z?`.
fn add<O, V>(
    ops: &mut O,
    rest: &[V],
    now: &Now,
    zones: &Zoneinfo<'_>,
    release: TclVersion,
) -> Result<V, CmdError>
where
    O: ValueOps<Value = V> + VarStore<Value = V>,
{
    let args = parse_args(ops, rest, ClockOp::Add, now.secs, release)?;
    let zone = args.zone(ops, zones, release)?;
    let mut t = args.base;
    if release >= TclVersion::V9_0 {
        let mut info = DateInfo::new(args.base, zone, Limits::default(), release).for_add();
        for i in (1..rest.len()).step_by(2) {
            if let Ok(count) = ops.as_int(&rest[i]) {
                info.add(count, unit_under(&ops.as_str(&rest[i + 1]), release)?)?;
            }
        }
        return Ok(ops.new_int(info.added()?));
    }
    for i in (1..rest.len()).step_by(2) {
        let Ok(count) = ops.as_int(&rest[i]) else {
            continue;
        };
        let unit = unit_under(&ops.as_str(&rest[i + 1]), release)?;
        if !(-unit.max_count()..=unit.max_count()).contains(&count) {
            return Err(overflow());
        }
        if count != 0 {
            t = add_units(t, count, unit, &zone)?;
        }
    }
    Ok(ops.new_int(t))
}

/// Upper bound (magnitude) on a civil year passed to `days_from_civil` in the
/// calendar-add path. Any year beyond this yields an epoch far outside the wide
/// range (a year holds ~3.15e7 seconds, so even `±3e11` years overflows `i64`
/// seconds), and `days_from_civil`'s own `i64` arithmetic would itself overflow
/// well before then — so a larger year is reported as a clean overflow rather
/// than wrapped. Comfortably below where `era * 146097` could exceed `i64`.
const MAX_CIVIL_YEAR: i64 = 300_000_000_000;

/// C's `ClockWeekdaysOffs`: the calendar days spanning `offs` weekdays from a
/// day whose ISO weekday (Monday 1 … Sunday 7) is `day_of_week`.
/// `stored` is what the release keeps of a count of days.
fn weekdays_offs(day_of_week: i64, offs: i64, stored: fn(i64) -> i64) -> i64 {
    let mut weeks = offs / 5;
    let mut offs = offs % 5;
    if offs < 0 {
        offs += 5;
        weeks -= 1;
    }
    offs = stored(offs + 7 * weeks);
    let mut result_day = day_of_week + offs.rem_euclid(7);
    if day_of_week > 5 {
        let adj = 5 - day_of_week;
        offs += adj;
        result_day += adj;
    }
    if result_day > 5 {
        offs += 2;
    }
    stored(offs)
}

/// Apply `count` of `unit` to the timestamp `t` (UTC seconds). Hours, minutes
/// and seconds add elapsed time; days, weeks, weekdays, months and years move
/// the civil date in `zone`, keeping the wall-clock time (so `1 day` across a
/// DST change is 23 or 25 hours, as in tclsh), with months/years clamping the
/// day to the target month's length.
fn add_units(t: i64, count: i64, unit: Unit, zone: &Zone) -> Result<i64, CmdError> {
    let scale = match unit {
        Unit::Seconds => Some(1),
        Unit::Minutes => Some(60),
        Unit::Hours => Some(3600),
        _ => None,
    };
    if let Some(scale) = scale {
        // `count` and `t` are both user-controlled wides; compute `t + count*scale`
        // in i128 so neither the multiply nor the add can wrap before the range
        // check.
        let secs = i128::from(t) + i128::from(count) * i128::from(scale);
        return i64::try_from(secs).map_err(|_| overflow());
    }
    let local_in = t.checked_add(zone.offset_at(t)).ok_or_else(overflow)?;
    let days = match unit {
        Unit::Days => Some(count),
        Unit::Weeks => Some(count.checked_mul(7).ok_or_else(overflow)?),
        Unit::Weekdays => {
            let weekday = Civil::from_secs(local_in).weekday;
            let iso = if weekday == 0 { 7 } else { weekday };
            Some(weekdays_offs(iso, count, identity))
        }
        _ => None,
    };
    let local = match days {
        Some(days) => i128::from(local_in) + i128::from(days) * 86_400,
        None => shift_months(local_in, count, unit)?,
    };
    let local = i64::try_from(local).map_err(|_| overflow())?;
    Ok(zone.to_utc(local)?.utc)
}

/// Local seconds `local_in` moved by `count` months (or years), clamping the
/// day to the target month's length.
fn shift_months(local_in: i64, count: i64, unit: Unit) -> Result<i128, CmdError> {
    let months = if unit == Unit::Years {
        i128::from(count) * 12
    } else {
        i128::from(count)
    };
    let c = Civil::from_secs(local_in);
    // The civil month tally and the resulting year are derived in i128 so a huge
    // `count` of months/years cannot overflow before we clamp it to a real date.
    let total = (i128::from(c.month) - 1) + months;
    let year_i128 = i128::from(c.year) + total.div_euclid(12);
    // `days_from_civil` does its own i64 arithmetic (`era * 146097`, `yoe * 365`),
    // which itself overflows for an astronomically large year — and such a year
    // could never yield an epoch inside the wide range anyway (the seconds in a
    // year past `MAX_CIVIL_YEAR` exceed `i64`). Reject it as a clean overflow
    // before the call rather than letting the helper wrap.
    if year_i128 > i128::from(MAX_CIVIL_YEAR) || year_i128 < -i128::from(MAX_CIVIL_YEAR) {
        return Err(overflow());
    }
    let year = year_i128 as i64; // bounded above, so the cast is exact
    // `rem_euclid(12)` is in `0..=11`, so the `+ 1` and cast are safe.
    let month = (total.rem_euclid(12) + 1) as u32;
    let day = c.day.min(days_in_month(year, month));
    Ok(i128::from(days_from_civil(year, month, day)) * 86_400 + i128::from(c.tod))
}

/// `clock scan inputString -format formatString ?-base seconds? ?-gmt boolean?
/// ?-validate boolean? …` — parse `inputString` per `formatString` into an
/// epoch timestamp, using the legacy date grammar when no format is given.
fn scan<O, V>(
    ops: &mut O,
    rest: &[V],
    now: &Now,
    zones: &Zoneinfo<'_>,
    release: TclVersion,
    limits: Limits,
) -> Result<V, CmdError>
where
    O: ValueOps<Value = V> + VarStore<Value = V>,
{
    let args = parse_args(ops, rest, ClockOp::Scan, now.secs, release)?;
    let zone = args.zone(ops, zones, release)?;
    let limits = Limits {
        validate: args.validate.unwrap_or(limits.validate),
        ..limits
    };
    let input = ops.as_str(&rest[0]).to_string();
    let Some(fmt) = &args.format else {
        if args.locale.is_some() {
            return Err(CmdError::with_error_code(
                "legacy [clock scan] does not support -locale",
                "CLOCK flagWithLegacyFormat",
            ));
        }
        if release >= TclVersion::V9_0 {
            let seconds = DateInfo::new(args.base, zone, limits, release)
                .scan_free(&input, &mut |name| Zone::find(ops, name, zones, release))?;
            return Ok(ops.new_int(seconds));
        }
        return match free_scan::scan(&input, &args, &zone, release) {
            Ok(seconds) => Ok(ops.new_int(seconds)),
            // 8.4 gives no reason.
            Err(_) if release == TclVersion::V8_4 => Err(CmdError::new(format!(
                "unable to convert date-time string \"{input}\""
            ))),
            Err(error) => Err(error),
        };
    };
    let catalog = args.catalog(ops, release)?;
    if release >= TclVersion::V9_0 {
        let info = DateInfo::new(args.base, zone, limits, release);
        let seconds = native::scan_format(info, &input, fmt, &catalog, &mut |name| {
            Zone::find(ops, name, zones, release)
        })?;
        return Ok(ops.new_int(seconds));
    }
    let scanned = format_scan::scan(&input, fmt, &catalog, release)?;
    let zone = match &scanned.zone {
        Some(name) => scanned_zone(name, zones, release)?,
        None => zone,
    };
    let base = args
        .base
        .checked_add(zone.offset_at(args.base))
        .ok_or_else(overflow)?;
    let base = Instant::at(base, conversion::changeover(&catalog, release));
    let local = match scanned.moment(&base, &catalog, release)? {
        Moment::Absolute(seconds) => return Ok(ops.new_int(seconds)),
        Moment::Local(seconds) => seconds,
    };
    Ok(ops.new_int(zone.to_utc(local)?.utc))
}

/// The zone a scanned `%z` or `%Z` names before Tcl 9.
fn scanned_zone(name: &str, zones: &Zoneinfo<'_>, release: TclVersion) -> Result<Zone, CmdError> {
    if name.starts_with(['+', '-']) {
        return Zone::named(name, zones, release);
    }
    let word = name.to_lowercase();
    match free_scan::offset(&word, release) {
        Some(seconds) => Ok(Zone::scan_offset(seconds)),
        None => Err(CmdError::with_error_code(
            format!("time zone \"{word}\" not found"),
            tcl_syntax::list::join_list(["CLOCK", "badTZName", &word]),
        )),
    }
}

// civil date

/// A broken-down civil date/time (always relative to whatever zone the caller
/// applied via the offset).
struct Civil {
    year: i64,
    month: u32,
    day: u32,
    /// Seconds-of-day (`hour*3600 + min*60 + sec`), kept for re-composition.
    tod: i64,
    /// 0 = Sunday … 6 = Saturday.
    weekday: i64,
}

impl Civil {
    fn from_secs(secs: i64) -> Self {
        let days = secs.div_euclid(86_400);
        let tod = secs.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        // 1970-01-01 was a Thursday (weekday 4 with Sunday = 0).
        let weekday = (days.rem_euclid(7) + 4).rem_euclid(7);
        Self {
            year,
            month,
            day,
            tod,
            weekday,
        }
    }
}

/// Days since the Unix epoch → `(year, month, day)` (Hinnant's `civil_from_days`).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `(year, month, day)` → days since the Unix epoch (Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400; // [0, 399]
    let mi = i64::from(m);
    let doy = (153 * (if mi > 2 { mi - 3 } else { mi + 9 }) + 2) / 5 + (i64::from(d) - 1); // [0,365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe - 719_468
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: u32) -> u32 {
    const DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if m == 2 && is_leap(y) {
        29
    } else {
        DAYS[(m - 1) as usize]
    }
}

/// Convert a 24-hour `hour` to its 12-hour-clock value (`%I`/`%l`).
fn hour12(hour: i64) -> i64 {
    let h = hour % 12;
    if h == 0 { 12 } else { h }
}

mod catalog;
mod configure;
mod conversion;
mod format_scan;
mod free_scan;
mod native;
mod zone;
mod zoneinfo;

use catalog::Catalog;
pub use configure::{Limits, Settings};
use conversion::{Instant, Rendering};
use format_scan::Moment;
use native::DateInfo;
use zone::Zone;
use zoneinfo::Zoneinfo;

/// One clock format conversion recognised by the shared renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Specifier {
    /// Byte offset of `%` in the format string.
    pub start: usize,
    /// Byte offset immediately after the conversion.
    pub end: usize,
    /// Optional locale modifier (`E` or `O`).
    pub modifier: Option<u8>,
    /// The conversion letter.
    pub letter: u8,
}

/// The conversions of a clock format, those of every release. `E` and `O` are
/// locale modifiers only when a conversion follows that takes them.
#[must_use]
pub fn specifiers(fmt: &str) -> Vec<Specifier> {
    let bytes = fmt.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        let modifier = bytes
            .get(i)
            .copied()
            .filter(|modifier| matches!(modifier, b'E' | b'O'));
        i += usize::from(modifier.is_some());
        if let Some(&letter) = bytes.get(i)
            && conversion::is_known(modifier.map(char::from), char::from(letter))
        {
            i += 1;
            out.push(Specifier {
                start,
                end: i,
                modifier,
                letter,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tcl_8_4_options_are_c_clocks() {
        // tclsh 8.4.20: clock format 0 -locale C -> bad switch "-locale":
        // must be -format or -gmt; clock scan 1970 -format %Y -> bad switch
        // "-format": must be -base or -gmt; clock clicks -microseconds ->
        // bad switch "-microseconds": must be -milliseconds. None sets an
        // error code.
        let v84 = TclVersion::V8_4;
        assert_eq!(option_names("format", v84), Some(&["-format", "-gmt"][..]));
        assert_eq!(option_names("scan", v84), Some(&["-base", "-gmt"][..]));
        assert_eq!(option_names("clicks", v84), Some(&["-milliseconds"][..]));
        assert_eq!(
            ClockOp::Format.rejection(v84, "-locale").into_parts(),
            (
                "bad switch \"-locale\": must be -format or -gmt".to_owned(),
                None
            )
        );
        assert_eq!(
            ClockOp::Scan.rejection(v84, "-format").message(),
            "bad switch \"-format\": must be -base or -gmt"
        );
        let err = clicks_options(v84)
            .index_of_in(b"-microseconds", v84)
            .unwrap_err();
        assert_eq!(
            err.into_parts(),
            (
                "bad switch \"-microseconds\": must be -milliseconds".to_owned(),
                None
            )
        );
    }

    #[test]
    fn civil_round_trips_and_known_dates() {
        // 1970-01-01 is day 0, a Thursday.
        let c = Civil::from_secs(0);
        assert_eq!((c.year, c.month, c.day), (1970, 1, 1));
        assert_eq!(c.weekday, 4); // Thursday
        // 2023-11-14 22:13:20 UTC (the tclsh reference timestamp).
        let c = Civil::from_secs(1_700_000_000);
        assert_eq!((c.year, c.month, c.day), (2023, 11, 14));
        assert_eq!(c.tod, 80_000);
        assert_eq!(c.weekday, 2); // Tuesday
    }

    #[test]
    fn days_civil_inverse() {
        for &z in &[-50_000_i64, -1, 0, 1, 19_000, 100_000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
    }

    fn rendered(seconds: i64, format: &str, locale: &str, release: TclVersion) -> String {
        let zone = Zone::gmt().at(0);
        let catalog = Catalog::shipped(locale);
        let rendering = Rendering {
            zone: &zone,
            seconds,
            catalog: &catalog,
            release,
        };
        let instant = Instant::at(seconds, conversion::changeover(&catalog, release));
        conversion::render(&instant, format, &rendering)
            .unwrap_or_else(|error| error.message().to_owned())
    }

    #[test]
    fn render_hebrew_names_and_quoted_eras() {
        let hebrew = |seconds, format| rendered(seconds, format, "he", TclVersion::V9_0);
        assert_eq!(hebrew(0, "%a %A %b %B %EE"), "ה יום חמישי ינו ינואר לסה\"נ");
        assert_eq!(hebrew(-62_200_000_000, "%EE"), "לפסה\"נ");
    }

    #[test]
    fn conversions_follow_the_release() {
        use TclVersion::{V8_4, V8_5, V8_6, V9_0};
        // tclsh<release>: clock format <seconds> -format <format> -gmt 1
        for (seconds, format, release, expected) in [
            (1_700_000_000, "%c", V8_4, "Tue Nov 14 22:13:20 2023"),
            (
                1_700_000_000,
                "%D %x %F",
                V8_4,
                "11/14/23 11/14/23 2023-11-14",
            ),
            (1_700_000_000, "%D %x %F", V8_6, "11/14/2023 11/14/2023 %F"),
            (1_700_000_000, "%r", V8_4, "10:13:20 PM"),
            (1_700_000_000, "%r", V8_6, "10:13:20 pm"),
            (1_700_000_000, "%Ez %ES %Er", V9_0, "%Ez %ES %Er"),
            (1_700_000_000, "%EE %Ea", V8_4, "%EE %Ea"),
            (1_700_000_000, "%EY %OS %Ou", V8_6, "2023 20 02"),
            (1_700_000_000, "%P %N %J", V8_6, "pm 11 2460263"),
            (1_234_567_890, "%U %V %W %G %g", V8_6, "06 07 06 2009 09"),
            (1_234_567_890, "%Q", V8_6, "Stardate 63117.9"),
            (
                1_234_567_890,
                "%Ej %EJ",
                V9_0,
                "2454876.48020833 2454876.98020833",
            ),
            (1_234_567_890, "%Ej %EJ", V8_6, "%Ej %EJ"),
            (0, "%E", V8_6, ""),
            (0, "%E", V9_0, "%E"),
            // The Julian calendar, and years before the common era.
            (-11_676_182_400, "%Y-%m-%d", V8_6, "1599-12-31"),
            (-11_676_182_400, "%Y-%m-%d", V9_0, "1599-12-21"),
            (-20_000_000_000, "%Y-%m-%d", V8_4, "1336-03-23"),
            (-20_000_000_000, "%Y-%m-%d", V8_5, "1336-03-15"),
            (-99_999_999_999, "%EE %Y-%m-%d", V9_0, "B.C.E. 1200-02-26"),
            (-99_999_999_999, "%Y-%m-%d", V8_4, "-1199-02-15"),
            // The week's year near the change of era, which C counts oddly.
            (-62_135_596_801, "%G %V", V9_0, "0001 53"),
            (-62_135_596_800, "%G %V", V9_0, "0000 01"),
        ] {
            assert_eq!(
                rendered(seconds, format, "", release),
                expected,
                "{format} in {release:?}"
            );
        }
    }

    fn scanned(input: &str, format: &str, release: TclVersion) -> Result<i64, CmdError> {
        let catalog = Catalog::root();
        if release >= TclVersion::V9_0 {
            let info = DateInfo::new(0, Zone::gmt(), Limits::default(), release);
            return native::scan_format(info, input, format, &catalog, &mut |name| {
                panic!("{name} is no zone of these tests")
            });
        }
        let base = Instant::at(0, conversion::changeover(&catalog, release));
        let moment = format_scan::scan(input, format, &catalog, release)?
            .moment(&base, &catalog, release)?;
        Ok(match moment {
            Moment::Absolute(seconds) | Moment::Local(seconds) => seconds,
        })
    }

    #[test]
    fn scan_with_format_reads_every_conversion() {
        use TclVersion::{V8_6, V9_0};
        // tclsh<release>: clock scan <input> -format <format> -base 0 -gmt 1
        for (input, format, expected) in [
            ("2023-11-14 22:13:20", "%Y-%m-%d %H:%M:%S", 1_700_000_000),
            (
                "2023-11-14 10:13:20 PM",
                "%Y-%m-%d %I:%M:%S %p",
                1_700_000_000,
            ),
            ("Tue Nov 14 22:13:20 2023", "%c", 1_700_000_000),
            ("20231114", "%Y%m%d", 1_699_920_000),
            ("2023 318", "%Y %j", 1_699_920_000),
            ("2023-W46-2", "%G-W%V-%u", 1_699_920_000),
            ("novem 14 23", "%b %d %y", 1_699_920_000),
            ("1700000000", "%s", 1_700_000_000),
        ] {
            for release in [V8_6, V9_0] {
                assert_eq!(
                    scanned(input, format, release).unwrap(),
                    expected,
                    "{format}"
                );
            }
        }
        for (input, format) in [("xyz", "%Y"), ("Foo", "%b"), ("Ju", "%b")] {
            for release in [V8_6, V9_0] {
                let error = scanned(input, format, release).unwrap_err();
                assert_eq!(
                    error.message(),
                    "input string does not match supplied format"
                );
                assert_eq!(error.error_code(), Some("CLOCK badInputString"));
            }
        }
        // 9.x refuses the month that earlier releases carry over.
        assert_eq!(
            scanned("2023-13-01", "%Y-%m-%d", V8_6).unwrap(),
            1_704_067_200
        );
        assert_eq!(
            scanned("2023-13-01", "%Y-%m-%d", V9_0)
                .unwrap_err()
                .message(),
            "unable to convert input string: invalid month"
        );
    }

    #[test]
    fn specifiers_include_complete_locale_modifiers() {
        assert_eq!(
            specifiers("%EY %OS %E"),
            vec![
                Specifier {
                    start: 0,
                    end: 3,
                    modifier: Some(b'E'),
                    letter: b'Y',
                },
                Specifier {
                    start: 4,
                    end: 7,
                    modifier: Some(b'O'),
                    letter: b'S',
                },
            ]
        );
    }

    #[test]
    fn add_calendar_months() {
        let utc = Zone::gmt();
        // +2 days and +3 calendar months from 2023-11-14.
        assert_eq!(
            add_units(1_700_000_000, 2, Unit::Days, &utc).unwrap(),
            1_700_172_800
        );
        let plus3 = add_units(1_700_000_000, 3, Unit::Months, &utc).unwrap();
        let c = Civil::from_secs(plus3);
        assert_eq!((c.year, c.month, c.day), (2024, 2, 14));
    }

    #[test]
    fn add_units_overflow_is_a_clean_error() {
        // `clock add 0 9223372036854775807 weeks` (and the calendar units)
        // must report the clean overflow error tclsh raises, not panic/wrap.
        let utc = Zone::gmt();
        let msg = "integer value too large to represent";
        assert_eq!(
            add_units(0, i64::MAX, Unit::Weeks, &utc)
                .unwrap_err()
                .message(),
            msg
        );
        assert_eq!(
            add_units(i64::MAX, 1, Unit::Seconds, &utc)
                .unwrap_err()
                .message(),
            msg
        );
        // Calendar months/years go through the i128 month tally + civil clamp.
        assert_eq!(
            add_units(0, i64::MAX, Unit::Months, &utc)
                .unwrap_err()
                .message(),
            msg
        );
        assert_eq!(
            add_units(0, i64::MAX, Unit::Years, &utc)
                .unwrap_err()
                .message(),
            msg
        );
        // A non-overflowing add still works on the i128 path.
        assert_eq!(add_units(0, 1, Unit::Weeks, &utc).unwrap(), 7 * 86_400);
    }

    /// tclsh 9.0.4/9.1.0 take any unique unit prefix and `weekdays`; 8.5.19
    /// and 8.6.18 take only the singular and plural words.
    #[test]
    fn units_read_as_each_release_reads_them() {
        for word in ["d", "mo", "y", "weekdays", "weekday", "days"] {
            assert!(unit_under(word, TclVersion::V9_0).is_ok(), "{word}");
        }
        let ambiguous = unit_under("w", TclVersion::V9_1).expect_err("w is ambiguous");
        assert_eq!(ambiguous.error_code(), Some("TCL LOOKUP INDEX unit w"));
        for release in [TclVersion::V8_5, TclVersion::V8_6] {
            for word in ["day", "days", "month", "weeks", "second"] {
                assert!(unit_under(word, release).is_ok(), "{word} {release:?}");
            }
            for word in ["d", "mo", "weekdays", "w"] {
                let error = unit_under(word, release).expect_err(word);
                assert_eq!(
                    error.message(),
                    format!(
                        "unknown unit \"{word}\", must be  years, months, weeks, days, hours, minutes or seconds"
                    )
                );
                assert_eq!(
                    error.error_code(),
                    Some(format!("CLOCK badUnit {word}").as_str())
                );
            }
        }
    }

    #[test]
    fn weekdays_skip_the_weekend_as_c_does() {
        // ISO weekdays: Thursday 4, Sunday 7 (tclsh 9.0 `clock add … weekdays`).
        assert_eq!(weekdays_offs(4, 1, identity), 1);
        assert_eq!(weekdays_offs(4, 5, identity), 7);
        assert_eq!(weekdays_offs(4, -1, identity), -1);
        assert_eq!(weekdays_offs(7, 1, identity), 1);
        assert_eq!(weekdays_offs(5, 1, identity), 3);
    }

    #[test]
    fn a_scanned_number_past_the_wide_range_is_a_clean_error() {
        let error = scanned("9999999999999999999", "%s", TclVersion::V8_6).unwrap_err();
        assert_eq!(error.message(), "integer value too large to represent");
        assert_eq!(error.error_code(), Some("CLOCK integervalueTooLarge"));
    }
}
