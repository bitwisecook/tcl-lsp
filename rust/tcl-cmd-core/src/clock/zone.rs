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

//! `clock`'s time zones: `-gmt`, `-timezone`, the zones that a scan finds and
//! the system's zone resolve to a [`Zone`], which answers the UTC offset and
//! abbreviation at an instant and maps local seconds back to UTC.
//!
//! Offsets, POSIX strings and what a script puts into `::tcl::clock::TZData`
//! are tables of transitions, as in `clock.tcl`. Named zones come from the
//! host's database through jiff, and so does the host's own zone. The calendar
//! stays in `clock.rs`: Tcl's range is wider than jiff's.

use std::rc::Rc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tcl_dialect::TclVersion;
use tcl_runtime_api::{GLOBAL_FRAME, VarStore};
use tcl_syntax::value::ValueOps;

use super::zoneinfo::Zoneinfo;
use crate::error::CmdError;

mod posix;

/// The last second of 2099, where the transitions of `clock.tcl` end.
const LAST_TRANSITIONS: i64 = 4_102_444_799;

/// What holds from an instant to the next row's.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    from: i64,
    /// Seconds east of Greenwich.
    offset: i64,
    name: Rc<str>,
}

#[derive(Debug, Clone)]
enum Source {
    /// Rows by instant, at least one.
    Table(Rc<[Row]>),
    /// A named zone, whose offset stays what it was at the end of 2099.
    Database(TimeZone),
    /// The same with Tcl's own names for offsets, `+0200` for `+02`.
    Shipped(TimeZone),
    /// The zone of C's `localtime`, which has no such end.
    Host(TimeZone),
    /// The same from a POSIX string, whose rules start in 1970.
    HostRules(TimeZone),
}

/// A resolved `clock` time zone.
#[derive(Debug, Clone)]
pub(super) struct Zone {
    source: Source,
    /// `:localtime` has no name, so `%Z` writes the offset.
    unnamed: bool,
}

/// The zone's reading at one instant.
pub(super) struct Reading {
    /// Seconds east of UTC.
    pub offset: i64,
    /// What `%Z` renders.
    pub abbreviation: String,
}

/// Local seconds mapped back to UTC.
#[derive(Debug)]
pub(super) struct Resolved {
    pub utc: i64,
    /// The local time fell in a gap (a spring-forward hour that never occurs).
    pub in_gap: bool,
}

impl Zone {
    fn new(source: Source) -> Self {
        Self {
            source,
            unnamed: false,
        }
    }

    fn fixed(offset: i64, name: &str) -> Self {
        Self::new(Source::Table(Rc::new([Row {
            from: i64::MIN,
            offset,
            name: name.into(),
        }])))
    }

    /// An offset that the scan of an earlier release found.
    pub fn scan_offset(seconds: i64) -> Self {
        Self::fixed(seconds, &format_offset(seconds))
    }

    /// `-gmt 1`.
    pub fn gmt() -> Self {
        Self::fixed(0, "GMT")
    }

    /// The zone that the options of a call select: `-gmt` wins, then
    /// `-timezone`, then the system's zone.
    ///
    /// # Errors
    /// `-timezone` names no zone.
    pub fn for_call<O, V>(
        ops: &mut O,
        gmt: bool,
        timezone: Option<&str>,
        zones: &Zoneinfo<'_>,
        release: TclVersion,
    ) -> Result<Self, CmdError>
    where
        O: ValueOps<Value = V> + VarStore<Value = V>,
    {
        match timezone {
            _ if gmt => Ok(Self::gmt()),
            None | Some("") => Ok(Self::system(ops, zones, release)),
            Some(spec) => Self::find(ops, spec, zones, release),
        }
    }

    /// C Tcl's `GetSystemTimeZone`: what `env` names, then the host's zone.
    fn system<O, V>(ops: &mut O, zones: &Zoneinfo<'_>, release: TclVersion) -> Self
    where
        O: ValueOps<Value = V> + VarStore<Value = V>,
    {
        if release == TclVersion::V8_4 {
            return Self::host(ops, zones, release);
        }
        for variable in ["TCL_TZ", "TZ"] {
            if let Some(spec) = environment(ops, variable) {
                return Self::find(ops, &spec, zones, release)
                    .unwrap_or_else(|_| Self::local_time(ops, zones, release));
            }
        }
        Self::new(Source::Database(zones.local()))
    }

    /// The zone of C's `localtime`, which reads `TZ` as the system does.
    fn host<O, V>(ops: &mut O, zones: &Zoneinfo<'_>, release: TclVersion) -> Self
    where
        O: ValueOps<Value = V> + VarStore<Value = V>,
    {
        /// What the C library takes where a string names no rules.
        const AMERICAN: &str = ",M3.2.0,M11.1.0";
        let Some(spec) = environment(ops, "TZ") else {
            return Self::new(Source::Host(zones.local()));
        };
        let spec = spec.strip_prefix(':').unwrap_or(&spec);
        if let Ok(Some(Self {
            source: Source::Database(zone) | Source::Shipped(zone),
            ..
        })) = Self::in_database(spec, zones, release)
        {
            return Self::new(Source::Host(zone));
        }
        let rules =
            TimeZone::posix(spec).or_else(|_| TimeZone::posix(&format!("{spec}{AMERICAN}")));
        if let Ok(zone) = rules {
            return Self::new(Source::HostRules(zone));
        }
        // That is UTC under the name that the string starts with.
        let letters = spec.bytes().take_while(u8::is_ascii_alphabetic).count();
        let name = if letters < 3 { "" } else { &spec[..letters] };
        Self::fixed(0, name)
    }

    /// `:localtime`.
    fn local_time<O, V>(ops: &mut O, zones: &Zoneinfo<'_>, release: TclVersion) -> Self
    where
        O: ValueOps<Value = V> + VarStore<Value = V>,
    {
        Self {
            unnamed: true,
            ..Self::host(ops, zones, release)
        }
    }

    /// C Tcl's `SetupTimeZone`, which prefers what `TZData` has already.
    ///
    /// # Errors
    /// `spec` names no zone, or its table is malformed.
    pub fn find<O, V>(
        ops: &mut O,
        spec: &str,
        zones: &Zoneinfo<'_>,
        release: TclVersion,
    ) -> Result<Self, CmdError>
    where
        O: ValueOps<Value = V> + VarStore<Value = V>,
    {
        match ops.get_elem(GLOBAL_FRAME, "::tcl::clock::TZData", spec) {
            Some(data) => Ok(Self::new(Source::Table(table(ops, &data)?.into()))),
            None if spec == ":localtime" => Ok(Self::local_time(ops, zones, release)),
            None => Self::named(spec, zones, release),
        }
    }

    /// A fixed `±HH[[:]MM[[:]SS]]` offset, `:Name` from the zone
    /// database, a POSIX string, a bare `Name` from the database, and in Tcl 9
    /// one of the names that earlier releases knew only in a scan.
    ///
    /// # Errors
    /// `spec` names no zone.
    pub fn named(spec: &str, zones: &Zoneinfo<'_>, release: TclVersion) -> Result<Self, CmdError> {
        if let Some(offset) = fixed_offset(spec) {
            return Ok(Self::fixed(offset, spec));
        }
        if let Some(name) = spec.strip_prefix(':') {
            return Self::in_database(name, zones, release)?
                .ok_or_else(|| bad_zone(spec, format!("time zone \"{spec}\" not found")));
        }
        match posix::rows(spec, release) {
            Ok(rows) => return Ok(Self::new(Source::Table(rows.into()))),
            Err(posix::Refusal::JulianDay) => {
                return Err(CmdError::new("missing value to go with key"));
            }
            Err(posix::Refusal::Syntax) => {}
        }
        if let Some(zone) = Self::in_database(spec, zones, release)? {
            return Ok(zone);
        }
        if release >= TclVersion::V9_0
            && let Some(name) = legacy(&spec.to_lowercase())
        {
            let offset = fixed_offset(name).expect("the table has offsets");
            return Ok(Self::fixed(offset, name));
        }
        Err(if release < TclVersion::V8_6 {
            CmdError::new(format!("time zone {spec} not found"))
        } else {
            bad_zone(
                &format!(":{spec}"),
                format!("time zone \":{spec}\" not found"),
            )
        })
    }

    fn in_database(
        name: &str,
        zones: &Zoneinfo<'_>,
        release: TclVersion,
    ) -> Result<Option<Self>, CmdError> {
        if escapes(name, release) {
            return if release < TclVersion::V8_6 {
                Ok(None)
            } else {
                Err(bad_zone(
                    &format!(":{name}"),
                    format!("time zone \":{name}\" not valid"),
                ))
            };
        }
        // jiff finds a name in any case, Tcl only as it is written.
        let known = zones
            .in_system(name)
            .filter(|zone| zone.iana_name().is_none_or(|known| known == name));
        Ok(match known {
            Some(zone) if release < TclVersion::V8_6 => Some(Source::Database(zone)),
            Some(zone) => Some(Source::Shipped(zone)),
            None => zones.in_paths(name).map(Source::Database),
        }
        .map(Self::new))
    }

    pub fn is_gmt(&self) -> bool {
        matches!(&self.source, Source::Table(rows)
            if matches!(&**rows, [row] if row.offset == 0 && &*row.name == "GMT"))
    }

    /// The offset and abbreviation in force at UTC second `secs`.
    pub fn at(&self, secs: i64) -> Reading {
        let offset = self.offset_at(secs);
        let abbreviation = match &self.source {
            _ if self.unnamed => format_offset(offset),
            Source::Table(rows) => row_at(rows, secs).name.to_string(),
            Source::Database(zone) | Source::Shipped(zone) => {
                let info = zone.to_offset_info(timestamp(secs.min(LAST_TRANSITIONS)));
                let name = info.abbreviation();
                if matches!(self.source, Source::Shipped(_)) && is_hours(zone, name) {
                    format!("{name}00")
                } else {
                    name.to_owned()
                }
            }
            Source::Host(zone) | Source::HostRules(zone) => {
                let info = zone.to_offset_info(self.host_timestamp(secs));
                info.abbreviation().to_owned()
            }
        };
        Reading {
            offset,
            abbreviation,
        }
    }

    /// The offset in force at UTC second `secs`.
    pub fn offset_at(&self, secs: i64) -> i64 {
        let (zone, at) = match &self.source {
            Source::Table(rows) => return row_at(rows, secs).offset,
            Source::Database(zone) | Source::Shipped(zone) => {
                (zone, timestamp(secs.min(LAST_TRANSITIONS)))
            }
            Source::Host(zone) | Source::HostRules(zone) => (zone, self.host_timestamp(secs)),
        };
        zone.to_offset(at).seconds().into()
    }

    /// C's `tm_isdst` at UTC second `secs`.
    pub fn is_summer(&self, secs: i64) -> bool {
        match &self.source {
            Source::Table(rows) => {
                let standard = rows.iter().map(|row| row.offset).min();
                standard.is_some_and(|standard| row_at(rows, secs).offset > standard)
            }
            Source::Database(zone)
            | Source::Shipped(zone)
            | Source::Host(zone)
            | Source::HostRules(zone) => zone
                .to_offset_info(self.host_timestamp(secs))
                .dst()
                .is_dst(),
        }
    }

    /// The instant that C's `localtime` looks up. Past jiff's last year it is
    /// the same one of the calendar's 400 years.
    fn host_timestamp(&self, secs: i64) -> Timestamp {
        const CYCLE: i64 = 146_097 * 86_400;
        let last = Timestamp::MAX.as_second();
        let secs = if secs > last {
            last - CYCLE + (secs - last).rem_euclid(CYCLE)
        } else if matches!(self.source, Source::HostRules(_)) {
            secs.max(0)
        } else {
            secs
        };
        timestamp(secs)
    }

    /// Map local seconds (UTC seconds shifted by the zone offset) back to UTC.
    ///
    /// C tries the offset at each result until one repeats. Of a repeated hour
    /// that gives the first west of Greenwich and the second east of it, and a
    /// time in a gap lands after the gap.
    ///
    /// # Errors
    /// The result is out of range, or the offsets never settle.
    pub fn to_utc(&self, local: i64) -> Result<Resolved, CmdError> {
        const TRIES: usize = 8;
        let mut tried = Vec::with_capacity(2);
        let mut utc = local;
        loop {
            let offset = self.offset_at(utc);
            utc = local.checked_sub(offset).ok_or_else(super::overflow)?;
            if tried.contains(&offset) {
                return Ok(Resolved {
                    utc,
                    in_gap: self.offset_at(utc) != offset,
                });
            }
            if tried.len() == TRIES {
                return Err(malformed());
            }
            tried.push(offset);
        }
    }
}

/// What a script sees in `env`, unless that is empty.
fn environment<O, V>(ops: &mut O, variable: &str) -> Option<String>
where
    O: ValueOps<Value = V> + VarStore<Value = V>,
{
    let value = ops.get_elem(GLOBAL_FRAME, "::env", variable)?;
    let value = ops.as_str(&value).to_string();
    (!value.is_empty()).then_some(value)
}

/// C's `TclClockLookupLastTransition`, whose binary search also settles for
/// some row where the rows are not in order.
fn row_at(rows: &[Row], secs: i64) -> &Row {
    let (mut low, mut high) = (0, rows.len() - 1);
    while low < high {
        let middle = (low + high).div_ceil(2);
        if secs >= rows[middle].from {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    &rows[low]
}

/// The rows that a script put into `TZData`.
fn table<O, V>(ops: &mut O, data: &V) -> Result<Vec<Row>, CmdError>
where
    O: ValueOps<Value = V>,
{
    let mut rows = Vec::new();
    for row in ops.list_elements(data)? {
        let cells = ops.list_elements(&row)?;
        let [from, offset, _summer, name, ..] = cells.as_slice() else {
            return Err(malformed());
        };
        rows.push(Row {
            from: ops.as_int(from)?,
            offset: i32::try_from(ops.as_int(offset)?)
                .map_err(|_| super::overflow())?
                .into(),
            name: (&*ops.as_str(name)).into(),
        });
    }
    if rows.is_empty() {
        return Err(malformed());
    }
    Ok(rows)
}

/// `secs` as a jiff timestamp, clamped into jiff's range.
fn timestamp(secs: i64) -> Timestamp {
    let secs = secs.clamp(Timestamp::MIN.as_second(), Timestamp::MAX.as_second());
    Timestamp::from_second(secs).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// Whether the database made `name` from an offset of whole hours, which Tcl's
/// own files write with minutes. They keep `-00` and the few names that the
/// source of the database spells out.
fn is_hours(zone: &TimeZone, name: &str) -> bool {
    let spelled_out = matches!(
        zone.iana_name(),
        Some("Antarctica/Troll" | "Europe/Moscow" | "W-SU")
    );
    name.len() == 3 && name.starts_with(['+', '-']) && name != "-00" && !spelled_out
}

/// Whether a name could lead out of the directory of zone files: it is
/// absolute, has a drive, or a part that begins with `..`.
fn escapes(name: &str, release: TclVersion) -> bool {
    let letters = name.bytes().take_while(u8::is_ascii_alphabetic).count();
    name.starts_with(['/', '\\'])
        // Tcl 9 has no `~` paths.
        || (release == TclVersion::V8_6 && name.starts_with('~'))
        || (letters > 0 && name[letters..].starts_with(':'))
        || name.split(['/', '\\']).any(|part| part.starts_with(".."))
}

/// `clock.tcl`'s `LegacyTimeZone`.
fn legacy(name: &str) -> Option<&'static str> {
    Some(match name {
        "idlw" | "y" => "-1200",
        "nt" | "x" => "-1100",
        "hst" | "cat" | "ahst" | "w" => "-1000",
        "yst" | "akst" | "hdt" | "v" => "-0900",
        "pst" | "ydt" | "akdt" | "u" => "-0800",
        "mst" | "pdt" | "t" => "-0700",
        "cst" | "mdt" | "s" => "-0600",
        "est" | "cdt" | "r" => "-0500",
        "ast" | "edt" | "q" => "-0400",
        "nft" | "nst" => "-0330",
        "adt" | "p" => "-0300",
        "ndt" => "-0230",
        "at" | "o" => "-0200",
        "wat" | "n" => "-0100",
        "gmt" | "ut" | "utc" | "wet" | "z" => "+0000",
        "bst" | "cet" | "met" | "mewt" | "swt" | "fwt" | "a" => "+0100",
        "cest" | "mest" | "sst" | "fst" | "eet" | "b" => "+0200",
        "eest" | "bt" | "c" => "+0300",
        "it" => "+0330",
        "zp4" | "d" => "+0400",
        "zp5" | "e" => "+0500",
        "ist" => "+0530",
        "zp6" | "f" => "+0600",
        "wast" | "g" => "+0700",
        "jt" => "+0730",
        "wadt" | "cct" | "h" => "+0800",
        "jst" | "kst" | "i" => "+0900",
        "cast" => "+0930",
        "jdt" | "kdt" | "east" | "gst" | "k" => "+1000",
        "cadt" | "eadt" => "+1030",
        "l" => "+1100",
        "nzt" | "nzst" | "idle" | "m" => "+1200",
        "nzdt" => "+1300",
        _ => return None,
    })
}

/// `±HH[[:]MM[[:]SS]]` at the start of `spec` (Tcl's regexp is anchored only
/// at the start), as seconds east of UTC.
fn fixed_offset(spec: &str) -> Option<i64> {
    let bytes = spec.as_bytes();
    let sign = match bytes.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let two = |at: usize| -> Option<i64> {
        let pair = bytes.get(at..at + 2)?;
        pair.iter()
            .all(u8::is_ascii_digit)
            .then(|| i64::from(pair[0] - b'0') * 10 + i64::from(pair[1] - b'0'))
    };
    // An optional `:` then two digits, returning the value and the next index.
    let field = |at: usize| {
        let start = if bytes.get(at) == Some(&b':') {
            at + 1
        } else {
            at
        };
        two(start).map(|value| (value, start + 2))
    };
    let hours = two(1)?;
    let (minutes, seconds) = match field(3) {
        Some((minutes, next)) => (minutes, field(next).map_or(0, |(seconds, _)| seconds)),
        None => (0, 0),
    };
    Some(sign * ((hours * 60 + minutes) * 60 + seconds))
}

/// An error with the code `CLOCK badTimeZone <spec>`.
fn bad_zone(spec: &str, message: String) -> CmdError {
    CmdError::with_error_code(
        message,
        tcl_syntax::list::join_list(["CLOCK", "badTimeZone", spec]),
    )
}

fn malformed() -> CmdError {
    CmdError::with_error_code("malformed time zone data", "CLOCK malformedTimeZoneData")
}

/// `+HHMM`, or `+HHMMSS` when the offset has seconds (`%z`, Tcl's
/// `FormatNumericTimeZone`).
pub(super) fn format_offset(offset: i64) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let a = offset.unsigned_abs();
    let (h, m, s) = (a / 3600, (a % 3600) / 60, a % 60);
    if s == 0 {
        format!("{sign}{h:02}{m:02}")
    } else {
        format!("{sign}{h:02}{m:02}{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use jiff::tz::Offset;

    use tcl_platform::Clock;

    use super::*;

    const V9: TclVersion = TclVersion::V9_0;

    struct Host(TimeZone);

    impl Clock for Host {
        fn now_secs(&self) -> i64 {
            0
        }
        fn now_millis(&self) -> i128 {
            0
        }
        fn local_time_zone(&self) -> TimeZone {
            self.0.clone()
        }
    }

    fn utc_host() -> Host {
        Host(TimeZone::UTC)
    }

    fn reading(spec: &str, secs: i64) -> (i64, String) {
        let r = Zone::named(spec, &Zoneinfo::of(&utc_host()), V9)
            .unwrap()
            .at(secs);
        (r.offset, r.abbreviation)
    }

    #[test]
    fn fixed_offsets_keep_their_spelling() {
        assert_eq!(fixed_offset("+01"), Some(3600));
        assert_eq!(fixed_offset("-0130"), Some(-5400));
        assert_eq!(fixed_offset("+013015"), Some(5415));
        assert_eq!(fixed_offset("+05:30"), Some(19_800));
        assert_eq!(fixed_offset("EST"), None);
        assert_eq!(reading("+0530", 0), (19_800, "+0530".into()));
        assert_eq!(reading("+013015", 0), (5415, "+013015".into()));
    }

    /// tclsh 8.6.18 / 9.0.4 at 1700000000 and 1690000000.
    #[test]
    fn named_and_posix_zones_match_tclsh() {
        assert_eq!(
            reading(":America/New_York", 1_700_000_000),
            (-18_000, "EST".into())
        );
        assert_eq!(reading("America/Chicago", 0), (-21_600, "CST".into()));
        assert_eq!(reading(":Europe/Dublin", 0), (3600, "IST".into()));
        assert_eq!(reading(":UTC", 0), (0, "UTC".into()));
        assert_eq!(reading("EST5EDT", 1_700_000_000), (-18_000, "EST".into()));
        assert_eq!(reading("EST5EDT", 1_690_000_000), (-14_400, "EDT".into()));
        assert_eq!(reading("<+03>-3", 0), (10_800, "+03".into()));
        assert_eq!(
            reading(":America/New_York", -20_000_000_000),
            (-17_762, "LMT".into())
        );
        assert_eq!(format_offset(-17_762), "-045602");
    }

    /// tclsh 8.6.18 / 9.0.4 at 1142424000 (2006-03-15, after the US switch,
    /// before the EU one) and 1153137600 (2006-07-17).
    #[test]
    fn posix_zones_without_rules_take_tcls_defaults() {
        assert_eq!(reading("EST5EDT", 1_142_424_000), (-14_400, "EDT".into()));
        assert_eq!(reading("FOO5BAR", 1_142_424_000), (-14_400, "BAR".into()));
        assert_eq!(reading("CET-1CEST", 1_142_424_000), (3600, "CET".into()));
        assert_eq!(reading("CET-1CEST", 1_153_137_600), (7200, "CEST".into()));
        assert_eq!(reading("EST5", 1_142_424_000), (-18_000, "EST".into()));
    }

    #[test]
    fn posix_julian_and_signed_transition_times_match_tcl905() {
        assert_eq!(
            reading("EST5EDT,J59,J300", 1_961_564_399),
            (-18_000, "EST".into())
        );
        assert_eq!(
            reading("EST5EDT,J59,J300", 1_961_564_400),
            (-14_400, "EDT".into())
        );
        assert_eq!(
            reading("EST5EDT,J60,J300", 1_961_737_199),
            (-18_000, "EST".into())
        );
        assert_eq!(
            reading("EST5EDT,J60,J300", 1_961_737_200),
            (-14_400, "EDT".into())
        );
        assert_eq!(
            reading("IRST-3:30IRDT,J79/24,J263/24", 1_909_742_400),
            (16_200, "IRDT".into())
        );
        let signed = "FOO0BAR,J60/-0:30,J300/+100:30";
        assert_eq!(reading(signed, 1_961_710_199), (0, "FOO".into()));
        assert_eq!(reading(signed, 1_961_710_200), (3600, "BAR".into()));
    }

    #[test]
    fn zoneinfo_accepts_64_bit_tzif3_and_tzif4_footers() {
        for &version in b"34" {
            // Both blocks contain one EST type and no explicit transitions.
            // The 64-bit block is followed by a POSIX rule with a signed hour.
            let mut bytes = Vec::new();
            for _ in 0..2 {
                bytes.extend_from_slice(b"TZif");
                bytes.push(version);
                bytes.extend_from_slice(&[0; 15]);
                for count in [0i32, 0, 0, 0, 1, 4] {
                    bytes.extend_from_slice(&count.to_be_bytes());
                }
                bytes.extend_from_slice(&(-18_000i32).to_be_bytes());
                bytes.extend_from_slice(b"\0\0EST\0");
            }
            bytes.extend_from_slice(b"\nFOO0BAR,J60/-0:30,J300/+100:30\n");
            let zone = Zone::new(Source::Database(
                TimeZone::tzif("Test/SignedHours", &bytes).unwrap(),
            ));
            let before = zone.at(1_961_710_199);
            let after = zone.at(1_961_710_200);
            assert_eq!((before.offset, before.abbreviation.as_str()), (0, "FOO"));
            assert_eq!((after.offset, after.abbreviation.as_str()), (3600, "BAR"));
        }
    }

    #[test]
    fn unknown_zones_name_the_colon_spelling() {
        for spec in ["Foo/Bar", ":Foo/Bar"] {
            let err = Zone::named(spec, &Zoneinfo::of(&utc_host()), V9).unwrap_err();
            assert_eq!(err.message(), "time zone \":Foo/Bar\" not found");
            assert_eq!(err.error_code(), Some("CLOCK badTimeZone :Foo/Bar"));
        }
    }

    #[test]
    fn localtime_and_gmt_labels() {
        let paris = Host(TimeZone::get("Europe/Paris").unwrap());
        let local = Zone {
            source: Source::Host(paris.local_time_zone()),
            unnamed: true,
        };
        let local = local.at(0);
        assert_eq!((local.offset, local.abbreviation.as_str()), (3600, "+0100"));
        let gmt = Zone::gmt().at(0);
        assert_eq!((gmt.offset, gmt.abbreviation.as_str()), (0, "GMT"));
    }

    #[test]
    fn named_zones_respect_the_host_provider() {
        struct NamedHost;

        impl Clock for NamedHost {
            fn now_secs(&self) -> i64 {
                0
            }

            fn now_millis(&self) -> i128 {
                0
            }

            fn time_zone(&self, name: &str) -> Option<TimeZone> {
                (name == "America/Inuvik")
                    .then(|| TimeZone::fixed(Offset::from_seconds(-25_200).unwrap()))
            }
        }

        let zone = Zone::named(":America/Inuvik", &Zoneinfo::of(&NamedHost), V9).unwrap();
        assert_eq!(zone.offset_at(1_793_523_599), -25_200);
    }

    /// tclsh 8.6.18: 2023-03-12 02:30 New York → 03:30 EDT; 2023-11-05 01:30
    /// → the first (EDT) 01:30; 2023-10-29 02:30 Paris → the second (CET).
    #[test]
    fn gaps_land_after_and_folds_settle_as_in_c() {
        let ny = Zone::named(":America/New_York", &Zoneinfo::of(&utc_host()), V9).unwrap();
        let gap = ny.to_utc(1_678_588_200).unwrap();
        assert_eq!((gap.utc, gap.in_gap), (1_678_606_200, true));
        let fold = ny.to_utc(1_699_147_800).unwrap();
        assert_eq!((fold.utc, fold.in_gap), (1_699_162_200, false));
        let paris = Zone::named(":Europe/Paris", &Zoneinfo::of(&utc_host()), V9).unwrap();
        assert_eq!(paris.to_utc(1_698_546_600).unwrap().utc, 1_698_543_000);
        assert_eq!(
            ny.to_utc(i64::MAX).unwrap_err().message(),
            "integer value too large to represent"
        );
    }

    fn refused(spec: &str, release: TclVersion) -> (String, Option<String>) {
        Zone::named(spec, &Zoneinfo::of(&utc_host()), release)
            .expect_err(spec)
            .into_parts()
    }

    /// tclsh 8.5.19, 8.6.19 and 9.0.5: clock format 0 -timezone <spec>
    #[test]
    fn refusals_read_as_each_release_writes_them() {
        use TclVersion::{V8_5, V8_6};
        assert_eq!(
            refused("bogus", V8_5),
            ("time zone bogus not found".to_owned(), None)
        );
        assert_eq!(
            refused("../x", V8_6),
            (
                "time zone \":../x\" not valid".to_owned(),
                Some("CLOCK badTimeZone :../x".to_owned())
            )
        );
        assert_eq!(
            refused("EST5EDT,J60,J300", V8_5),
            ("missing value to go with key".to_owned(), None)
        );
        for (spec, release, end) in [
            ("~x", V8_5, "not found"),
            ("~x", V8_6, "not valid"),
            (":~x", V9, "not found"),
            ("a/~x", V8_6, "not found"),
        ] {
            assert!(refused(spec, release).0.ends_with(end), "{spec}");
        }
        for spec in ["/etc/localtime", ":C:/x", "a/../b"] {
            assert!(refused(spec, V9).0.ends_with("not valid"), "{spec}");
        }
        for spec in ["europe/paris", "pst"] {
            assert!(refused(spec, V8_6).0.ends_with("not found"), "{spec}");
        }
    }

    #[test]
    fn old_names_are_offsets_in_tcl_9() {
        assert_eq!(reading("pst", 0), (-28_800, "-0800".into()));
        assert_eq!(reading("IST", 0), (19_800, "+0530".into()));
        assert_eq!(reading("Z", 0), (0, "+0000".into()));
        assert_eq!(reading("+99:99:99", 0), (362_439, "+99:99:99".into()));
        assert_eq!(format_offset(362_439), "+1004039");
    }

    /// tclsh 8.6.18 and 9.0.5: clock format 0 -format %Z -timezone
    /// `:America/Sao_Paulo`
    #[test]
    fn nameless_offsets_of_the_database_are_written_with_minutes() {
        assert_eq!(reading(":America/Sao_Paulo", 0), (-10_800, "-0300".into()));
        assert_eq!(
            reading(":Asia/Kathmandu", 1_000_000_000),
            (20_700, "+0545".into())
        );
    }

    /// tclsh 8.6.18, 9.0.5 and 9.1.0: clock format <seconds> -format %Z
    /// -timezone <zone>
    #[test]
    fn names_that_the_database_spells_out_are_kept() {
        for (zone, secs, offset, name) in [
            (":Factory", 0, 0, "-00"),
            (":America/Inuvik", -2_000_000_000, 0, "-00"),
            (":Antarctica/Troll", 1_700_000_000, 0, "+00"),
            (":Antarctica/Troll", 1_720_000_000, 7200, "+02"),
            (":Europe/Moscow", -1_539_493_200, 18_000, "+05"),
            (":W-SU", -1_539_493_200, 18_000, "+05"),
        ] {
            assert_eq!(reading(zone, secs), (offset, name.into()), "{zone}");
        }
    }

    /// tclsh 9.0.5: clock format 5000000000 -timezone :Europe/Paris is in CET.
    #[test]
    fn named_zones_keep_their_last_offset_after_2099() {
        assert_eq!(
            reading(":Europe/Paris", 4_088_000_000),
            (7200, "CEST".into())
        );
        assert_eq!(
            reading(":Europe/Paris", 5_000_000_000),
            (3600, "CET".into())
        );
    }

    /// tclsh 8.4.20 with `TZ` set to the string: clock format <seconds>
    /// -format %Z
    #[test]
    fn rules_of_the_c_library_start_in_1970_and_never_end() {
        let zone = TimeZone::posix("EST5EDT,M4.1.0,M10.5.0").expect("a valid string");
        let zone = Zone::new(Source::HostRules(zone));
        for (secs, name) in [
            (-1_000_000_000, "EST"),
            (1_000_000_000, "EDT"),
            (5_000_000_000, "EDT"),
            (154_461_042_651, "EDT"),
            (30_000_000_000_000, "EST"),
            (30_000_010_000_000, "EDT"),
        ] {
            assert_eq!(zone.at(secs).abbreviation, name, "{secs}");
        }
    }

    #[test]
    fn offsets_that_never_settle_are_malformed_data() {
        // Each row sends the search on to the one before it.
        let rows = (0..10_i64).map(|step| Row {
            from: if step == 0 { i64::MIN } else { step * 100 },
            offset: 1000 - step * 100,
            name: "X".into(),
        });
        let zone = Zone::new(Source::Table(rows.collect()));
        assert_eq!(
            zone.to_utc(950).unwrap_err().message(),
            "malformed time zone data"
        );
    }
}
