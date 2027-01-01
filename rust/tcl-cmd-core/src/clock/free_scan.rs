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

//! Free-form `clock scan` before Tcl 9: `FreeScan` of `clock.tcl` in 8.5 and
//! 8.6, `TclGetDate` in 8.4.

mod grammar;
mod tcl84;

use tcl_dialect::TclVersion;

use super::calendar::Calendar;
use super::conversion::{Instant, ROMAN_CHANGE, julian_day};
use super::native::grammar::{Token, military_zone, zone};
use super::native::low_word;
use super::zone::{Zone, format_offset};
use super::zoneinfo::Zoneinfo;
use super::{ClockOp, Unit, is_old_count, overflow};
use crate::error::CmdError;
use grammar::{Items, ZoneItem};

pub(super) use tcl84::scan as scan_84;

/// The Julian Day on which `FreeScan` changes to the Gregorian calendar, whatever the locale.
const CHANGEOVER: i64 = 2_361_222;

/// The offset of the zone that `%Z` reads, in seconds east of Greenwich.
pub(super) fn offset(word: &str, release: TclVersion) -> Option<i64> {
    let token = zone(word, release).or_else(|| match word.as_bytes() {
        [letter] => military_zone(*letter, release),
        _ => None,
    })?;
    match token {
        Token::Zone(west) => Some(-west * 60),
        Token::SummerZone(west) => Some(-west * 60 + 3600),
        _ => None,
    }
}

/// `FreeScan` of 8.5 and 8.6.
///
/// # Errors
/// The string can't be read, or its offset or count of seconds is one that
/// `clock.tcl` refuses.
pub(super) fn scan(
    input: &str,
    base: i64,
    zone: &Zone,
    zones: &Zoneinfo<'_>,
    release: TclVersion,
) -> Result<i64, CmdError> {
    let local = base
        .checked_add(zone.offset_at(base))
        .ok_or_else(overflow)?;
    let base = Instant::at(local, CHANGEOVER);
    let items = Items::new(base.year, base.month, base.day);
    let items = grammar::parse(input, items, release)?;

    let (julian, month) = if items.has_date() {
        let year = match low_word(items.year) {
            year @ 39..100 => year + 1900,
            year if year < 100 => year + 2000,
            year => year,
        };
        let month = low_word(items.month);
        let day = low_word(items.day);
        let julian = low_word(julian_day(year, month, day, CHANGEOVER));
        (julian, month)
    } else {
        (base.julian_day, base.month)
    };
    let relative = [items.months, items.days].map(low_word);
    let second_of_day = if items.has_time() {
        // A time that 8.5 refuses is the second before midnight there.
        low_word(items.second_of_day(release).unwrap_or(-1))
    } else if items.has_date()
        || items.has_weekday()
        || items.has_ordinal_month()
        || relative != [0, 0]
    {
        0
    } else {
        base.second_of_day
    };
    let named = match items.zone {
        Some(ZoneItem { west, summer }) => {
            let offset = -60 * low_word(west) + 3600 * i64::from(summer);
            Some(Zone::named(&format_offset(offset), zones, release)?)
        }
        None => None,
    };
    let calendar = Calendar {
        zone: named.as_ref().unwrap_or(zone),
        changeover: CHANGEOVER,
    };
    // `FreeScan` calls `clock add`, which has another day.
    let steps = Calendar {
        changeover: ROMAN_CHANGE,
        ..calendar
    };

    let mut seconds = calendar.instant(julian, second_of_day)?;
    if items.has_relative() {
        let [months, days] = relative;
        seconds = steps.add(seconds, months, Unit::Months)?;
        seconds = steps.add(seconds, days, Unit::Days)?;
        let more = if release == TclVersion::V8_5 {
            low_word(items.seconds)
        } else {
            items.seconds
        };
        if !is_old_count(more) {
            return Err(ClockOp::Add.rejection(release, &more.to_string()));
        }
        seconds = steps.add(seconds, more, Unit::Seconds)?;
    }
    if items.has_weekday() {
        let today = calendar.at(seconds)?.julian_day;
        let ordinal = low_word(items.day_ordinal);
        // The Julian Day 0 was a Monday.
        let ahead = (items.weekday - 1 - today).rem_euclid(7);
        let weeks = ordinal - i64::from(ordinal > 0);
        seconds = calendar.instant(today + ahead + 7 * weeks, second_of_day)?;
    }
    if items.has_ordinal_month() {
        let target = low_word(items.month);
        let ordinal = low_word(items.month_ordinal);
        let (years, months) = if ordinal > 0 {
            let months = target - month;
            (ordinal - 1, if months <= 0 { months + 12 } else { months })
        } else {
            let months = month - target;
            (ordinal + 1, if months >= 0 { months - 12 } else { months })
        };
        seconds = steps.add(seconds, years, Unit::Years)?;
        seconds = steps.add(seconds, months, Unit::Months)?;
    }
    Ok(seconds)
}

#[cfg(test)]
mod tests {
    use tcl_dialect::TclVersion::{V8_4, V8_5, V8_6};

    use super::*;

    struct Host;

    impl tcl_platform::Clock for Host {
        fn now_secs(&self) -> i64 {
            0
        }

        fn now_millis(&self) -> i128 {
            0
        }
    }

    const BASE: i64 = 1_000_000_000;

    fn scanned(input: &str, release: TclVersion) -> Result<i64, CmdError> {
        let zone = Zone::gmt();
        if release == V8_4 {
            scan_84(input, BASE, &zone, true)
        } else {
            scan(input, BASE, &zone, &Zoneinfo::of(&Host), release)
        }
    }

    /// tclsh 8.6.18, 8.5.19 and 8.4.20: `clock scan <input> -base 1000000000
    /// -gmt 1`, where `None` is an error.
    #[test]
    fn strings_read_as_each_release_reads_them() {
        for (input, v86, v85, v84) in [
            ("", Some(BASE), Some(BASE), Some(999_993_600)),
            ("3692", Some(1_000_128_720), Some(999_993_599), None),
            ("june 8573", Some(1_731_974_400), Some(1_731_974_400), None),
            ("1 jan 39", Some(-978_307_200), Some(-978_307_200), None),
            (
                "2000-01-01T12:30:40",
                Some(946_729_840),
                Some(946_755_040),
                Some(946_704_640),
            ),
            ("2000-01-01 gmt", None, Some(946_684_800), Some(946_684_800)),
            ("20000101mst12:30:40", None, Some(946_729_840), None),
            (
                "next 3 march",
                Some(1_078_790_400),
                Some(1_078_790_400),
                Some(1_078_099_200),
            ),
            (
                "1 year 2 days ago 3 hours",
                Some(968_295_600),
                Some(968_295_600),
                Some(968_302_000),
            ),
            ("+5", Some(999_999_700), None, None),
            (
                "17 nst",
                Some(1_000_065_600),
                Some(1_000_067_400),
                Some(1_000_067_400),
            ),
            ("17 s", Some(1_000_076_400), Some(1_000_076_400), None),
            ("last", Some(999_990_000), Some(999_993_599), None),
        ] {
            for (release, expected) in [(V8_6, v86), (V8_5, v85), (V8_4, v84)] {
                assert_eq!(
                    scanned(input, release).ok(),
                    expected,
                    "{input} {release:?}"
                );
            }
        }
    }

    /// tclsh 8.6.18, which gives no error code.
    #[test]
    fn refusals_name_the_characters_or_the_repeated_item() {
        for (input, reason) in [
            ("-5071084 second", "syntax error (characters 1-7)"),
            ("12 this week", "syntax error (characters 2-6)"),
            ("noon", "syntax error (characters 0-3)"),
            ("10:00 11:00", "more than one time of day in string"),
            ("est gmt", "more than one time zone in string"),
            ("mon tue", "more than one weekday in string"),
            (
                "next may next june",
                "more than one ordinal month in string",
            ),
            ("20000101 a 123040", ""),
        ] {
            let error = scanned(input, V8_6).expect_err(input);
            let message = format!("unable to convert date-time string \"{input}\": {reason}");
            assert_eq!(error.into_parts(), (message, None));
        }
    }

    /// tclsh 8.6.18 and 8.5.19, which keeps 32 bits of the seconds.
    #[test]
    fn seconds_past_32_bits_are_an_option_of_clock_add_in_86() {
        let input = "99999 hours 99999 hours 99999 hours 99999 hours \
                     99999 hours 99999 hours 99999 hours 99999 hours \
                     99999 hours 99999 hours 99999 hours 99999 hours";
        let error = scanned(input, V8_6).expect_err("past 32 bits");
        assert_eq!(
            error.message(),
            "bad option \"4319956800\", must be -gmt, -locale or -timezone"
        );
        assert_eq!(scanned(input, V8_5).ok(), Some(1_024_989_504));
    }
}
