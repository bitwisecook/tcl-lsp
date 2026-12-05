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

//! `clock scan … -format` against tclsh 9.0.4 and 9.1.0 (`TZ=UTC`, root
//! locale), through the public `clock` dispatcher.

use jiff::tz::TimeZone;
use tcl_dialect::TclVersion;
use tcl_platform::Clock;
use tcl_syntax::value::{ValueError, ValueOps};

use crate::clock::{Now, dispatch};

struct Utc;

impl Clock for Utc {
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

struct Words;

impl ValueOps for Words {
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
        items.join(" ")
    }
    fn as_bytes(&mut self, v: &String) -> std::rc::Rc<[u8]> {
        std::rc::Rc::from(v.as_bytes())
    }
    fn new_bytes(&mut self, bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }
    fn as_int(&mut self, v: &String) -> Result<i64, ValueError> {
        let (negative, digits) = v
            .strip_prefix('-')
            .map_or((false, v.as_str()), |d| (true, d));
        let magnitude = match digits.strip_prefix("0x") {
            Some(hex) => i128::from_str_radix(hex, 16),
            None => digits.parse(),
        }
        .map_err(|_| ValueError::NotInteger(v.clone()))?;
        i64::try_from(if negative { -magnitude } else { magnitude })
            .map_err(|_| ValueError::IntegerOverflow)
    }
    fn as_double(&mut self, _v: &String) -> Result<f64, ValueError> {
        Ok(0.0)
    }
    fn as_bool(&mut self, v: &String) -> Result<bool, ValueError> {
        Ok(v != "0")
    }
    fn list_elements(&mut self, v: &String) -> Result<Vec<String>, ValueError> {
        Ok(v.split_whitespace().map(str::to_owned).collect())
    }
}

/// `clock scan` with `words` after the subcommand, as tclsh `release` runs it.
fn scan(release: TclVersion, words: &[&str]) -> Result<i64, (String, String)> {
    let mut args = vec!["scan".to_owned()];
    args.extend(words.iter().map(|&word| word.to_owned()));
    let now = Now {
        secs: 1_700_000_000,
        millis: 1_700_000_000_000,
        micros: 1_700_000_000_000_000,
    };
    dispatch(
        &mut Words,
        &args,
        &now,
        &Utc,
        release.release_policy().clock,
    )
    .map(|value| value.parse().expect("an integer result"))
    .map_err(|error| {
        (
            error.message().expect("Unicode message").to_owned(),
            error
                .error_code()
                .expect("Unicode error code")
                .unwrap_or_default()
                .to_owned(),
        )
    })
}

type Expected = Result<i64, (&'static str, &'static str)>;

fn check(release: TclVersion, rows: &[(&[&str], Expected)]) {
    let mut failures = Vec::new();
    for (words, expected) in rows {
        let got = scan(release, words);
        let expected = expected
            .as_ref()
            .map(|&seconds| seconds)
            .map_err(|&(message, code)| (message.to_owned(), code.to_owned()));
        if got != expected {
            failures.push(format!("{words:?}: got {got:?}, tclsh {expected:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Identical under tclsh 9.0.4 and 9.1.0.
const TCL90: &[(&[&str], Expected)] = &[
    (
        &[
            "2020-W05-3",
            "-format",
            "%G-W%V-%u",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_580_256_000),
    ),
    (
        &[
            "20-W05-3",
            "-format",
            "%g-W%V-%u",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_580_256_000),
    ),
    (
        &[
            "2020 032",
            "-format",
            "%Y %j",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_580_515_200),
    ),
    (
        &["3", "-format", "%u", "-base", "1700000000", "-gmt", "1"],
        Ok(1_700_006_400),
    ),
    (
        &["0", "-format", "%w", "-base", "1700000000", "-gmt", "1"],
        Ok(1_700_352_000),
    ),
    (
        &["8", "-format", "%u", "-base", "1700000000", "-gmt", "1"],
        Err(("day of week is greater than 7", "CLOCK badDayOfWeek")),
    ),
    (
        &[
            "10:20 PM",
            "-format",
            "%I:%M %p",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Ok(1_700_000_400),
    ),
    (
        &[
            "10:20 am",
            "-format",
            "%l:%M %P",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Ok(1_699_957_200),
    ),
    (
        &["12:00 am", "-format", "%I:%M %p", "-base", "0", "-gmt", "1"],
        Ok(0),
    ),
    (
        &["12:00 pm", "-format", "%I:%M %p", "-base", "0", "-gmt", "1"],
        Ok(43_200),
    ),
    (
        &["13:00 pm", "-format", "%I:%M %p", "-base", "0", "-gmt", "1"],
        Err((
            "unable to convert input string: invalid time (hour)",
            "CLOCK invInpStr hour",
        )),
    ),
    (
        &[
            "13:00 pm",
            "-format",
            "%I:%M %p",
            "-base",
            "0",
            "-gmt",
            "1",
            "-validate",
            "0",
        ],
        Ok(46_800),
    ),
    (
        &["Mon", "-format", "%a", "-base", "1700000000", "-gmt", "1"],
        Ok(1_699_833_600),
    ),
    (
        &[
            "monday",
            "-format",
            "%A",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Ok(1_699_833_600),
    ),
    (
        &["Thurs", "-format", "%a", "-base", "1700000000", "-gmt", "1"],
        Ok(1_700_092_800),
    ),
    (
        &[
            "+0100 10:00",
            "-format",
            "%z %H:%M",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Ok(1_699_952_400),
    ),
    (
        &[
            "-05:30 10:00",
            "-format",
            "%z %H:%M",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Ok(1_699_975_800),
    ),
    (
        &[
            "EST 10:00",
            "-format",
            "%Z %H:%M",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Ok(1_699_974_000),
    ),
    (
        &[
            "UTC 10:00",
            "-format",
            "%Z %H:%M",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Ok(1_699_956_000),
    ),
    (
        &[
            "CET 10:00",
            "-format",
            "%Z %H:%M",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Ok(1_699_952_400),
    ),
    (
        &[
            "+1 10:00",
            "-format",
            "%Z %H:%M",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Err(("time zone \":+1\" not found", "CLOCK badTimeZone :+1")),
    ),
    (
        &[
            "10:00",
            "-format",
            "%H:%M%z",
            "-base",
            "1700000000",
            "-gmt",
            "1",
        ],
        Ok(1_699_956_000),
    ),
    (
        &[
            "1 0001",
            "-format",
            "%d %Y",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(-62_109_504_000),
    ),
    (
        &[
            "2440587",
            "-format",
            "%J",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(-86_400),
    ),
    (
        &[
            "2440587",
            "-format",
            "%EJ",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(-86_400),
    ),
    (
        &[
            "2440587.5",
            "-format",
            "%EJ",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(-43_200),
    ),
    (
        &[
            "2440587.5",
            "-format",
            "%Ej",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(0),
    ),
    (
        &[
            "2440587",
            "-format",
            "%Ej",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(-43_200),
    ),
    (
        &[
            "99999999999",
            "-format",
            "%J",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Err((
            "requested date too large to represent",
            "CLOCK dateTooLarge",
        )),
    ),
    (
        &[
            "-99999999999",
            "-format",
            "%J",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(-8_640_210_866_716_800),
    ),
    (
        &[
            "-99999999999 Mon",
            "-format",
            "%J %a",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Err((
            "unable to convert input string: invalid day of week",
            "CLOCK invInpStr {day of week}",
        )),
    ),
    (
        &["1700000000", "-format", "%s", "-gmt", "1", "-base", "0"],
        Ok(1_700_000_000),
    ),
    (
        &["-1700000000", "-format", "%s", "-gmt", "1", "-base", "0"],
        Ok(-1_700_000_000),
    ),
    (
        &[
            "9223372036854775807",
            "-format",
            "%s",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(9_223_372_036_854_775_807),
    ),
    (
        &[
            "9223372036854775808",
            "-format",
            "%s",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err(("integer value too large to represent", "CLOCK dateTooLarge")),
    ),
    (
        &[
            "99999999999999999999",
            "-format",
            "%s",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err(("integer value too large to represent", "CLOCK dateTooLarge")),
    ),
    (
        &[
            "1700000000 45",
            "-format",
            "%s %d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "unable to convert input string: invalid day",
            "CLOCK invInpStr day",
        )),
    ),
    (
        &["1700000000", "-format", "%Es", "-gmt", "1", "-base", "0"],
        Ok(1_700_000_000),
    ),
    (
        &[
            "1700000000",
            "-format",
            "%Es",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
        ],
        Ok(1_700_018_000),
    ),
    (
        &[
            "1700000000",
            "-format",
            "%s",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
        ],
        Ok(1_700_000_000),
    ),
    (
        &[
            "2023-11-14 22:13:20",
            "-format",
            "%Y-%m-%d %H:%M:%S",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_700_000_000),
    ),
    (
        &[
            "2023-11-14T22:13:20",
            "-format",
            "%Y-%m-%dT%H:%M:%S",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_700_000_000),
    ),
    (
        &[
            "20231114221320",
            "-format",
            "%Y%m%d%H%M%S",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_700_000_000),
    ),
    (
        &[
            "2023111422",
            "-format",
            "%Y%m%d%H",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_699_999_200),
    ),
    (
        &["231114", "-format", "%y%m%d", "-gmt", "1", "-base", "0"],
        Ok(1_699_920_000),
    ),
    (
        &["38", "-format", "%y", "-gmt", "1", "-base", "0"],
        Ok(-1_009_843_200),
    ),
    (
        &["37", "-format", "%y", "-gmt", "1", "-base", "0"],
        Ok(2_114_380_800),
    ),
    (
        &["19 38", "-format", "%C %y", "-gmt", "1", "-base", "0"],
        Ok(-1_009_843_200),
    ),
    (
        &["19", "-format", "%C", "-gmt", "1", "-base", "1700000000"],
        Ok(1_699_920_000),
    ),
    (
        &[
            "Nov 14 2023",
            "-format",
            "%b %d %Y",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_699_920_000),
    ),
    (
        &[
            "november 14 2023",
            "-format",
            "%B %d %Y",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_699_920_000),
    ),
    (
        &[
            "Ju 14 2023",
            "-format",
            "%b %d %Y",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &[
            "Jun 14 2023",
            "-format",
            "%h %e %Y",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_686_700_800),
    ),
    (
        &[
            "Foo 14 2023",
            "-format",
            "%b %d %Y",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &[
            "Nov14 2023",
            "-format",
            "%b%d %Y",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_699_920_000),
    ),
    (
        &["xyz", "-format", "%Y", "-gmt", "1", "-base", "0"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &[
            "2023-13-01",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "unable to convert input string: invalid month",
            "CLOCK invInpStr month",
        )),
    ),
    (
        &[
            "2023-13-01",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
            "-validate",
            "0",
        ],
        Ok(1_704_067_200),
    ),
    (
        &[
            "2023-02-29",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "unable to convert input string: invalid day",
            "CLOCK invInpStr day",
        )),
    ),
    (
        &[
            "2024-02-29",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_709_164_800),
    ),
    (
        &[
            "1900-02-29",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "unable to convert input string: invalid day",
            "CLOCK invInpStr day",
        )),
    ),
    (
        &[
            "1500-02-29",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-14_825_894_400),
    ),
    (
        &[
            "1582-10-10",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-12_218_860_800),
    ),
    (
        &[
            "1752-09-10",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-6_856_617_600),
    ),
    (
        &[
            "1752-09-14",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-6_857_222_400),
    ),
    (
        &[
            "0001-01-01",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-62_135_769_600),
    ),
    (
        &[
            "0000-01-01",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-62_167_392_000),
    ),
    (
        &[
            "0001-01-01 B.C.E.",
            "-format",
            "%Y-%m-%d %EE",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-62_167_392_000),
    ),
    (
        &[
            "0044-03-15 bc",
            "-format",
            "%Y-%m-%d %EE",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["2023 c.e.", "-format", "%Y %EE", "-gmt", "1", "-base", "0"],
        Ok(1_672_531_200),
    ),
    (
        &[
            "9999-12-31",
            "-format",
            "%Y-%m-%d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(253_402_214_400),
    ),
    (
        &["2023 366", "-format", "%Y %j", "-gmt", "1", "-base", "0"],
        Err((
            "unable to convert input string: invalid day of year",
            "CLOCK invInpStr {day of year}",
        )),
    ),
    (
        &["2024 366", "-format", "%Y %j", "-gmt", "1", "-base", "0"],
        Ok(1_735_603_200),
    ),
    (
        &[
            "0001 366",
            "-format",
            "%Y %j",
            "-gmt",
            "1",
            "-base",
            "0",
            "-validate",
            "0",
        ],
        Ok(-62_104_233_600),
    ),
    (
        &["2023 0", "-format", "%Y %j", "-gmt", "1", "-base", "0"],
        Err((
            "unable to convert input string: invalid day of year",
            "CLOCK invInpStr {day of year}",
        )),
    ),
    (
        &[
            "2023-02-01 032",
            "-format",
            "%Y-%m-%d %j",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_675_209_600),
    ),
    (
        &[
            "2023-02-02 032",
            "-format",
            "%Y-%m-%d %j",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "unable to convert input string: ambiguous day",
            "CLOCK invInpStr day",
        )),
    ),
    (
        &[
            "2023 032 05",
            "-format",
            "%Y %j %d",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_675_209_600),
    ),
    (
        &[
            "2023-W01-1",
            "-format",
            "%G-W%V-%u",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_672_617_600),
    ),
    (
        &[
            "2023-W53-1",
            "-format",
            "%G-W%V-%u",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_704_067_200),
    ),
    (
        &[
            "2020 2021-W01-1",
            "-format",
            "%Y %G-W%V-%u",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "unable to convert input string: ambiguous year",
            "CLOCK invInpStr year",
        )),
    ),
    (
        &[
            "2021 2021-W01-1",
            "-format",
            "%Y %G-W%V-%u",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_609_718_400),
    ),
    (
        &[
            "2021-01-04 Tue",
            "-format",
            "%Y-%m-%d %a",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "unable to convert input string: invalid day of week",
            "CLOCK invInpStr {day of week}",
        )),
    ),
    (
        &[
            "2021-01-04 Mon",
            "-format",
            "%Y-%m-%d %a",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_609_718_400),
    ),
    (
        &[
            "2021-01-04 Tue",
            "-format",
            "%Y-%m-%d %a",
            "-gmt",
            "1",
            "-base",
            "0",
            "-validate",
            "0",
        ],
        Ok(1_609_718_400),
    ),
    (
        &["W05", "-format", "W%V", "-gmt", "1", "-base", "1700000000"],
        Ok(1_675_123_200),
    ),
    (
        &[
            "2023 W05",
            "-format",
            "%Y W%V",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_675_123_200),
    ),
    (
        &["24:00", "-format", "%H:%M", "-gmt", "1", "-base", "0"],
        Ok(86_400),
    ),
    (
        &["24:01", "-format", "%H:%M", "-gmt", "1", "-base", "0"],
        Err((
            "unable to convert input string: invalid time",
            "CLOCK invInpStr time",
        )),
    ),
    (
        &["25:00", "-format", "%H:%M", "-gmt", "1", "-base", "0"],
        Err((
            "unable to convert input string: invalid time (hour)",
            "CLOCK invInpStr hour",
        )),
    ),
    (
        &[
            "25:00",
            "-format",
            "%H:%M",
            "-gmt",
            "1",
            "-base",
            "0",
            "-validate",
            "0",
        ],
        Ok(90_000),
    ),
    (
        &["23:60", "-format", "%H:%M", "-gmt", "1", "-base", "0"],
        Err((
            "unable to convert input string: invalid time (minutes)",
            "CLOCK invInpStr minutes",
        )),
    ),
    (
        &["23:59:60", "-format", "%H:%M:%S", "-gmt", "1", "-base", "0"],
        Err((
            "unable to convert input string: invalid time",
            "CLOCK invInpStr seconds",
        )),
    ),
    (
        &[
            "Thu 24:00",
            "-format",
            "%a %H:%M",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(86_400),
    ),
    (
        &[
            "Wed 24:00",
            "-format",
            "%a %H:%M",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(0),
    ),
    (
        &["7:5:3", "-format", "%H:%M:%S", "-gmt", "1", "-base", "0"],
        Ok(25_503),
    ),
    (
        &["  7:05", "-format", "%H:%M", "-gmt", "1", "-base", "0"],
        Ok(25_500),
    ),
    (
        &["7:05  ", "-format", "%H:%M", "-gmt", "1", "-base", "0"],
        Ok(25_500),
    ),
    (
        &["7:05", "-format", "%H:%M ", "-gmt", "1", "-base", "0"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["7:05 ", "-format", "%H:%M ", "-gmt", "1", "-base", "0"],
        Ok(25_500),
    ),
    (
        &["7 :05", "-format", "%H:%M", "-gmt", "1", "-base", "0"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["7   05", "-format", "%H %M", "-gmt", "1", "-base", "0"],
        Ok(25_500),
    ),
    (
        &["705", "-format", "%H %M", "-gmt", "1", "-base", "0"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["7\t05", "-format", "%H%t%M", "-gmt", "1", "-base", "0"],
        Ok(25_500),
    ),
    (
        &["7\n05", "-format", "%H%n%M", "-gmt", "1", "-base", "0"],
        Ok(25_500),
    ),
    (
        &["7 05", "-format", "%H%n%M", "-gmt", "1", "-base", "0"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["T7", "-format", "t%H", "-gmt", "1", "-base", "0"],
        Ok(25_200),
    ),
    (
        &["at 7", "-format", "AT %H", "-gmt", "1", "-base", "0"],
        Ok(25_200),
    ),
    (
        &["100%", "-format", "%H0%%", "-gmt", "1", "-base", "0"],
        Ok(36_000),
    ),
    (&["%q", "-format", "%q", "-gmt", "1", "-base", "0"], Ok(0)),
    (
        &["%EC23", "-format", "%EY", "-gmt", "1", "-base", "0"],
        Ok(0),
    ),
    (
        &["05", "-format", "%Od", "-gmt", "1", "-base", "1700000000"],
        Ok(1_699_142_400),
    ),
    (
        &["5", "-format", "%Od", "-gmt", "1", "-base", "1700000000"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["03", "-format", "%Ou", "-gmt", "1", "-base", "0"],
        Ok(-86_400),
    ),
    (
        &["03x", "-format", "%Ou", "-gmt", "1", "-base", "0"],
        Ok(-86_400),
    ),
    (
        &[
            "11 14 23",
            "-format",
            "%Om %Od %Oy",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_699_920_000),
    ),
    (
        &[
            "10 20 30",
            "-format",
            "%OH %OM %OS",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(37_230),
    ),
    (
        &["12", "-format", "%U", "-gmt", "1", "-base", "0"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["2023 12", "-format", "%Y %W", "-gmt", "1", "-base", "0"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["11/14/2023", "-format", "%D", "-gmt", "1", "-base", "0"],
        Ok(1_699_920_000),
    ),
    (
        &["11/14/2023", "-format", "%x", "-gmt", "1", "-base", "0"],
        Ok(1_699_920_000),
    ),
    (
        &[
            "22:13:20",
            "-format",
            "%T",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_700_000_000),
    ),
    (
        &["22:13", "-format", "%R", "-gmt", "1", "-base", "1700000000"],
        Ok(1_699_999_980),
    ),
    (
        &[
            "10:13:20 pm",
            "-format",
            "%r",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_700_000_000),
    ),
    (
        &[
            "22:13:20",
            "-format",
            "%X",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_700_000_000),
    ),
    (
        &[
            "Tue Nov 14 22:13:20 2023",
            "-format",
            "%c",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_700_000_000),
    ),
    (
        &[
            "Tue Nov 14 22:13:20 GMT 2023",
            "-format",
            "%a %b %d %H:%M:%S %Z %Y",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_700_000_000),
    ),
    (
        &[
            "Tue Nov 14 22:13:20 GMT 2023",
            "-format",
            "%+",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_700_000_000),
    ),
    (
        &[
            "Stardate 77870.5",
            "-format",
            "%Q",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_700_049_600),
    ),
    (
        &["x", "-format", "x", "-base", "1700000000", "-gmt", "1"],
        Ok(1_699_920_000),
    ),
    (
        &["", "-format", "", "-base", "1700000000", "-gmt", "1"],
        Ok(1_699_920_000),
    ),
    (
        &["", "-format", "%H", "-base", "1700000000", "-gmt", "1"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["", "-format", "%z", "-base", "1700000000", "-gmt", "1"],
        Ok(1_699_920_000),
    ),
    (
        &[
            "2024-03-10 02:30",
            "-format",
            "%Y-%m-%d %H:%M",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
        ],
        Err((
            "unable to convert input string: invalid time (does not exist in this time-zone)",
            "CLOCK invInpStr out-of-time",
        )),
    ),
    (
        &[
            "2024-03-10 02:30",
            "-format",
            "%Y-%m-%d %H:%M",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
            "-validate",
            "0",
        ],
        Ok(1_710_055_800),
    ),
    (
        &[
            "2024-11-03 01:30",
            "-format",
            "%Y-%m-%d %H:%M",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
        ],
        Ok(1_730_611_800),
    ),
    (
        &[
            "2024-03-10",
            "-format",
            "%Y-%m-%d",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
        ],
        Ok(1_710_046_800),
    ),
    (
        &[
            "02:30",
            "-format",
            "%H:%M",
            "-timezone",
            ":America/New_York",
            "-base",
            "1710054000",
        ],
        Err((
            "unable to convert input string: invalid time (does not exist in this time-zone)",
            "CLOCK invInpStr out-of-time",
        )),
    ),
    (
        &[
            "1 1 1",
            "-format",
            "%d %m %Y",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
        ],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &[
            "1 1 1",
            "-format",
            "%d %m %Y",
            "-timezone",
            ":Europe/London",
            "-base",
            "0",
        ],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &[
            "10",
            "-format",
            "%d",
            "-base",
            "0x00EFFFFFFFFFFFFF",
            "-gmt",
            "1",
        ],
        Ok(67_553_994_409_747_200),
    ),
    (
        &[
            "10",
            "-format",
            "%d",
            "-base",
            "-0x00EFFFFFFFFFFFFF",
            "-gmt",
            "1",
        ],
        Ok(-67_553_994_411_734_400),
    ),
    (
        &[
            "12",
            "-format",
            "%H",
            "-base",
            "0x00EFFFFFFFFFFFFF",
            "-gmt",
            "1",
        ],
        Ok(67_553_994_410_568_000),
    ),
    (
        &[
            "Mon",
            "-format",
            "%a",
            "-base",
            "-0x00EFFFFFFFFFFFFF",
            "-gmt",
            "1",
        ],
        Ok(-67_553_994_411_043_200),
    ),
    (
        &["1", "-format", "%d", "-base", "-62135596800", "-gmt", "1"],
        Ok(-62_135_769_600),
    ),
    (
        &["1", "-format", "%d", "-base", "-62135596801", "-gmt", "1"],
        Ok(-62_135_769_600),
    ),
    (
        &[
            "2000",
            "-format",
            "%Y",
            "-base",
            "-62135596801",
            "-gmt",
            "1",
        ],
        Ok(946_771_200),
    ),
    (
        &["15", "-format", "%d", "-base", "-12219292800", "-gmt", "1"],
        Ok(-12_218_428_800),
    ),
    (
        &["4", "-format", "%d", "-base", "-12219292800", "-gmt", "1"],
        Ok(-12_219_379_200),
    ),
    (
        &["Mon", "-format", "%a", "-base", "-62135596801", "-gmt", "1"],
        Ok(1_009_756_800),
    ),
    (
        &["0001 1", "-format", "%G %V", "-base", "0", "-gmt", "1"],
        Ok(-62_135_337_600),
    ),
    (
        &["1 2023", "-format", "%u %G", "-base", "0", "-gmt", "1"],
        Ok(1_672_617_600),
    ),
    (
        &["99999999999", "-format", "%Y", "-base", "0", "-gmt", "1"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["9999999999", "-format", "%j", "-base", "0", "-gmt", "1"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &[
            "2023 12 31 23 59 59",
            "-format",
            "%Y %m %d %H %M %S",
            "-timezone",
            "+05:30",
            "-base",
            "0",
        ],
        Ok(1_704_047_399),
    ),
    (
        &[
            "2023 12 31 23 59 59",
            "-format",
            "%Y %m %d %H %M %S",
            "-timezone",
            "-0800",
            "-base",
            "0",
        ],
        Ok(1_704_095_999),
    ),
    (
        &[
            "Tuesday, 14 November 2023",
            "-format",
            "%A, %d %B %Y",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_699_920_000),
    ),
    (
        &[
            "TUE 14 NOV 2023",
            "-format",
            "%a %d %b %Y",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_699_920_000),
    ),
    (
        &[
            "2023-11-14 a.d.",
            "-format",
            "%Y-%m-%d %EE",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_699_920_000),
    ),
    (
        &["45", "-format", "%Ey", "-gmt", "1", "-base", "1700000000"],
        Ok(1_699_920_000),
    ),
    (
        &[
            "+2440587",
            "-format",
            "%J",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(-86_400),
    ),
    (
        &[
            "1 1",
            "-format",
            "%m %d",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_672_531_200),
    ),
    (
        &["Jan", "-format", "%b", "-gmt", "1", "-base", "1700000000"],
        Ok(1_673_654_400),
    ),
    (
        &["2023", "-format", "%Y", "-gmt", "1", "-base", "1700000000"],
        Ok(1_699_920_000),
    ),
    (
        &[
            "1 2023",
            "-format",
            "%j %Y",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_672_531_200),
    ),
    (
        &[
            "2023-11-14 3",
            "-format",
            "%Y-%m-%d %u",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Err((
            "unable to convert input string: invalid day of week",
            "CLOCK invInpStr {day of week}",
        )),
    ),
    (
        &[
            "2023-11-14 2",
            "-format",
            "%Y-%m-%d %u",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_699_920_000),
    ),
];

/// Greedy widths, zones in the input, eras, ISO weeks and DST edges, also
/// identical under tclsh 9.0.4 and 9.1.0.
const TCL90_EDGES: &[(&[&str], Expected)] = &[
    (
        &["1122023", "-format", "%d%m%Y", "-gmt", "1", "-base", "0"],
        Ok(1_676_073_600),
    ),
    (
        &["11122023", "-format", "%d%m%Y", "-gmt", "1", "-base", "0"],
        Ok(1_702_252_800),
    ),
    (
        &["202311", "-format", "%Y%m", "-gmt", "1", "-base", "0"],
        Ok(1_698_796_800),
    ),
    (
        &["20231", "-format", "%Y%m", "-gmt", "1", "-base", "0"],
        Ok(1_672_531_200),
    ),
    (
        &["2023111", "-format", "%Y%m%d", "-gmt", "1", "-base", "0"],
        Ok(1_698_796_800),
    ),
    (
        &[
            "1114",
            "-format",
            "%m%d",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_699_920_000),
    ),
    (
        &["111", "-format", "%m%d", "-gmt", "1", "-base", "1700000000"],
        Ok(1_698_796_800),
    ),
    (
        &[
            "10:00",
            "-format",
            "%Z%H:%M",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Err(("time zone \":10\" not found", "CLOCK badTimeZone :10")),
    ),
    (
        &[
            "GMT+0100 10:00",
            "-format",
            "GMT%z %H:%M",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_699_952_400),
    ),
    (
        &[
            "+01001 10:00",
            "-format",
            "%z %H:%M",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_699_952_400),
    ),
    (
        &[
            "+010000 10:00",
            "-format",
            "%z %H:%M",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_699_952_400),
    ),
    (
        &[
            "XYZQ 10:00",
            "-format",
            "%Z %H:%M",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Err(("time zone \":XYZQ\" not found", "CLOCK badTimeZone :XYZQ")),
    ),
    (
        &[
            "  2440587",
            "-format",
            "%J",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(-86_400),
    ),
    (
        &["-5", "-format", "%s", "-gmt", "1", "-base", "1700000000"],
        Ok(-5),
    ),
    (
        &["+5", "-format", "%s", "-gmt", "1", "-base", "1700000000"],
        Ok(5),
    ),
    (
        &["- 5", "-format", "%s", "-gmt", "1", "-base", "1700000000"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &[
            "9223372036854775807",
            "-format",
            "%Es",
            "-timezone",
            "+01:00",
            "-base",
            "0",
        ],
        Ok(9_223_372_036_854_772_207),
    ),
    (
        &[
            "stardate 77870.5",
            "-format",
            "%Q",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(1_700_049_600),
    ),
    (
        &[
            "stardate 1000.0",
            "-format",
            "%Q",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-725_846_400),
    ),
    (
        &["Stardate 7787", "-format", "%Q", "-gmt", "1", "-base", "0"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["Mo", "-format", "%a", "-gmt", "1", "-base", "1700000000"],
        Ok(1_699_833_600),
    ),
    (
        &["T", "-format", "%a", "-gmt", "1", "-base", "1700000000"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["S", "-format", "%a", "-gmt", "1", "-base", "1700000000"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["M", "-format", "%a", "-gmt", "1", "-base", "1700000000"],
        Ok(1_699_833_600),
    ),
    (
        &["Ma", "-format", "%b", "-gmt", "1", "-base", "1700000000"],
        Err((
            "input string does not match supplied format",
            "CLOCK badInputString",
        )),
    ),
    (
        &["Mar", "-format", "%b", "-gmt", "1", "-base", "1700000000"],
        Ok(1_678_752_000),
    ),
    (
        &["Sept", "-format", "%b", "-gmt", "1", "-base", "1700000000"],
        Ok(1_694_649_600),
    ),
    (
        &["a", "-format", "%p", "-gmt", "1", "-base", "1700000000"],
        Ok(1_699_920_000),
    ),
    (
        &[
            "10 p",
            "-format",
            "%H %p",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_699_999_200),
    ),
    (
        &[
            "Mon3",
            "-format",
            "%a%u",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_700_006_400),
    ),
    (
        &["12 PM", "-format", "%H %p", "-gmt", "1", "-base", "0"],
        Ok(43_200),
    ),
    (
        &["0 AM", "-format", "%H %p", "-gmt", "1", "-base", "0"],
        Ok(0),
    ),
    (
        &[
            "2023 b.c.e.",
            "-format",
            "%Y %EE",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-125_976_816_000),
    ),
    (
        &["0001 b.c.", "-format", "%Y %EE", "-gmt", "1", "-base", "0"],
        Ok(-62_167_392_000),
    ),
    (
        &[
            "B.C.E. 2023-W01-1",
            "-format",
            "%EE %G-W%V-%u",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(-125_977_075_200),
    ),
    (
        &["1582 288", "-format", "%Y %j", "-gmt", "1", "-base", "0"],
        Ok(-12_218_428_800),
    ),
    (
        &["1500 366", "-format", "%Y %j", "-gmt", "1", "-base", "0"],
        Ok(-14_799_456_000),
    ),
    (
        &["1700 060", "-format", "%Y %j", "-gmt", "1", "-base", "0"],
        Ok(-8_514_374_400),
    ),
    (
        &["0100 1", "-format", "%G %V", "-gmt", "1", "-base", "0"],
        Ok(-59_011_545_600),
    ),
    (
        &["05 1", "-format", "%g %V", "-gmt", "1", "-base", "0"],
        Ok(1_104_969_600),
    ),
    (
        &["40 1", "-format", "%g %V", "-gmt", "1", "-base", "0"],
        Ok(-946_512_000),
    ),
    (
        &["20 40 1", "-format", "%C %g %V", "-gmt", "1", "-base", "0"],
        Ok(2_209_334_400),
    ),
    (
        &[
            "2023 11",
            "-format",
            "%Y %m",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_699_920_000),
    ),
    (
        &[
            "2023 11 3",
            "-format",
            "%Y %m %u",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Err((
            "unable to convert input string: invalid day of week",
            "CLOCK invInpStr {day of week}",
        )),
    ),
    (
        &[
            "2023 5",
            "-format",
            "%Y %V",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_675_123_200),
    ),
    (
        &[
            "11 5",
            "-format",
            "%m %V",
            "-gmt",
            "1",
            "-base",
            "1700000000",
        ],
        Ok(1_675_123_200),
    ),
    (
        &["1", "-format", "%d", "-gmt", "1", "-base", "1700000000"],
        Ok(1_698_796_800),
    ),
    (
        &["31", "-format", "%d", "-gmt", "1", "-base", "1700000000"],
        Ok(1_701_388_800),
    ),
    (
        &[
            "31",
            "-format",
            "%d",
            "-gmt",
            "1",
            "-base",
            "1700000000",
            "-validate",
            "0",
        ],
        Ok(1_701_388_800),
    ),
    (
        &["2", "-format", "%m", "-gmt", "1", "-base", "1698710400"],
        Ok(1_677_801_600),
    ),
    (
        &[
            "2",
            "-format",
            "%m",
            "-gmt",
            "1",
            "-base",
            "1698710400",
            "-validate",
            "0",
        ],
        Ok(1_677_801_600),
    ),
    (
        &[
            "02:30",
            "-format",
            "%H:%M",
            "-timezone",
            ":America/New_York",
            "-base",
            "1710054000",
            "-validate",
            "0",
        ],
        Ok(1_710_055_800),
    ),
    (
        &[
            "2024-03-10 03:30",
            "-format",
            "%Y-%m-%d %H:%M",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
        ],
        Ok(1_710_055_800),
    ),
    (
        &[
            "2024-11-03 01:59:59",
            "-format",
            "%Y-%m-%d %H:%M:%S",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
        ],
        Ok(1_730_613_599),
    ),
    (
        &[
            "2024-11-03 02:00",
            "-format",
            "%Y-%m-%d %H:%M",
            "-timezone",
            ":America/New_York",
            "-base",
            "0",
        ],
        Ok(1_730_617_200),
    ),
    (
        &[
            "2024-07-01",
            "-format",
            "%Y-%m-%d",
            "-timezone",
            ":Europe/Paris",
            "-base",
            "0",
        ],
        Ok(1_719_784_800),
    ),
    (
        &[
            "1500-07-01",
            "-format",
            "%Y-%m-%d",
            "-timezone",
            ":Europe/Paris",
            "-base",
            "0",
        ],
        Ok(-14_815_267_761),
    ),
    (
        &[
            "1 1",
            "-format",
            "%H %Z",
            "-timezone",
            ":Europe/Paris",
            "-base",
            "0",
        ],
        Err(("time zone \":1\" not found", "CLOCK badTimeZone :1")),
    ),
    (
        &[
            "\u{e9}t\u{e9} 7",
            "-format",
            "\u{e9}t\u{e9} %H",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(25_200),
    ),
    (
        &[
            "\u{c9}T\u{c9} 7",
            "-format",
            "\u{e9}t\u{e9} %H",
            "-gmt",
            "1",
            "-base",
            "0",
        ],
        Ok(25_200),
    ),
];

#[test]
fn scan_matches_tclsh_9_0() {
    check(TclVersion::V9_0, TCL90);
    check(TclVersion::V9_0, TCL90_EDGES);
}

#[test]
fn scan_matches_tclsh_9_1() {
    check(TclVersion::V9_1, TCL90);
    check(TclVersion::V9_1, TCL90_EDGES);
}

/// Tcl 8.5 and 8.6 `clock.tcl` move a time in a DST gap past it rather than
/// refuse it; the rest of the scan is shared.
#[test]
fn releases_before_9_move_a_gap_time_past_the_gap() {
    let gap: &[&str] = &[
        "2024-03-10 02:30",
        "-format",
        "%Y-%m-%d %H:%M",
        "-timezone",
        ":America/New_York",
        "-base",
        "0",
    ];
    for release in [TclVersion::V8_5, TclVersion::V8_6] {
        check(release, &[(gap, Ok(1_710_055_800))]);
    }
}
