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

use jiff::tz::TimeZone;
use tcl_dialect::{ClockFreeScan, TclVersion};
use tcl_platform::Clock;
use tcl_syntax::value::{ValueError, ValueOps};

use super::super::{Now, dispatch};

pub(in crate::clock) struct StrOps;

impl ValueOps for StrOps {
    type Value = String;
    fn new_str(&mut self, s: &str) -> String {
        s.to_owned()
    }
    fn new_int(&mut self, n: i64) -> String {
        n.to_string()
    }
    fn new_double(&mut self, f: f64) -> String {
        tcl_syntax::number::format_double(f)
    }
    fn new_bool(&mut self, b: bool) -> String {
        (if b { "1" } else { "0" }).to_owned()
    }
    fn new_list(&mut self, items: Vec<String>) -> String {
        tcl_syntax::list::join_list(&items)
    }
    fn as_bytes(&mut self, v: &String) -> std::rc::Rc<[u8]> {
        std::rc::Rc::from(v.as_bytes())
    }
    fn new_bytes(&mut self, bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }
    fn as_int(&mut self, v: &String) -> Result<i64, ValueError> {
        v.parse().map_err(|_| ValueError::NotInteger(v.clone()))
    }
    fn as_double(&mut self, v: &String) -> Result<f64, ValueError> {
        v.parse().map_err(|_| ValueError::NotDouble(v.clone()))
    }
    fn as_bool(&mut self, v: &String) -> Result<bool, ValueError> {
        match v.parse::<i64>() {
            Ok(n) => Ok(n != 0),
            Err(_) => tcl_syntax::boolean::parse_boolean_word(v)
                .ok_or_else(|| ValueError::NotBoolean(v.clone())),
        }
    }
    fn list_elements(&mut self, v: &String) -> Result<Vec<String>, ValueError> {
        tcl_syntax::list::split_list(v)
            .map(|elements| {
                elements
                    .into_iter()
                    .map(std::borrow::Cow::into_owned)
                    .collect()
            })
            .map_err(|error| ValueError::BadList(error.message().to_owned()))
    }
}

/// A host whose local zone is UTC, as the reference runs (`TZ=UTC`).
pub(in crate::clock) struct UtcHost;

impl Clock for UtcHost {
    fn now_secs(&self) -> i64 {
        1_700_000_000
    }
    fn now_millis(&self) -> i128 {
        1_700_000_000_000
    }
    fn local_time_zone(&self) -> TimeZone {
        TimeZone::UTC
    }
}

type Expected = Result<i64, (&'static str, &'static str)>;

fn scan(version: TclVersion, input: &str, options: &[&str]) -> Expected {
    let grammar = version.release_policy().clock;
    assert!(matches!(
        grammar.free_scan,
        ClockFreeScan::Tcl9 | ClockFreeScan::Tcl905
    ));
    let now = Now {
        secs: 1_700_000_000,
        millis: 1_700_000_000_000,
        micros: 1_700_000_000_000_000,
    };
    let mut args = vec!["scan".to_owned(), input.to_owned()];
    args.extend(options.iter().map(|word| (*word).to_owned()));
    match dispatch(&mut StrOps, &args, &now, &UtcHost, grammar) {
        Ok(value) => Ok(value.parse().expect("an integer result")),
        Err(error) => {
            let message = error.message().expect("a Unicode message").to_owned();
            let code = error
                .error_code()
                .expect("a Unicode error code")
                .unwrap_or_default()
                .to_owned();
            Err((
                Box::leak(message.into_boxed_str()),
                Box::leak(code.into_boxed_str()),
            ))
        }
    }
}

/// Each row's result and error, measured from `tclsh` 9.0.4 and 9.1.0 with
/// `TZ=UTC`, each row in a fresh interpreter (the two releases agree on every
/// row; [`CASES_905`] holds what 9.0.5 changed). C caches the last zone period per interpreter, so a repeated local
/// time can read differently after an earlier scan in the same interpreter.
#[test]
fn free_scan_matches_tclsh_9() {
    let mut failures = Vec::new();
    for &(input, options, expected) in CASES {
        for version in [TclVersion::V9_0, TclVersion::V9_1] {
            let expected = CASES_905
                .iter()
                .find(|row| version == TclVersion::V9_0 && (row.0, row.1) == (input, options))
                .map_or(expected, |row| row.2);
            let got = scan(version, input, options);
            if got != expected {
                failures.push(format!(
                    "{version:?} {input:?} {options:?}: got {got:?}, want {expected:?}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The [`CASES`] rows 9.0.5 answers differently, each checked against its
/// tclsh.
#[rustfmt::skip]
const CASES_905: &[(&str, &[&str], Expected)] = &[
    ("1 jan 2020 10:00 nst", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_885_400)),
    ("1 jan 2020 10:00 ist", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_853_000)),
    ("1 jan 2147483648", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid year", "CLOCK invInpStr year"))),
    ("1 jan 4294967297", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid year", "CLOCK invInpStr year"))),
    ("9223372036854775807 seconds", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid year", "CLOCK invInpStr year"))),
    ("9223372036854775807 days", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid year", "CLOCK invInpStr year"))),
    ("9223372036854775807 months", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid year", "CLOCK invInpStr year"))),
    ("2147483648 months", &["-base", "1700000000", "-gmt", "1"], Ok(5_647_338_233_251_200)),
    ("4294967296 years", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid year", "CLOCK invInpStr year"))),
    ("1 year ago", &["-base", "-63000000000", "-gmt", "1"], Ok(-63_031_564_800)),
    ("next year", &["-base", "-1000000000000", "-gmt", "1"], Ok(-999_968_544_000)),
    ("1 jan 2020 10:00 jt", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_845_800)),
    ("9223372036854775807 seconds", &["-base", "1699920000", "-timezone", ":America/New_York"], Ok(1_152_921_506_306_766_976)),
    ("-9223372036854775807 seconds", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert input string: invalid year", "CLOCK invInpStr year"))),
    ("2147483648 monday", &["-base", "1699920000", "-gmt", "1"], Ok(1_298_799_810_144_000)),
    ("10000000000:00", &["-base", "1699920000", "-gmt", "1", "-validate", "0"], Ok(7_732_641_049_200)),
    ("4294967306:00", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("4294967306:00", &["-base", "1699920000", "-gmt", "1", "-validate", "0"], Ok(7_732_641_049_200)),
];

#[rustfmt::skip]
const CASES: &[(&str, &[&str], Expected)] = &[
    ("1 jan 2020", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_836_800)),
    ("this", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"this\": syntax error (characters 0-3)", "TCL VALUE DATE PARSE"))),
    ("this week", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"this week\": syntax error (characters 0-3)", "TCL VALUE DATE PARSE"))),
    ("+123", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"+123\": ", "TCL VALUE DATE PARSE"))),
    ("fortnight", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"fortnight\": syntax error (characters 0-8)", "TCL VALUE DATE PARSE"))),
    ("1 fortnight", &["-base", "1700000000", "-gmt", "1"], Ok(1_701_129_600)),
    ("1 jan 2020é", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_836_800)),
    ("2020-01-02t03:04:05", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"2020-01-02t03:04:05\": syntax error (characters 10-10)", "TCL VALUE DATE PARSE"))),
    ("12345678901234567890", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"12345678901234567890\": syntax error (characters 0-1)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 xyz", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 xyz\": syntax error (characters 11-13)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 10:00 10:00", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 10:00\": more than one time of day in string", "TCL VALUE DATE MULTIPLE"))),
    ("monday", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_438_400)),
    ("monday,", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_438_400)),
    ("", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_000_000)),
    ("   ", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_000_000)),
    ("1999", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time (minutes)", "CLOCK invInpStr minutes"))),
    ("2020-02-30", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid day", "CLOCK invInpStr day"))),
    ("noon", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"noon\": syntax error (characters 0-3)", "TCL VALUE DATE PARSE"))),
    ("2020-W05-3", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"2020-W05-3\": syntax error (characters 5-5)", "TCL VALUE DATE PARSE"))),
    ("1:00 +0500", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_905_600)),
    ("3 days ago", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_660_800)),
    ("last week", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_315_200)),
    ("Thu, 01 Jan 1970 00:00:00 +0000", &["-base", "1700000000", "-gmt", "1"], Ok(0)),
    ("(comment)", &["1", "jan", "2020"], Err(("wrong # args: should be \"clock scan string ?-base seconds? ?-format string? ?-gmt boolean? ?-locale LOCALE? ?-timezone ZONE? ?-validate boolean?\"", "CLOCK wrongNumArgs"))),
    ("1 jan 2020 (unterminated", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_836_800)),
    ("jan 2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid day", "CLOCK invInpStr day"))),
    ("12:00 pm", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_963_200)),
    ("12:00 am", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_920_000)),
    ("0:00 am", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_920_000)),
    ("13:00 pm", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("24:00", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_006_400)),
    ("24:01", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time", "CLOCK invInpStr time"))),
    ("25:00", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("10:61", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time (minutes)", "CLOCK invInpStr minutes"))),
    ("10:10:61", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time", "CLOCK invInpStr seconds"))),
    ("1 jan 0000", &["-base", "1700000000", "-gmt", "1"], Ok(946_684_800)),
    ("1 jan -5", &["-base", "1700000000", "-gmt", "1"], Ok(1_672_549_200)),
    ("2 jan 99", &["-base", "1700000000", "-gmt", "1"], Ok(915_235_200)),
    ("2 jan 38", &["-base", "1700000000", "-gmt", "1"], Ok(-1_009_756_800)),
    ("2 jan 37", &["-base", "1700000000", "-gmt", "1"], Ok(2_114_467_200)),
    ("2 jan 100", &["-base", "1700000000", "-gmt", "1"], Ok(-59_011_545_600)),
    ("1 oct 1582", &["-base", "1700000000", "-gmt", "1"], Ok(-12_219_638_400)),
    ("10 oct 1582", &["-base", "1700000000", "-gmt", "1"], Ok(-12_218_860_800)),
    ("15 oct 1582", &["-base", "1700000000", "-gmt", "1"], Ok(-12_218_428_800)),
    ("29 feb 1500", &["-base", "1700000000", "-gmt", "1"], Ok(-14_825_894_400)),
    ("29 feb 1700", &["-base", "1700000000", "-gmt", "1"], Ok(-8_514_374_400)),
    ("1 jan 9999", &["-base", "1700000000", "-gmt", "1"], Ok(253_370_764_800)),
    ("31 dec 9999 23:59:59", &["-base", "1700000000", "-gmt", "1"], Ok(253_402_300_799)),
    ("1 jan 10000", &["-base", "1700000000", "-gmt", "1"], Ok(253_402_300_800)),
    ("next monday", &["-base", "1700000000", "-gmt", "1"], Ok(1_701_043_200)),
    ("last monday", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_833_600)),
    ("monday 1 week ago", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_833_600)),
    ("2 monday", &["-base", "1700000000", "-gmt", "1"], Ok(1_701_043_200)),
    ("-2 monday", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_228_800)),
    ("- 2 monday", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_228_800)),
    ("+2 monday", &["-base", "1700000000", "-gmt", "1"], Ok(1_701_043_200)),
    ("next jan", &["-base", "1700000000", "-gmt", "1"], Ok(1_705_190_400)),
    ("next 2 jan", &["-base", "1700000000", "-gmt", "1"], Ok(1_736_812_800)),
    ("next year", &["-base", "1700000000", "-gmt", "1"], Ok(1_731_542_400)),
    ("next 3 years", &["-base", "1700000000", "-gmt", "1"], Ok(1_794_614_400)),
    ("1 year ago", &["-base", "1700000000", "-gmt", "1"], Ok(1_668_384_000)),
    ("+1 month", &["-base", "1700000000", "-gmt", "1"], Ok(1_702_512_000)),
    ("- 1 month", &["-base", "1700000000", "-gmt", "1"], Ok(1_697_241_600)),
    ("31 jan 2020 +1 month", &["-base", "1700000000", "-gmt", "1"], Ok(1_582_934_400)),
    ("31 jan 2020 1 month", &["-base", "1700000000", "-gmt", "1"], Ok(1_582_934_400)),
    ("yesterday", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_833_600)),
    ("today", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_000_000)),
    ("tomorrow 10:00", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_042_400)),
    ("now", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_000_000)),
    ("5 seconds", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_000_005)),
    ("5 secs", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_000_005)),
    ("90 minutes ago", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_994_600)),
    ("1 hour", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_003_600)),
    ("23:00 2 hours", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_010_000)),
    ("23:00 -25 hours", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_912_800)),
    ("epoch", &["-base", "1700000000", "-gmt", "1"], Ok(0)),
    ("stardate 21000.5", &["-base", "1700000000", "-gmt", "1"], Ok(-94_651_200)),
    ("stardate 1234.5", &["-base", "1700000000", "-gmt", "1"], Ok(-718_459_200)),
    ("20200102", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_923_200)),
    ("200102", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_923_200)),
    ("20200102T030405", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_934_245)),
    ("20200102 030405", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_934_245)),
    ("20200102 03:04", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_934_240)),
    ("20200102T03:04:05", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_934_245)),
    ("20200102030405", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_934_245)),
    ("202001020304", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_934_240)),
    ("2020-01-02 03:04:05", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_934_245)),
    ("1/2", &["-base", "1700000000", "-gmt", "1"], Ok(1_672_617_600)),
    ("1/2/2020", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_923_200)),
    ("1/2/20", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_923_200)),
    ("02-Jan-2020", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_923_200)),
    ("Jan 2, 2020", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_923_200)),
    ("Jan 2 2020", &["-base", "1700000000", "-gmt", "1"], Ok(1_672_690_800)),
    ("Jan 2,2020", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_923_200)),
    ("January 2nd", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"January 2nd\": syntax error (characters 9-10)", "TCL VALUE DATE PARSE"))),
    ("sept 5", &["-base", "1700000000", "-gmt", "1"], Ok(1_693_872_000)),
    ("sep. 5", &["-base", "1700000000", "-gmt", "1"], Ok(1_693_872_000)),
    ("tues", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_920_000)),
    ("wed", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_006_400)),
    ("thurs", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_092_800)),
    ("thur", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_092_800)),
    ("10am", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_956_000)),
    ("10 am", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_956_000)),
    ("10 a.m.", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_956_000)),
    ("10 p.m.", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_999_200)),
    ("10:30:15 pm", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_001_015)),
    ("1030", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_957_800)),
    ("10", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_956_000)),
    ("123", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_924_980)),
    ("12345", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("1234567", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("123456789", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("1 jan 2020 10:00 EST", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_890_800)),
    ("1 jan 2020 10:00 EDT", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_887_200)),
    ("1 jan 2020 10:00 est dst", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_887_200)),
    ("1 jan 2020 10:00 GMT", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_872_800)),
    ("1 jan 2020 10:00 GMT+1", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_869_200)),
    ("1 jan 2020 10:00 GMT+0130", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_867_400)),
    ("1 jan 2020 10:00 GMT-10", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_908_800)),
    ("1 jan 2020 10:00 GMT +1", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 GMT +1\": more than one time zone in string", "TCL VALUE DATE MULTIPLE"))),
    ("1 jan 2020 10:00 +01", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_869_200)),
    ("1 jan 2020 10:00 -1", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_876_400)),
    ("1 jan 2020 10:00 +123", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 +123\": ", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 10:00 z", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_872_800)),
    ("1 jan 2020 10:00 a", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_869_200)),
    ("1 jan 2020 10:00 y", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_916_000)),
    ("1 jan 2020 10:00 j", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 j\": syntax error (characters 17-17)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 10:00 b.s.t.", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_869_200)),
    ("1 jan 2020 10:00 bst", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_869_200)),
    ("1 jan 2020 10:00 nst", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_883_600)),
    ("1 jan 2020 10:00 ist", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_854_800)),
    ("1 jan 2020 10:00 UTC UTC", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 UTC UTC\": more than one time zone in string", "TCL VALUE DATE MULTIPLE"))),
    ("1 jan 2020 10:00 GMT+9999", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_834_460)),
    ("1 jan 2020 10:00 +9959", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_512_860)),
    ("1 jan 2020 10:00 GMT+2500", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_782_800)),
    ("10:00 jan 1 2020", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_872_800)),
    ("2020-01-02T03:04:05Z", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_934_245)),
    ("2020-01-02T03:04:05+0100", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_930_645)),
    ("2020-01-02T03:04:05-01:00", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"2020-01-02T03:04:05-01:00\": syntax error (characters 22-22)", "TCL VALUE DATE PARSE"))),
    ("2020-01-02 T 03:04:05", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_959_445)),
    ("this", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"this\": syntax error (characters 0-3)", "TCL VALUE DATE PARSE"))),
    ("jan 1 2020 1 jan 2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"jan 1 2020 1 jan 2020\": more than one date in string", "TCL VALUE DATE MULTIPLE"))),
    ("monday tuesday", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"monday tuesday\": more than one weekday in string", "TCL VALUE DATE MULTIPLE"))),
    ("next jan next feb", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"next jan next feb\": more than one ordinal month in string", "TCL VALUE DATE MULTIPLE"))),
    ("1 jan 2020 2020", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_910_000)),
    ("10:00 2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"10:00 2020\": more than one time of day in string", "TCL VALUE DATE MULTIPLE"))),
    ("1 jan 10:00 2021", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 10:00 2021\": syntax error (characters 8-8)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 10:00 2021 2022", &["-base", "1700000000", "-gmt", "1"], Ok(1_641_031_200)),
    ("1 day 2 days", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_179_200)),
    ("1 day ago ago", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 day ago ago\": syntax error (characters 10-12)", "TCL VALUE DATE PARSE"))),
    ("now ago", &["-base", "1700000000", "-gmt", "1"], Ok(1_700_000_000)),
    ("1 jan 2020 now", &["-base", "1700000000", "-gmt", "1"], Ok(1_577_836_800)),
    ("a", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_996_400)),
    ("(a) 1 jan 2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"(a) 1 jan 2020\": syntax error (characters 0-1)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 (x (y) z) 10:00", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 (x (y) z) 10:00\": syntax error (characters 11-9)", "TCL VALUE DATE PARSE"))),
    ("xyzzy", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"xyzzy\": syntax error (characters 0-4)", "TCL VALUE DATE PARSE"))),
    ("1 xyzzy", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 xyzzy\": syntax error (characters 2-6)", "TCL VALUE DATE PARSE"))),
    (",", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \",\": syntax error (characters 0-0)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020,", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020,\": syntax error (characters 10-10)", "TCL VALUE DATE PARSE"))),
    ("1 jan, 2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan, 2020\": syntax error (characters 5-5)", "TCL VALUE DATE PARSE"))),
    ("Thu, 01 Jan 1970", &["-base", "1700000000", "-gmt", "1"], Ok(0)),
    ("Fri, 01 Jan 1970", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid day of week", "CLOCK invInpStr {day of week}"))),
    ("Thu 01 Jan 1970 24:00", &["-base", "1700000000", "-gmt", "1"], Ok(86400)),
    ("Wed 31 Dec 1969 24:00", &["-base", "1700000000", "-gmt", "1"], Ok(0)),
    ("monday 24:00", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid day of week", "CLOCK invInpStr {day of week}"))),
    ("1 jan 2020 99:00", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("29 feb 2019", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid day", "CLOCK invInpStr day"))),
    ("29 feb 2020", &["-base", "1700000000", "-gmt", "1"], Ok(1_582_934_400)),
    ("31 apr 2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid day", "CLOCK invInpStr day"))),
    ("0 jan 2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid day", "CLOCK invInpStr day"))),
    ("32 jan 2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid day", "CLOCK invInpStr day"))),
    ("13/1/2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid month", "CLOCK invInpStr month"))),
    ("0/1/2020", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid month", "CLOCK invInpStr month"))),
    ("2020-13-01", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid month", "CLOCK invInpStr month"))),
    ("2020-00-01", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert input string: invalid month", "CLOCK invInpStr month"))),
    ("1 jan 1", &["-base", "1700000000", "-gmt", "1"], Ok(978_307_200)),
    ("1 jan 50", &["-base", "1700000000", "-gmt", "1"], Ok(-631_152_000)),
    ("1 jan 100", &["-base", "1700000000", "-gmt", "1"], Ok(-59_011_632_000)),
    ("1 jan 1000", &["-base", "1700000000", "-gmt", "1"], Ok(-30_609_792_000)),
    ("1 jan 2147483647", &["-base", "1700000000", "-gmt", "1"], Ok(67_767_976_201_996_800)),
    ("1 jan 2147483648", &["-base", "1700000000", "-gmt", "1"], Ok(-67_769_429_022_316_800)),
    ("1 jan 4294967297", &["-base", "1700000000", "-gmt", "1"], Ok(978_307_200)),
    ("9223372036854775807 seconds", &["-base", "1700000000", "-gmt", "1"], Ok(-9_223_372_035_154_775_809)),
    ("9223372036854775807 days", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_833_600)),
    ("9223372036854775807 months", &["-base", "1700000000", "-gmt", "1"], Ok(1_697_241_600)),
    ("2147483648 months", &["-base", "1700000000", "-gmt", "1"], Ok(-5_647_450_796_553_600)),
    ("4294967296 years", &["-base", "1700000000", "-gmt", "1"], Ok(1_699_920_000)),
    ("100000 years", &["-base", "1700000000", "-gmt", "1"], Ok(3_157_395_120_000)),
    ("1000000000 days", &["-base", "1700000000", "-gmt", "1"], Ok(86_401_699_920_000)),
    ("-1000000000 days", &["-base", "1700000000", "-gmt", "1"], Ok(-86_398_300_080_000)),
    ("2020-03-08 02:30", &["-base", "1700000000", "-timezone", ":America/New_York"], Err(("unable to convert input string: invalid time (does not exist in this time-zone)", "CLOCK invInpStr out-of-time"))),
    ("2020-03-08 02:30", &["-base", "1700000000", "-timezone", ":America/New_York", "-validate", "0"], Ok(1_583_652_600)),
    ("2020-03-08 03:30", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_583_652_600)),
    ("2020-03-08 01:59:59", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_583_650_799)),
    ("2020-11-01 01:30", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_604_208_600)),
    ("2020-11-01 00:30 +1 hour", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_604_208_600)),
    ("2020-11-01 00:30 +2 hours", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_604_208_600)),
    ("2020-03-08 01:30 +1 hour", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_583_652_600)),
    ("2020-03-07 02:30 +1 day", &["-base", "1700000000", "-timezone", ":America/New_York"], Err(("unable to convert input string: invalid time (does not exist in this time-zone)", "CLOCK invInpStr out-of-time"))),
    ("2020-03-07 02:30 +1 day", &["-base", "1700000000", "-timezone", ":America/New_York", "-validate", "0"], Ok(1_583_652_600)),
    ("2020-03-29 02:30", &["-base", "1700000000", "-timezone", ":Europe/Berlin"], Err(("unable to convert input string: invalid time (does not exist in this time-zone)", "CLOCK invInpStr out-of-time"))),
    ("2020-03-29 02:30", &["-base", "1700000000", "-timezone", ":Europe/Berlin", "-validate", "0"], Ok(1_585_441_800)),
    ("2020-10-25 02:30", &["-base", "1700000000", "-timezone", ":Europe/Berlin"], Ok(1_603_589_400)),
    ("2020-10-25 02:30", &["-base", "1700000000", "-timezone", ":Australia/Sydney"], Ok(1_603_553_400)),
    ("2020-04-05 02:30", &["-base", "1700000000", "-timezone", ":Australia/Sydney"], Ok(1_586_017_800)),
    ("2020-10-04 02:30", &["-base", "1700000000", "-timezone", ":Australia/Sydney", "-validate", "0"], Ok(1_601_739_000)),
    ("tomorrow", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_700_024_400)),
    ("1 jan 2020", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_577_854_800)),
    ("1 jan 2020 GMT", &["-base", "1700000000", "-timezone", ":America/New_York"], Ok(1_577_836_800)),
    ("1 jan 2020 10:00 UTC", &["-base", "1700000000", "-timezone", ":Asia/Tokyo"], Ok(1_577_872_800)),
    ("10:00", &["-base", "1700000000", "-timezone", ":Asia/Tokyo"], Ok(1_700_010_000)),
    ("", &["-base", "1700000000", "-timezone", ":Asia/Tokyo"], Ok(1_700_000_000)),
    ("5 hours", &["-base", "1700000000", "-timezone", ":Asia/Tokyo"], Ok(1_700_018_000)),
    ("monday", &["-base", "1700000000", "-timezone", ":Asia/Tokyo"], Ok(1_700_406_000)),
    ("next month", &["-base", "1700000000", "-timezone", ":Asia/Tokyo"], Ok(1_702_566_000)),
    ("1 jan 2020", &["-base", "1700000000", "-timezone", "+0530"], Ok(1_577_817_000)),
    ("1 jan 2020", &["-base", "1700000000", "-timezone", "GMT"], Ok(1_577_836_800)),
    ("1 jan 2020 10:00 +1 hour", &["-base", "1700000000", "-timezone", "GMT"], Ok(1_577_876_400)),
    ("1 jan 2020 10:00 +1 hour", &["-base", "1700000000", "-timezone", ":UTC"], Ok(1_577_876_400)),
    ("1 jan 2020", &["-base", "1700000000", "-locale", "en"], Err(("legacy [clock scan] does not support -locale", "CLOCK flagWithLegacyFormat"))),
    ("1 jan 2020", &["-base", "1700000000", "-gmt", "1", "-locale", "C"], Err(("legacy [clock scan] does not support -locale", "CLOCK flagWithLegacyFormat"))),
    ("1 jan 2020", &["-base", "1700000000", "-gmt", "1", "-l", "C"], Err(("legacy [clock scan] does not support -locale", "CLOCK flagWithLegacyFormat"))),
    ("1 jan 2020", &["-base", "now", "-gmt", "1", "-validate", "0"], Ok(1_577_836_800)),
    ("1 jan 2020", &["-base", "1700000000", "-gmt", "1", "-timezone", ":UTC"], Err(("cannot use -gmt and -timezone in same call", "CLOCK gmtWithTimezone"))),
    ("1 jan 2020", &["-base", "1700000000", "-timezone", ":Nowhere/Land"], Err(("time zone \":Nowhere/Land\" not found", "CLOCK badTimeZone :Nowhere/Land"))),
    ("29 feb 2019", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_551_398_400)),
    ("31 apr 2020", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_588_291_200)),
    ("13/1/2020", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_609_459_200)),
    ("0/0/2020", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_575_072_000)),
    ("25:00", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_700_010_000)),
    ("10:99", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_699_961_940)),
    ("24:30", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_700_008_200)),
    ("1999", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_699_994_340)),
    ("13:00 pm", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_699_966_800)),
    ("Fri, 01 Jan 1970", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(0)),
    ("monday 24:00", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_700_524_800)),
    ("12345", &["-base", "1700000000", "-gmt", "1", "-validate", "0"], Ok(1_700_365_500)),
    ("2020-02-30", &["-base", "1700000000", "-gmt", "1", "-validate", "no"], Ok(1_583_020_800)),
    ("", &["-base", "-62135596800", "-gmt", "1"], Ok(-62_135_596_800)),
    ("tomorrow", &["-base", "-62135596800", "-gmt", "1"], Ok(-62_135_510_400)),
    ("1 jan", &["-base", "-62135596800", "-gmt", "1"], Ok(978_307_200)),
    ("1 jan", &["-base", "-62198755200", "-gmt", "1"], Ok(1_009_843_200)),
    ("1 jan", &["-base", "-63000000000", "-gmt", "1"], Ok(1_830_297_600)),
    ("10:00", &["-base", "-63000000000", "-gmt", "1"], Ok(-62_999_992_800)),
    ("next month", &["-base", "-63000000000", "-gmt", "1"], Ok(-62_997_350_400)),
    ("monday", &["-base", "-63000000000", "-gmt", "1"], Ok(-62_999_856_000)),
    ("1 year ago", &["-base", "-63000000000", "-gmt", "1"], Ok(-62_968_492_800)),
    ("", &["-base", "-12219292800", "-gmt", "1"], Ok(-12_219_292_800)),
    ("1 day ago", &["-base", "-12219292800", "-gmt", "1"], Ok(-12_219_379_200)),
    ("1 month ago", &["-base", "-12219292800", "-gmt", "1"], Ok(-12_221_884_800)),
    ("monday", &["-base", "-12219292800", "-gmt", "1"], Ok(-12_219_033_600)),
    ("29 feb 1500", &["-base", "-12219292800", "-gmt", "1"], Ok(-14_825_894_400)),
    ("1 oct 1582 +10 days", &["-base", "1700000000", "-gmt", "1"], Ok(-12_218_774_400)),
    ("4 oct 1582 +1 day", &["-base", "1700000000", "-gmt", "1"], Ok(-12_219_292_800)),
    ("5 oct 1582", &["-base", "1700000000", "-gmt", "1"], Ok(-12_219_292_800)),
    ("14 oct 1582", &["-base", "1700000000", "-gmt", "1"], Ok(-12_218_515_200)),
    ("15 oct 1582 1 day ago", &["-base", "1700000000", "-gmt", "1"], Ok(-12_218_515_200)),
    ("1 jan 1 1 day ago", &["-base", "1700000000", "-gmt", "1"], Ok(978_220_800)),
    ("2 jan 0001", &["-base", "1700000000", "-gmt", "1"], Ok(978_393_600)),
    ("1 jan 100 ago", &["-base", "1700000000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 100 ago\": syntax error (characters 10-12)", "TCL VALUE DATE PARSE"))),
    ("tomorrow", &["-base", "-1000000000000", "-gmt", "1"], Ok(-999_999_993_600)),
    ("1 jan", &["-base", "-1000000000000", "-gmt", "1"], Ok(875_705_385_600)),
    ("next year", &["-base", "-1000000000000", "-gmt", "1"], Ok(-1_000_031_616_000)),
    ("monday", &["-base", "-1000000000000", "-gmt", "1"], Ok(-999_999_561_600)),
    ("tomorrow", &["-base", "1000000000000", "-gmt", "1"], Ok(1_000_000_080_000)),
    ("", &["-base", "67767976233532799", "-gmt", "1"], Err(("integer value too large to represent", "CLOCK badOption 67767976233532799"))),
    ("tomorrow", &["-base", "67767976233532799", "-gmt", "1"], Err(("integer value too large to represent", "CLOCK badOption 67767976233532799"))),
    ("10:00", &["-base", "67767976233532799", "-gmt", "1"], Err(("integer value too large to represent", "CLOCK badOption 67767976233532799"))),
    ("1 jan", &["-base", "67767976233532799", "-gmt", "1"], Err(("integer value too large to represent", "CLOCK badOption 67767976233532799"))),
    ("", &["-base", "-67768040609740800", "-gmt", "1"], Err(("integer value too large to represent", "CLOCK badOption -67768040609740800"))),
    ("1 day ago", &["-base", "-67768040609740800", "-gmt", "1"], Err(("integer value too large to represent", "CLOCK badOption -67768040609740800"))),
    ("1 jan", &["-base", "-67768040609740800", "-gmt", "1"], Err(("integer value too large to represent", "CLOCK badOption -67768040609740800"))),
    ("", &["-base", "1700000000", "-gmt", "1", "-format"], Err(("wrong # args: should be \"clock scan string ?-base seconds? ?-format string? ?-gmt boolean? ?-locale LOCALE? ?-timezone ZONE? ?-validate boolean?\"", "CLOCK wrongNumArgs"))),
    ("monday", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_438_400)),
    ("sunday", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_352_000)),
    ("last sunday", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_747_200)),
    ("next sunday", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_956_800)),
    ("0 sunday", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_352_000)),
    ("3 friday", &["-base", "1699920000", "-gmt", "1"], Ok(1_701_388_800)),
    ("monday 10:00", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_474_400)),
    ("monday 30 hours", &["-base", "1699920000", "-gmt", "1"], Ok(1_701_064_800)),
    ("monday 30 hours", &["-base", "1699920000", "-timezone", ":Asia/Tokyo"], Err(("unable to convert input string: invalid day of week", "CLOCK invInpStr {day of week}"))),
    ("next feb", &["-base", "1699920000", "-gmt", "1"], Ok(1_707_868_800)),
    ("next nov", &["-base", "1699920000", "-gmt", "1"], Ok(1_731_542_400)),
    ("next 0 nov", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_920_000)),
    ("next -1 nov", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"next -1 nov\": syntax error (characters 5-5)", "TCL VALUE DATE PARSE"))),
    ("next 2 nov", &["-base", "1699920000", "-gmt", "1"], Ok(1_763_078_400)),
    ("last nov", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert input string: invalid day", "CLOCK invInpStr day"))),
    ("next feb 31 jan 2020", &["-base", "1699920000", "-gmt", "1"], Ok(1_582_934_400)),
    ("31 jan 2020 next feb", &["-base", "1699920000", "-gmt", "1"], Ok(1_582_934_400)),
    ("31 mar 2020 1 month ago", &["-base", "1699920000", "-gmt", "1"], Ok(1_582_934_400)),
    ("31 dec 2020 2 months", &["-base", "1699920000", "-gmt", "1"], Ok(1_614_470_400)),
    ("1 jan 2020 -1 month", &["-base", "1699920000", "-gmt", "1"], Ok(1_575_158_400)),
    ("1 jan 2020 -13 months", &["-base", "1699920000", "-gmt", "1"], Ok(1_543_622_400)),
    ("1 jan 2020 1 year 1 month 1 day 1 hour 1 minute 1 second", &["-base", "1699920000", "-gmt", "1"], Ok(1_612_227_661)),
    ("1 jan 2020 1 year 1 month 1 day 1 hour 1 minute 1 second ago", &["-base", "1699920000", "-gmt", "1"], Ok(1_543_532_339)),
    ("1 jan 2020 1 year 1 month 1 day 1 hour 1 minute 1 second", &["-base", "1699920000", "-timezone", ":America/New_York"], Ok(1_612_245_661)),
    ("+ 5 days", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_352_000)),
    ("-5 days", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_488_000)),
    ("next 5 days", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_352_000)),
    ("next day", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_006_400)),
    ("5 day", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_352_000)),
    ("5 Days", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_352_000)),
    ("5 DAYS AGO", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_488_000)),
    ("5 mins", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_920_300)),
    ("5 minutes", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_920_300)),
    ("5 fortnights", &["-base", "1699920000", "-gmt", "1"], Ok(1_705_968_000)),
    ("5 weeks", &["-base", "1699920000", "-gmt", "1"], Ok(1_702_944_000)),
    ("20200102 5 days", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"20200102 5 days\": syntax error (characters 11-14)", "TCL VALUE DATE PARSE"))),
    ("200102 days", &["-base", "1699920000", "-gmt", "1"], Ok(18_988_732_800)),
    ("-20200102 seconds", &["-base", "1699920000", "-gmt", "1"], Ok(1_679_719_898)),
    ("as", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_916_400)),
    ("s", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_941_600)),
    ("ests", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"ests\": syntax error (characters 0-3)", "TCL VALUE DATE PARSE"))),
    ("e.s.t.", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_938_000)),
    ("est.", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_938_000)),
    ("jan.", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"jan.\": syntax error (characters 4-4)", "TCL VALUE DATE PARSE"))),
    ("janu", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"janu\": syntax error (characters 0-3)", "TCL VALUE DATE PARSE"))),
    ("mon.", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_438_400)),
    ("dec 25", &["-base", "1699920000", "-gmt", "1"], Ok(1_703_462_400)),
    ("DEC 25 2020", &["-base", "1699920000", "-gmt", "1"], Ok(1_703_535_600)),
    ("25 december", &["-base", "1699920000", "-gmt", "1"], Ok(1_703_462_400)),
    ("25-dec-20", &["-base", "1699920000", "-gmt", "1"], Ok(1_608_854_400)),
    ("25-dec", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"25-dec\": syntax error (characters 6-6)", "TCL VALUE DATE PARSE"))),
    ("2020-1-2", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_923_200)),
    ("20-1-2", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_923_200)),
    ("12/25/1999 11:59pm", &["-base", "1699920000", "-gmt", "1"], Ok(946_166_340)),
    ("12/25/1999 11:59 p.m. EST", &["-base", "1699920000", "-gmt", "1"], Ok(946_184_340)),
    ("11:59:59.5", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"11:59:59.5\": syntax error (characters 8-8)", "TCL VALUE DATE PARSE"))),
    ("10:30 am pm", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"10:30 am pm\": syntax error (characters 9-10)", "TCL VALUE DATE PARSE"))),
    ("tue nov 14 22:13:20 gmt 2023", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_000_000)),
    ("Tue Nov 14 22:13:20 2023", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_000_000)),
    ("Tue, 14 Nov 2023 22:13:20 -0500", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_018_000)),
    ("Tue, 14 Nov 2023 22:13:20 EST", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_018_000)),
    ("Tuesday, November 14, 2023", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_920_000)),
    ("2023-11-14T22:13:20", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_000_000)),
    ("2023-11-14 22:13:20Z", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_000_000)),
    ("2023-11-14T22:13:20 +05:30", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"2023-11-14T22:13:20 +05:30\": syntax error (characters 23-23)", "TCL VALUE DATE PARSE"))),
    ("2023-11-14T22:13", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_999_980)),
    ("20231114T2213", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"20231114T2213\": syntax error (characters 13-13)", "TCL VALUE DATE PARSE"))),
    ("20231114T221320Z", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_000_000)),
    ("231114T221320", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_000_000)),
    ("2023111422", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("20231114 22", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"20231114 22\": syntax error (characters 11-11)", "TCL VALUE DATE PARSE"))),
    ("1234567890123", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("12345678901", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("stardate 12345.6", &["-base", "1699920000", "-gmt", "1"], Ok(-367_839_360)),
    ("stardate 100000000.1", &["-base", "1699920000", "-gmt", "1"], Ok(3_154_937_826_240)),
    ("stardate 54321.9 10:00", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"stardate 54321.9 10:00\": more than one time of day in string", "TCL VALUE DATE MULTIPLE"))),
    ("stardate 54321", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"stardate 54321\": syntax error (characters 14-14)", "TCL VALUE DATE PARSE"))),
    ("epoch 10:00", &["-base", "1699920000", "-gmt", "1"], Ok(36000)),
    ("epoch +1 day", &["-base", "1699920000", "-gmt", "1"], Ok(86400)),
    ("1 jan 2020 dst", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 dst\": syntax error (characters 11-13)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 pst dst", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_862_000)),
    ("1 jan 2020 10:00 +5", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_854_800)),
    ("1 jan 2020 10:00 + 5", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 + 5\": syntax error (characters 20-20)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 10:00 -0130", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_878_200)),
    ("1 jan 2020 10:00 GMT+1 day", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 GMT+1 day\": syntax error (characters 23-25)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 10:00 GMT +1 day", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_959_200)),
    ("1 jan 2020 10:00 GMT+12345", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 GMT+12345\": ", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 10:00 GMT+123", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 GMT+123\": ", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 10:00 GMT-0", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_872_800)),
    ("1 jan 2020 10:00 EST5", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1 jan 2020 10:00 EST5\": syntax error (characters 17-19)", "TCL VALUE DATE PARSE"))),
    ("1 jan 2020 10:00 cest", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_865_600)),
    ("1 jan 2020 10:00 nzdt", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_826_000)),
    ("1 jan 2020 10:00 idle", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_829_600)),
    ("1 jan 2020 10:00 jt", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_847_600)),
    ("1 jan 2020 10:00 m", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_829_600)),
    ("1 jan 2020 10:00 n", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_876_400)),
    ("10:00 z +1 hour", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_959_600)),
    ("10:00 z +1 hour", &["-base", "1699920000", "-timezone", ":America/New_York"], Ok(1_699_873_200)),
    ("10:00 a +1 hour", &["-base", "1699920000", "-timezone", ":America/New_York"], Ok(1_699_869_600)),
    ("last", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert input string: invalid time (hour)", "CLOCK invInpStr hour"))),
    ("last 5", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"last 5\": more than one time of day in string", "TCL VALUE DATE MULTIPLE"))),
    ("last month", &["-base", "1699920000", "-gmt", "1"], Ok(1_697_241_600)),
    ("last year", &["-base", "1699920000", "-gmt", "1"], Ok(1_668_384_000)),
    ("this month", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"this month\": syntax error (characters 0-3)", "TCL VALUE DATE PARSE"))),
    ("today 12:00", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_963_200)),
    ("yesterday 12:00", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_876_800)),
    ("now 1 day", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_006_400)),
    ("tomorrow tomorrow", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_092_800)),
    ("1:2:3", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_923_723)),
    ("1:2:3:4", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1:2:3:4\": syntax error (characters 5-5)", "TCL VALUE DATE PARSE"))),
    ("1::2", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1::2\": syntax error (characters 2-2)", "TCL VALUE DATE PARSE"))),
    ("1/", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1/\": syntax error (characters 2-2)", "TCL VALUE DATE PARSE"))),
    ("1/2/", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"1/2/\": syntax error (characters 4-4)", "TCL VALUE DATE PARSE"))),
    ("-", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"-\": syntax error (characters 1-1)", "TCL VALUE DATE PARSE"))),
    ("+", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"+\": syntax error (characters 1-1)", "TCL VALUE DATE PARSE"))),
    ("T", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_945_200)),
    (".", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \".\": syntax error (characters 0-0)", "TCL VALUE DATE PARSE"))),
    (":", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \":\": syntax error (characters 0-0)", "TCL VALUE DATE PARSE"))),
    ("@", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"@\": syntax error (characters 0-0)", "TCL VALUE DATE PARSE"))),
    ("10:00 ()", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_956_000)),
    ("10:00 (", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_956_000)),
    ("(", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_920_000)),
    (")", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \")\": syntax error (characters 0-0)", "TCL VALUE DATE PARSE"))),
    ("abcdefghijklmnopqrstuvwxyz", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"abcdefghijklmnopqrstuvwxyz\": syntax error (characters 0-25)", "TCL VALUE DATE PARSE"))),
    ("septemberxx", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"septemberxx\": syntax error (characters 0-10)", "TCL VALUE DATE PARSE"))),
    ("10:00 ñ garbage", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_956_000)),
    (" \t10:00\t", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_956_000)),
    ("10 :00", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_956_000)),
    ("10: 00", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"10: 00\": syntax error (characters 3-2)", "TCL VALUE DATE PARSE"))),
    ("jan 1, 2020", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_836_800)),
    ("jan 1 , 2020", &["-base", "1699920000", "-gmt", "1"], Ok(1_577_836_800)),
    ("monday , 10:00", &["-base", "1699920000", "-gmt", "1"], Ok(1_700_474_400)),
    ("monday, 1 jan 2024", &["-base", "1699920000", "-gmt", "1"], Ok(1_704_067_200)),
    ("2 jan 2147483647", &["-base", "1699920000", "-gmt", "1", "-validate", "0"], Ok(67_767_976_202_083_200)),
    ("1 jan 2020 99999999 days", &["-base", "1699920000", "-gmt", "1"], Ok(8_641_577_750_400)),
    ("1 jan 2020 2147483647 months", &["-base", "1699920000", "-gmt", "1"], Ok(5_647_338_108_576_000)),
    ("1 jan 2020 -2147483648 months", &["-base", "1699920000", "-gmt", "1"], Ok(-5_647_450_918_636_800)),
    ("9223372036854775807 seconds", &["-base", "1699920000", "-timezone", ":America/New_York"], Ok(-9_223_372_035_154_855_809)),
    ("-9223372036854775807 seconds", &["-base", "1699920000", "-gmt", "1"], Ok(-9_223_372_035_154_855_807)),
    ("9999999999999999999 seconds", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert date-time string \"9999999999999999999 seconds\": syntax error (characters 0-1)", "TCL VALUE DATE PARSE"))),
    ("1000000000000 hours", &["-base", "1699920000", "-gmt", "1"], Ok(3_600_001_699_920_000)),
    ("2147483648 monday", &["-base", "1699920000", "-gmt", "1"], Err(("unable to convert input string: invalid day of week", "CLOCK invInpStr {day of week}"))),
    ("10000000000:00", &["-base", "1699920000", "-gmt", "1", "-validate", "0"], Ok(1_284_044_928)),
    ("4294967306:00", &["-base", "1699920000", "-gmt", "1"], Ok(1_699_956_000)),
    ("4294967306:00", &["-base", "1699920000", "-gmt", "1", "-validate", "0"], Ok(1_699_956_000)),
];
