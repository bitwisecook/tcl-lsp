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

//! `clock`'s time zones over jiff: `-gmt`, `-timezone` and the host's local
//! zone resolve to a [`Zone`], which answers the UTC offset and abbreviation at
//! an instant and maps local seconds back to UTC.
//!
//! The calendar stays in `clock.rs`: Tcl's range is wider than jiff's and it
//! switches to the Julian calendar before the Gregorian changeover. Only the
//! zone rules come from jiff. An instant outside jiff's range takes the offset
//! at the nearest representable instant.

use jiff::Timestamp;
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};
use tcl_platform::Clock;

use crate::error::CmdError;

/// How `%Z` names the zone.
#[derive(Debug, Clone)]
enum Label {
    /// The zone's own abbreviation (`EST`, `CET`, `<+03>`).
    Abbreviation,
    /// A database zone's abbreviation, where Tcl's data spells a numeric one
    /// (`+03`) as the whole offset (`+0300`).
    Named,
    /// A fixed string: `GMT` for `-gmt 1`, the spelling of a numeric `-timezone`.
    Literal(String),
    /// The numeric offset, as `:localtime` renders.
    Numeric,
    /// The zone's abbreviation, with the padded short POSIX names jiff
    /// needed spelled back as Tcl wrote them.
    Renamed(Vec<(String, String)>),
}

/// A resolved `clock` time zone.
#[derive(Debug, Clone)]
pub(super) struct Zone {
    tz: TimeZone,
    label: Label,
}

/// The zone's reading at one instant.
pub(super) struct Reading {
    /// Seconds east of UTC.
    pub offset: i32,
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
    /// `-gmt 1`.
    pub fn gmt() -> Self {
        Self {
            tz: TimeZone::UTC,
            label: Label::Literal("GMT".into()),
        }
    }

    /// The host's local zone (no `-gmt`, no `-timezone`).
    pub fn local(clock: &dyn Clock) -> Self {
        Self {
            tz: clock.local_time_zone(),
            label: Label::Abbreviation,
        }
    }

    /// The zone for this call's options: `-gmt` wins, then `-timezone`, then
    /// the host's local zone.
    pub fn for_call(
        gmt: bool,
        timezone: Option<&str>,
        clock: &dyn Clock,
    ) -> Result<Self, CmdError> {
        if gmt {
            return Ok(Self::gmt());
        }
        match timezone {
            None | Some("") => Ok(Self::local(clock)),
            Some(spec) => Self::parse(spec, clock),
        }
    }

    /// C Tcl's `SetupTimeZone`: `:localtime`, a fixed `±HH[[:]MM[[:]SS]]`
    /// offset, `:Name` from the zone database, a POSIX TZ string (with Tcl's
    /// default DST rules when it names a DST zone but gives none), then a bare
    /// `Name` from the database.
    pub fn parse(spec: &str, clock: &dyn Clock) -> Result<Self, CmdError> {
        if spec == ":localtime" {
            return Ok(Self {
                tz: clock.local_time_zone(),
                label: Label::Numeric,
            });
        }
        if let Some(seconds) = fixed_offset(spec) {
            let offset = Offset::from_seconds(seconds).map_err(|_| not_found(spec))?;
            return Ok(Self {
                tz: TimeZone::fixed(offset),
                label: Label::Literal(spec.to_string()),
            });
        }
        let named = |name: &str| {
            clock.time_zone(name).map(|tz| Self {
                tz,
                label: Label::Named,
            })
        };
        if let Some(name) = spec.strip_prefix(':') {
            return named(name).ok_or_else(|| not_found(spec));
        }
        let (posix_spec, renamed) = pad_short_names(&count_days_from_zero(spec));
        let posix = TimeZone::posix(&posix_spec).or_else(|error| {
            with_default_rules(&posix_spec)
                .ok_or(error)
                .and_then(|full| TimeZone::posix(&full))
        });
        if let Ok(tz) = posix {
            let label = if renamed.is_empty() {
                Label::Abbreviation
            } else {
                Label::Renamed(renamed)
            };
            return Ok(Self { tz, label });
        }
        if let Some(zone) = named(spec) {
            return Ok(zone);
        }
        // Tcl 9's `SetupTimeZone` then tries its RFC 822 names, as the
        // fixed offset each stands for.
        let lower = spec.to_ascii_lowercase();
        LEGACY_ZONES
            .iter()
            .find(|(name, _)| *name == lower)
            .and_then(|(_, offset)| Self::parse(offset, clock).ok())
            .ok_or_else(|| not_found(&format!(":{spec}")))
    }

    /// The offset and abbreviation in force at UTC second `secs`.
    pub fn at(&self, secs: i64) -> Reading {
        let info = self.tz.to_offset_info(timestamp(secs));
        let offset = info.offset().seconds();
        let abbreviation = match &self.label {
            Label::Abbreviation => info.abbreviation().to_string(),
            Label::Named => match info.abbreviation() {
                // `-00` marks a time before the place had a clock.
                name if name.starts_with(['+', '-']) && name != "-00" => format_offset(offset),
                name => name.to_string(),
            },
            Label::Literal(text) => text.clone(),
            Label::Numeric => format_offset(offset),
            Label::Renamed(names) => {
                let abbreviation = info.abbreviation();
                names
                    .iter()
                    .find(|(padded, _)| padded == abbreviation)
                    .map_or_else(|| abbreviation.to_string(), |(_, name)| name.clone())
            }
        };
        Reading {
            offset,
            abbreviation,
        }
    }

    /// The offset in force at UTC second `secs`.
    pub fn offset_at(&self, secs: i64) -> i32 {
        self.tz.to_offset_info(timestamp(secs)).offset().seconds()
    }

    /// Whether daylight saving time is in force at UTC second `secs`
    /// (`tm_isdst`).
    pub fn is_dst(&self, secs: i64) -> bool {
        self.tz.to_offset_info(timestamp(secs)).dst().is_dst()
    }

    /// Map local seconds (UTC seconds shifted by the zone offset) back to UTC.
    /// A repeated local time takes its earlier instant; one in a gap takes the
    /// offset before the gap, landing after it — as Tcl does.
    pub fn to_utc(&self, local: i64) -> Result<Resolved, CmdError> {
        let ts = Timestamp::from_second(local);
        let (offset, in_gap) = match ts {
            Ok(ts) => match self
                .tz
                .to_ambiguous_timestamp(Offset::UTC.to_datetime(ts))
                .offset()
            {
                AmbiguousOffset::Unambiguous { offset } => (offset.seconds(), false),
                AmbiguousOffset::Gap { before, .. } => (before.seconds(), true),
                AmbiguousOffset::Fold { before, .. } => (before.seconds(), false),
            },
            Err(_) => (self.offset_at(local), false),
        };
        let utc = local
            .checked_sub(i64::from(offset))
            .ok_or_else(super::overflow)?;
        Ok(Resolved { utc, in_gap })
    }
}

/// `secs` as a jiff timestamp, clamped into jiff's range.
fn timestamp(secs: i64) -> Timestamp {
    let secs = secs.clamp(Timestamp::MIN.as_second(), Timestamp::MAX.as_second());
    Timestamp::from_second(secs).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// `spec` with C Tcl's default DST rules appended (`ProcessPosixTimeZone`),
/// when it is a POSIX TZ string naming a DST zone but no transition rules:
/// `clock.tcl`'s `LegacyTimeZone`.
const LEGACY_ZONES: &[(&str, &str)] = &[
    ("gmt", "+0000"),
    ("ut", "+0000"),
    ("utc", "+0000"),
    ("bst", "+0100"),
    ("wet", "+0000"),
    ("wat", "-0100"),
    ("at", "-0200"),
    ("nft", "-0330"),
    ("nst", "-0330"),
    ("ndt", "-0230"),
    ("ast", "-0400"),
    ("adt", "-0300"),
    ("est", "-0500"),
    ("edt", "-0400"),
    ("cst", "-0600"),
    ("cdt", "-0500"),
    ("mst", "-0700"),
    ("mdt", "-0600"),
    ("pst", "-0800"),
    ("pdt", "-0700"),
    ("yst", "-0900"),
    ("ydt", "-0800"),
    ("akst", "-0900"),
    ("akdt", "-0800"),
    ("hst", "-1000"),
    ("hdt", "-0900"),
    ("cat", "-1000"),
    ("ahst", "-1000"),
    ("nt", "-1100"),
    ("idlw", "-1200"),
    ("cet", "+0100"),
    ("cest", "+0200"),
    ("met", "+0100"),
    ("mewt", "+0100"),
    ("mest", "+0200"),
    ("swt", "+0100"),
    ("sst", "+0200"),
    ("fwt", "+0100"),
    ("fst", "+0200"),
    ("eet", "+0200"),
    ("eest", "+0300"),
    ("bt", "+0300"),
    ("it", "+0330"),
    ("zp4", "+0400"),
    ("zp5", "+0500"),
    ("ist", "+0530"),
    ("zp6", "+0600"),
    ("wast", "+0700"),
    ("wadt", "+0800"),
    ("jt", "+0730"),
    ("cct", "+0800"),
    ("jst", "+0900"),
    ("kst", "+0900"),
    ("cast", "+0930"),
    ("jdt", "+1000"),
    ("kdt", "+1000"),
    ("cadt", "+1030"),
    ("east", "+1000"),
    ("eadt", "+1030"),
    ("gst", "+1000"),
    ("nzt", "+1200"),
    ("nzst", "+1200"),
    ("nzdt", "+1300"),
    ("idle", "+1200"),
    ("a", "+0100"),
    ("b", "+0200"),
    ("c", "+0300"),
    ("d", "+0400"),
    ("e", "+0500"),
    ("f", "+0600"),
    ("g", "+0700"),
    ("h", "+0800"),
    ("i", "+0900"),
    ("k", "+1000"),
    ("l", "+1100"),
    ("m", "+1200"),
    ("n", "-0100"),
    ("o", "-0200"),
    ("p", "-0300"),
    ("q", "-0400"),
    ("r", "-0500"),
    ("s", "-0600"),
    ("t", "-0700"),
    ("u", "-0800"),
    ("v", "-0900"),
    ("w", "-1000"),
    ("x", "-1100"),
    ("y", "-1200"),
    ("z", "+0000"),
];

/// Tcl takes any run of letters as a POSIX zone name; jiff wants three or
/// more, so a shorter standard or DST name is padded into `<...>` and the
/// pairs map jiff's spelling back.
fn pad_short_names(spec: &str) -> (String, Vec<(String, String)>) {
    let mut out = String::with_capacity(spec.len() + 8);
    let mut renamed = Vec::new();
    let mut rest = spec;
    for name_slot in 0..2 {
        let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        let (name, after) = rest.split_at(letters);
        if (1..3).contains(&letters) {
            let padded = format!("{name}{}", &"00"[..3 - letters]);
            out.push('<');
            out.push_str(&padded);
            out.push('>');
            renamed.push((padded, name.to_owned()));
        } else {
            out.push_str(name);
        }
        rest = after;
        if name_slot == 0 {
            let offset = rest
                .bytes()
                .take_while(|byte| byte.is_ascii_digit() || b"+-:".contains(byte))
                .count();
            if offset == 0 {
                break;
            }
            out.push_str(&rest[..offset]);
            rest = &rest[offset..];
        }
    }
    out.push_str(rest);
    (out, renamed)
}

/// Tcl counts the plain day `n` of a rule from 1, where POSIX counts from 0.
fn count_days_from_zero(spec: &str) -> String {
    let mut parts = spec.split(',');
    let mut out = parts.next().unwrap_or_default().to_string();
    for rule in parts {
        out.push(',');
        let digits = rule.bytes().take_while(u8::is_ascii_digit).count();
        match rule[..digits].parse::<u32>() {
            Ok(day @ 1..) => {
                out.push_str(&(day - 1).to_string());
                out.push_str(&rule[digits..]);
            }
            _ => out.push_str(rule),
        }
    }
    out
}

/// EU rules for a standard offset 0 to 12 hours east of UTC, US rules
/// otherwise. jiff rejects such a string without rules.
fn with_default_rules(spec: &str) -> Option<String> {
    if spec.contains(',') {
        return None;
    }
    let after_std = skip_posix_name(spec)?;
    let (east, after_offset) = match after_std.as_bytes().first()? {
        b'-' => (true, &after_std[1..]),
        b'+' => (false, &after_std[1..]),
        _ => (false, after_std),
    };
    let digits = after_offset.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&digits) {
        return None;
    }
    let hours: i32 = after_offset[..digits].parse().ok()?;
    let rest = after_offset[digits..].trim_start_matches(|c: char| c == ':' || c.is_ascii_digit());
    skip_posix_name(rest)?;
    let east_hours = if east { hours } else { -hours };
    let rules = if (0..=12).contains(&east_hours) {
        let (start, end) = if hours > 2 {
            (2, 3)
        } else {
            (hours + 1, hours + 2)
        };
        format!("M3.5.0/{start},M10.5.0/{end}")
    } else {
        "M3.2.0/2,M11.1.0/2".to_string()
    };
    Some(format!("{spec},{rules}"))
}

/// The text after a POSIX zone name: `<...>` or three or more letters.
fn skip_posix_name(text: &str) -> Option<&str> {
    if let Some(quoted) = text.strip_prefix('<') {
        let end = quoted.find('>')?;
        return Some(&quoted[end + 1..]);
    }
    let letters = text.bytes().take_while(u8::is_ascii_alphabetic).count();
    (letters >= 3).then(|| &text[letters..])
}

/// `±HH[[:]MM[[:]SS]]` at the start of `spec` (Tcl's regexp is anchored only
/// at the start), as seconds east of UTC.
fn fixed_offset(spec: &str) -> Option<i32> {
    let bytes = spec.as_bytes();
    let sign = match bytes.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let two = |at: usize| -> Option<i32> {
        let pair = bytes.get(at..at + 2)?;
        pair.iter()
            .all(u8::is_ascii_digit)
            .then(|| i32::from(pair[0] - b'0') * 10 + i32::from(pair[1] - b'0'))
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

/// `time zone "<spec>" not found` (`CLOCK badTimeZone <spec>`).
fn not_found(spec: &str) -> CmdError {
    CmdError::with_error_code(
        format!("time zone \"{spec}\" not found"),
        tcl_syntax::list::join_list(["CLOCK", "badTimeZone", spec]),
    )
}

/// `+HHMM`, or `+HHMMSS` when the offset has seconds (`%z`, Tcl's
/// `FormatNumericTimeZone`).
pub(super) fn format_offset(offset: i32) -> String {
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
    use super::*;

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

    fn reading(spec: &str, secs: i64) -> (i32, String) {
        let r = Zone::parse(spec, &utc_host()).unwrap().at(secs);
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
        assert_eq!(
            with_default_rules("EST5EDT").as_deref(),
            Some("EST5EDT,M3.2.0/2,M11.1.0/2")
        );
        assert_eq!(
            with_default_rules("CET-1CEST").as_deref(),
            Some("CET-1CEST,M3.5.0/2,M10.5.0/3")
        );
        assert_eq!(with_default_rules("EST5"), None);
        assert_eq!(with_default_rules("EST5EDT,M3.2.0,M11.1.0"), None);
        assert_eq!(reading("EST5EDT", 1_142_424_000), (-14_400, "EDT".into()));
        assert_eq!(reading("FOO5BAR", 1_142_424_000), (-14_400, "BAR".into()));
        assert_eq!(reading("CET-1CEST", 1_142_424_000), (3600, "CET".into()));
        assert_eq!(reading("CET-1CEST", 1_153_137_600), (7200, "CEST".into()));
        assert_eq!(reading("EST5", 1_142_424_000), (-18_000, "EST".into()));
    }

    #[test]
    fn unknown_zones_name_the_colon_spelling() {
        for spec in ["Foo/Bar", ":Foo/Bar"] {
            let err = Zone::parse(spec, &utc_host()).unwrap_err();
            assert_eq!(err.message().unwrap(), "time zone \":Foo/Bar\" not found");
            assert_eq!(
                err.error_code().unwrap(),
                Some("CLOCK badTimeZone :Foo/Bar")
            );
        }
    }

    #[test]
    fn localtime_and_gmt_labels() {
        let paris = Host(TimeZone::get("Europe/Paris").unwrap());
        let local = Zone::parse(":localtime", &paris).unwrap().at(0);
        assert_eq!((local.offset, local.abbreviation.as_str()), (3600, "+0100"));
        let gmt = Zone::for_call(true, None, &paris).unwrap().at(0);
        assert_eq!((gmt.offset, gmt.abbreviation.as_str()), (0, "GMT"));
        let default = Zone::for_call(false, Some(""), &paris).unwrap().at(0);
        assert_eq!(default.abbreviation, "CET");
    }

    /// tclsh 8.6.18: 2023-03-12 02:30 New York → 03:30 EDT; 2023-11-05 01:30
    /// → the first (EDT) 01:30.
    #[test]
    fn gaps_land_after_and_folds_take_the_earlier_instant() {
        let ny = Zone::parse(":America/New_York", &utc_host()).unwrap();
        let gap = ny.to_utc(1_678_588_200).unwrap();
        assert_eq!((gap.utc, gap.in_gap), (1_678_606_200, true));
        let fold = ny.to_utc(1_699_147_800).unwrap();
        assert_eq!((fold.utc, fold.in_gap), (1_699_162_200, false));
        assert_eq!(
            ny.to_utc(i64::MAX).unwrap_err().message().unwrap(),
            "integer value too large to represent"
        );
    }
}
