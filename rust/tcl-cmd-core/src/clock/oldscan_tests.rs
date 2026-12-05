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

//! `::tcl::clock::Oldscan` against tclsh 8.5.19 and 8.6.18, each called as
//! `::tcl::clock::Oldscan $text 2023 11 14` under `TZ=UTC`.

use tcl_dialect::ClockFreeScan;
use tcl_syntax::value::{ValueError, ValueOps};

use crate::clock::library_workers::oldscan;

struct TextOps;

impl ValueOps for TextOps {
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
        tcl_syntax::list::join_list(items.iter().map(String::as_str))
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
        Err(ValueError::NotBoolean(v.clone()))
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

/// The worker's result, or `error: ` and its message.
fn scan(text: &str, grammar: ClockFreeScan) -> String {
    let args = [text, "2023", "11", "14"].map(str::to_owned);
    match oldscan(&mut TextOps, &args, grammar) {
        Ok(value) => value,
        Err(error) => format!("error: {}", error.message().unwrap_or_default()),
    }
}

/// Input, tclsh 8.5.19's answer, tclsh 8.6.18's answer.
const CASES: &[(&str, &str, &str)] = &[
    ("", "{} {} {} {} {} {}", "{} {} {} {} {} {}"),
    ("   ", "{} {} {} {} {} {}", "{} {} {} {} {} {}"),
    (
        "1 jan 2020",
        "{2020 1 1} {} {} {} {} {}",
        "{2020 1 1} {} {} {} {} {}",
    ),
    (
        "Jan 1 2020",
        "{2023 1 1} 73200 {} {} {} {}",
        "{2023 1 1} 73200 {} {} {} {}",
    ),
    (
        "jan 1, 2020",
        "{2020 1 1} {} {} {} {} {}",
        "{2020 1 1} {} {} {} {} {}",
    ),
    (
        "January 1, 2020",
        "{2020 1 1} {} {} {} {} {}",
        "{2020 1 1} {} {} {} {} {}",
    ),
    (
        "1-jan-2020",
        "{2020 1 1} {} {} {} {} {}",
        "{2020 1 1} {} {} {} {} {}",
    ),
    (
        "2020-01-15",
        "{2020 1 15} {} {} {} {} {}",
        "{2020 1 15} {} {} {} {} {}",
    ),
    (
        "2020-01-15 10:20:30",
        "{2020 1 15} 37230 {} {} {} {}",
        "{2020 1 15} 37230 {} {} {} {}",
    ),
    (
        "2020-01-15T10:20:30",
        "{2020 1 15} 37230 {-420 0} {} {} {}",
        "{2020 1 15} 37230 {} {} {} {}",
    ),
    (
        "20200115T102030",
        "{2020 1 15} 37230 {} {} {} {}",
        "{2020 1 15} 37230 {} {} {} {}",
    ),
    (
        "20200115 102030",
        "{2020 1 15} 37230 {} {} {} {}",
        "{2020 1 15} 37230 {} {} {} {}",
    ),
    (
        "20200115T10:20:30",
        "{2020 1 15} 37230 {} {} {} {}",
        "{2020 1 15} 37230 {} {} {} {}",
    ),
    (
        "20200115",
        "{2020 1 15} {} {} {} {} {}",
        "{2020 1 15} {} {} {} {} {}",
    ),
    (
        "20200115 MST 102030",
        "{2020 1 15} 37230 {} {} {} {}",
        "error: ",
    ),
    (
        "2020-01-15 T 10:20:30",
        "{2020 1 15} 37230 {-420 0} {} {} {}",
        "{2020 1 15} 37230 {} {} {} {}",
    ),
    (
        "1/15/2020",
        "{2020 1 15} {} {} {} {} {}",
        "{2020 1 15} {} {} {} {} {}",
    ),
    (
        "1/15",
        "{2023 1 15} {} {} {} {} {}",
        "{2023 1 15} {} {} {} {} {}",
    ),
    (
        "01/15/20",
        "{20 1 15} {} {} {} {} {}",
        "{20 1 15} {} {} {} {} {}",
    ),
    (
        "15 Jan",
        "{2023 1 15} {} {} {} {} {}",
        "{2023 1 15} {} {} {} {} {}",
    ),
    (
        "Jan 15",
        "{2023 1 15} {} {} {} {} {}",
        "{2023 1 15} {} {} {} {} {}",
    ),
    (
        "Sept 3",
        "{2023 9 3} {} {} {} {} {}",
        "{2023 9 3} {} {} {} {} {}",
    ),
    (
        "sep. 3",
        "{2023 9 3} {} {} {} {} {}",
        "{2023 9 3} {} {} {} {} {}",
    ),
    (
        "Thu, 01 Jan 1970 00:00:00 +0000",
        "error: syntax error (characters 31-31)",
        "{1970 1 1} 0 {0 0} {} {} {}",
    ),
    (
        "Thu, 01 Jan 1970 00:00:00 GMT",
        "{1970 1 1} 0 {0 0} {} {} {}",
        "{1970 1 1} 0 {0 0} {} {} {}",
    ),
    (
        "1:00 +0500",
        "error: syntax error (characters 10-10)",
        "{} 3600 {300 0} {} {} {}",
    ),
    (
        "1:00 -0500",
        "{} 3600 {-300 0} {} {} {}",
        "{} 3600 {-300 0} {} {} {}",
    ),
    (
        "10:30:15 -0130",
        "{} 37815 {-90 0} {} {} {}",
        "{} 37815 {-90 0} {} {} {}",
    ),
    ("12:00", "{} 43200 {} {} {} {}", "{} 43200 {} {} {} {}"),
    ("12:00:00", "{} 43200 {} {} {} {}", "{} 43200 {} {} {} {}"),
    ("12:00 pm", "{} 43200 {} {} {} {}", "{} 43200 {} {} {} {}"),
    ("12:00 am", "{} 0 {} {} {} {}", "{} 0 {} {} {} {}"),
    ("12 am", "{} 0 {} {} {} {}", "{} 0 {} {} {} {}"),
    ("12 pm", "{} 43200 {} {} {} {}", "{} 43200 {} {} {} {}"),
    ("3pm", "{} 54000 {} {} {} {}", "{} 54000 {} {} {} {}"),
    ("3 p.m.", "{} 54000 {} {} {} {}", "{} 54000 {} {} {} {}"),
    ("3:15 a.m.", "{} 11700 {} {} {} {}", "{} 11700 {} {} {} {}"),
    ("13:00 pm", "{} -1 {} {} {} {}", "{} 46800 {} {} {} {}"),
    ("25:00", "{} -1 {} {} {} {}", "{} 90000 {} {} {} {}"),
    ("0:00 am", "{} -1 {} {} {} {}", "{} 0 {} {} {} {}"),
    ("12:61", "{} -1 {} {} {} {}", "{} 46860 {} {} {} {}"),
    ("12:30:61", "{} -1 {} {} {} {}", "{} 45061 {} {} {} {}"),
    (
        "noon",
        "error: syntax error (characters 0-3)",
        "error: syntax error (characters 0-3)",
    ),
    (
        "midnight",
        "error: syntax error (characters 0-7)",
        "error: syntax error (characters 0-7)",
    ),
    ("now", "{} {} {} {0 0 0} {} {}", "{} {} {} {0 0 0} {} {}"),
    ("today", "{} {} {} {0 0 0} {} {}", "{} {} {} {0 0 0} {} {}"),
    (
        "tomorrow",
        "{} {} {} {0 1 0} {} {}",
        "{} {} {} {0 1 0} {} {}",
    ),
    (
        "yesterday",
        "{} {} {} {0 -1 0} {} {}",
        "{} {} {} {0 -1 0} {} {}",
    ),
    (
        "epoch",
        "{1970 1 1} {} {} {} {} {}",
        "{1970 1 1} {} {} {} {} {}",
    ),
    ("1 day", "{} {} {} {0 1 0} {} {}", "{} {} {} {0 1 0} {} {}"),
    (
        "2 days ago",
        "{} {} {} {0 -2 0} {} {}",
        "{} {} {} {0 -2 0} {} {}",
    ),
    (
        "+2 days",
        "{} {} {} {0 2 0} {} {}",
        "{} {} {} {0 2 0} {} {}",
    ),
    (
        "-3 weeks",
        "{} {} {} {0 -21 0} {} {}",
        "{} {} {} {0 -21 0} {} {}",
    ),
    (
        "3 fortnights",
        "{} {} {} {0 42 0} {} {}",
        "{} {} {} {0 42 0} {} {}",
    ),
    (
        "1 year 2 months",
        "{} {} {} {14 0 0} {} {}",
        "{} {} {} {14 0 0} {} {}",
    ),
    (
        "next week",
        "{} {} {} {0 7 0} {} {}",
        "{} {} {} {0 7 0} {} {}",
    ),
    (
        "next month",
        "{} {} {} {1 0 0} {} {}",
        "{} {} {} {1 0 0} {} {}",
    ),
    (
        "last month",
        "{} {} {} {-1 0 0} {} {}",
        "{} {} {} {-1 0 0} {} {}",
    ),
    (
        "last year",
        "{} {} {} {-12 0 0} {} {}",
        "{} {} {} {-12 0 0} {} {}",
    ),
    (
        "next 2 days",
        "{} {} {} {0 2 0} {} {}",
        "{} {} {} {0 2 0} {} {}",
    ),
    (
        "this week",
        "error: syntax error (characters 0-3)",
        "error: syntax error (characters 0-3)",
    ),
    (
        "5 hours ago",
        "{} {} {} {0 0 -18000} {} {}",
        "{} {} {} {0 0 -18000} {} {}",
    ),
    (
        "10 min",
        "{} {} {} {0 0 600} {} {}",
        "{} {} {} {0 0 600} {} {}",
    ),
    (
        "30 secs",
        "{} {} {} {0 0 30} {} {}",
        "{} {} {} {0 0 30} {} {}",
    ),
    (
        "1 hour 30 minutes",
        "{} {} {} {0 0 5400} {} {}",
        "{} {} {} {0 0 5400} {} {}",
    ),
    ("monday", "{} {} {} {} {1 1} {}", "{} {} {} {} {1 1} {}"),
    ("Monday,", "{} {} {} {} {1 1} {}", "{} {} {} {} {1 1} {}"),
    (
        "next monday",
        "{} {} {} {} {2 1} {}",
        "{} {} {} {} {2 1} {}",
    ),
    (
        "last monday",
        "{} {} {} {} {-1 1} {}",
        "{} {} {} {} {-1 1} {}",
    ),
    ("2 tuesday", "{} {} {} {} {2 2} {}", "{} {} {} {} {2 2} {}"),
    ("+1 friday", "{} {} {} {} {1 5} {}", "{} {} {} {} {1 5} {}"),
    ("-1 sat", "{} {} {} {} {-1 6} {}", "{} {} {} {} {-1 6} {}"),
    ("thurs", "{} {} {} {} {1 4} {}", "{} {} {} {} {1 4} {}"),
    ("tues", "{} {} {} {} {1 2} {}", "{} {} {} {} {1 2} {}"),
    ("wednes", "{} {} {} {} {1 3} {}", "{} {} {} {} {1 3} {}"),
    (
        "next january",
        "{} {} {} {} {} {1 1}",
        "{} {} {} {} {} {1 1}",
    ),
    (
        "next 2 march",
        "{} {} {} {} {} {2 3}",
        "{} {} {} {} {} {2 3}",
    ),
    (
        "1 jan 2020 next jan",
        "{2020 1 1} {} {} {} {} {1 1}",
        "{2020 1 1} {} {} {} {} {1 1}",
    ),
    ("gmt", "{} {} {0 0} {} {} {}", "{} {} {0 0} {} {} {}"),
    ("utc", "{} {} {0 0} {} {} {}", "{} {} {0 0} {} {} {}"),
    ("est", "{} {} {-300 0} {} {} {}", "{} {} {-300 0} {} {} {}"),
    ("edt", "{} {} {-300 1} {} {} {}", "{} {} {-300 1} {} {} {}"),
    (
        "EST DST",
        "{} {} {-300 1} {} {} {}",
        "{} {} {-300 1} {} {} {}",
    ),
    ("pdt", "{} {} {-480 1} {} {} {}", "{} {} {-480 1} {} {} {}"),
    ("cest", "{} {} {60 1} {} {} {}", "{} {} {60 1} {} {} {}"),
    (
        "akst",
        "error: syntax error (characters 0-3)",
        "{} {} {-540 0} {} {} {}",
    ),
    ("ist", "{} {} {330 0} {} {} {}", "{} {} {300 0} {} {} {}"),
    ("nzdt", "{} {} {720 1} {} {} {}", "{} {} {720 1} {} {} {}"),
    ("z", "{} {} {0 0} {} {} {}", "{} {} {0 0} {} {} {}"),
    ("Z", "{} {} {0 0} {} {} {}", "{} {} {0 0} {} {} {}"),
    ("a", "{} {} {60 0} {} {} {}", "{} {} {60 0} {} {} {}"),
    (
        "j",
        "error: syntax error (characters 0-0)",
        "error: syntax error (characters 0-0)",
    ),
    ("x", "{} {} {-660 0} {} {} {}", "{} {} {-660 0} {} {} {}"),
    ("T", "{} {} {-420 0} {} {} {}", "{} {} {-420 0} {} {} {}"),
    (
        "1 jan 2020 10:00 est",
        "{2020 1 1} 36000 {-300 0} {} {} {}",
        "{2020 1 1} 36000 {-300 0} {} {} {}",
    ),
    (
        "1 jan 2020 10:00 a",
        "{2020 1 1} 36000 {60 0} {} {} {}",
        "{2020 1 1} 36000 {60 0} {} {} {}",
    ),
    (
        "1 jan 2020 10:00 z",
        "{2020 1 1} 36000 {0 0} {} {} {}",
        "{2020 1 1} 36000 {0 0} {} {} {}",
    ),
    (
        "10:00 utc 1 jan 2020",
        "{2020 1 1} 36000 {0 0} {} {} {}",
        "{2020 1 1} 36000 {0 0} {} {} {}",
    ),
    (
        "1 jan 2020 10:00:00 +0100",
        "error: syntax error (characters 25-25)",
        "{2020 1 1} 36000 {60 0} {} {} {}",
    ),
    (
        "10:00 +0100",
        "error: syntax error (characters 11-11)",
        "{} 36000 {60 0} {} {} {}",
    ),
    (
        "+0100",
        "error: syntax error (characters 5-5)",
        "{} {} {60 0} {} {} {}",
    ),
    (
        "-0130",
        "error: syntax error (characters 5-5)",
        "{} {} {-90 0} {} {} {}",
    ),
    (
        "+1300",
        "error: syntax error (characters 5-5)",
        "{} {} {780 0} {} {} {}",
    ),
    (
        "+ 0100",
        "error: syntax error (characters 6-6)",
        "{} {} {60 0} {} {} {}",
    ),
    (
        "-",
        "error: syntax error (characters 1-1)",
        "error: syntax error (characters 1-1)",
    ),
    (
        "+",
        "error: syntax error (characters 1-1)",
        "error: syntax error (characters 1-1)",
    ),
    ("1234", "{} 45240 {} {} {} {}", "{} 45240 {} {} {} {}"),
    ("12", "{} 43200 {} {} {} {}", "{} 43200 {} {} {} {}"),
    ("123", "{} 4980 {} {} {} {}", "{} 4980 {} {} {} {}"),
    ("12345", "{} -1 {} {} {} {}", "{} 445500 {} {} {} {}"),
    (
        "123456",
        "{12 34 56} {} {} {} {} {}",
        "{12 34 56} {} {} {} {} {}",
    ),
    (
        "1234567",
        "{123 45 67} {} {} {} {} {}",
        "{123 45 67} {} {} {} {} {}",
    ),
    ("2020", "{} 73200 {} {} {} {}", "{} 73200 {} {} {} {}"),
    (
        "1 jan 2020 1234",
        "{2020 1 1} 45240 {} {} {} {}",
        "{2020 1 1} 45240 {} {} {} {}",
    ),
    (
        "1 jan 2020 10:00 2021",
        "{2021 1 1} 36000 {} {} {} {}",
        "{2021 1 1} 36000 {} {} {} {}",
    ),
    (
        "10:00 1 jan 2020 2021",
        "{2021 1 1} 36000 {} {} {} {}",
        "{2021 1 1} 36000 {} {} {} {}",
    ),
    (
        "1 jan 2020 10:00 2021 1 day",
        "{2021 1 1} 36000 {} {0 1 0} {} {}",
        "{2021 1 1} 36000 {} {0 1 0} {} {}",
    ),
    (
        "1 jan 2020 12 1234",
        "{1234 1 1} 720 {} {} {} {}",
        "{1234 1 1} 720 {} {} {} {}",
    ),
    (
        "1999 12:00",
        "error: more than one time of day in string",
        "error: more than one time of day in string",
    ),
    (
        "stardate 12345.6",
        "{1958 1 1} 0 {} {0 125 51840} {} {}",
        "{1958 1 1} 0 {} {0 125 51840} {} {}",
    ),
    (
        "stardate 8000.5",
        "{1954 1 1} 0 {} {0 0 43200} {} {}",
        "{1954 1 1} 0 {} {0 0 43200} {} {}",
    ),
    (
        "stardate 12.3",
        "{1946 1 1} 0 {} {0 4 25920} {} {}",
        "{1946 1 1} 0 {} {0 4 25920} {} {}",
    ),
    (
        "2020-W05-3",
        "error: syntax error (characters 5-5)",
        "error: syntax error (characters 5-5)",
    ),
    (
        "Jan 5 1999 12:00:00 GMT",
        "error: more than one time of day in string",
        "error: more than one time of day in string",
    ),
    (
        "1 jan 2020 2 feb 2021",
        "error: more than one date in string",
        "error: more than one date in string",
    ),
    (
        "10:00 11:00",
        "error: more than one time of day in string",
        "error: more than one time of day in string",
    ),
    (
        "est pst",
        "error: more than one time zone in string",
        "error: more than one time zone in string",
    ),
    (
        "monday tuesday",
        "error: more than one weekday in string",
        "error: more than one weekday in string",
    ),
    (
        "next jan next feb",
        "error: more than one ordinal month in string",
        "error: more than one ordinal month in string",
    ),
    (
        "junk",
        "error: syntax error (characters 0-3)",
        "error: syntax error (characters 0-3)",
    ),
    (
        "1 jan junk",
        "error: syntax error (characters 5-9)",
        "error: syntax error (characters 5-9)",
    ),
    (
        "foo bar",
        "error: syntax error (characters 0-2)",
        "error: syntax error (characters 0-2)",
    ),
    (
        "1 jan 2020 !",
        "error: syntax error (characters 10-11)",
        "error: syntax error (characters 10-11)",
    ),
    (
        "1 jan 2020 (comment) 10:00",
        "{2020 1 1} 36000 {} {} {} {}",
        "{2020 1 1} 36000 {} {} {} {}",
    ),
    (
        "(comment) 1 jan",
        "{2023 1 1} {} {} {} {} {}",
        "{2023 1 1} {} {} {} {} {}",
    ),
    (
        "(nested (paren)) 1 jan",
        "{2023 1 1} {} {} {} {} {}",
        "{2023 1 1} {} {} {} {} {}",
    ),
    ("(unterminated", "{} {} {} {} {} {}", "{} {} {} {} {} {}"),
    (
        "1 jan (unterminated",
        "{2023 1 1} {} {} {} {} {}",
        "{2023 1 1} {} {} {} {} {}",
    ),
    (
        "1 jan 2020 é",
        "{2020 1 1} {} {} {} {} {}",
        "{2020 1 1} {} {} {} {} {}",
    ),
    ("é", "{} {} {} {} {} {}", "{} {} {} {} {} {}"),
    (
        "1 jan 2020 (é) 10:00",
        "{2020 1 1} 36000 {} {} {} {}",
        "{2020 1 1} 36000 {} {} {} {}",
    ),
    (
        "99999999999999999999",
        "{-908219384 19 19} {} {} {} {} {}",
        "{-908219384 19 19} {} {} {} {} {}",
    ),
    (
        "1 jan 99999999999",
        "error: more than one date in string",
        "error: more than one date in string",
    ),
    (
        "4294967296 day",
        "{429496 72 96} {} {} {0 1 0} {} {}",
        "{429496 72 96} {} {} {0 1 0} {} {}",
    ),
    (
        "2147483648 seconds",
        "{214748 36 48} {} {} {0 0 1} {} {}",
        "{214748 36 48} {} {} {0 0 1} {} {}",
    ),
    (
        "99999999999 seconds",
        "{9999999 99 99} {} {} {0 0 1} {} {}",
        "{9999999 99 99} {} {} {0 0 1} {} {}",
    ),
    (
        "1000000 days",
        "{100 0 0} {} {} {0 1 0} {} {}",
        "{100 0 0} {} {} {0 1 0} {} {}",
    ),
    (
        "1 jan 2020 abcdefghijklmnopqrstuvwxyz",
        "error: syntax error (characters 10-36)",
        "error: syntax error (characters 10-36)",
    ),
    (
        "JANUARY 1 2020",
        "{2023 1 1} 73200 {} {} {} {}",
        "{2023 1 1} 73200 {} {} {} {}",
    ),
    (
        "jan. 1 2020",
        "{2023 1 1} 73200 {} {} {} {}",
        "{2023 1 1} 73200 {} {} {} {}",
    ),
    ("mon.", "{} {} {} {} {1 1} {}", "{} {} {} {} {1 1} {}"),
    (
        "Jan,",
        "error: syntax error (characters 3-3)",
        "error: syntax error (characters 3-3)",
    ),
    (
        "1,",
        "error: syntax error (characters 1-1)",
        "error: syntax error (characters 1-1)",
    ),
    (
        "1:",
        "error: syntax error (characters 2-2)",
        "error: syntax error (characters 2-2)",
    ),
    (
        "1:2:",
        "error: syntax error (characters 4-4)",
        "error: syntax error (characters 4-4)",
    ),
    (
        "1:2:3:4",
        "error: syntax error (characters 5-5)",
        "error: syntax error (characters 5-5)",
    ),
    (
        "1/2/3/4",
        "error: syntax error (characters 5-5)",
        "error: syntax error (characters 5-5)",
    ),
    ("1-2-3", "{1 2 3} {} {} {} {} {}", "{1 2 3} {} {} {} {} {}"),
    (
        "1-2",
        "error: syntax error (characters 3-3)",
        "error: syntax error (characters 3-3)",
    ),
    (
        "1--2",
        "error: syntax error (characters 2-2)",
        "error: syntax error (characters 2-2)",
    ),
    (
        "2020-jan-01",
        "{1 1 2020} {} {} {} {} {}",
        "{1 1 2020} {} {} {} {} {}",
    ),
    (
        "2020-01-15 10:20",
        "{2020 1 15} 37200 {} {} {} {}",
        "{2020 1 15} 37200 {} {} {} {}",
    ),
    (
        "6 months ago",
        "{} {} {} {-6 0 0} {} {}",
        "{} {} {} {-6 0 0} {} {}",
    ),
    (
        "1 month ago 2 days",
        "{} {} {} {-1 2 0} {} {}",
        "{} {} {} {-1 2 0} {} {}",
    ),
    (
        "2 days ago ago",
        "error: syntax error (characters 10-13)",
        "error: syntax error (characters 10-13)",
    ),
    (
        "ago",
        "error: syntax error (characters 0-2)",
        "error: syntax error (characters 0-2)",
    ),
    (
        "next",
        "error: syntax error (characters 4-4)",
        "error: syntax error (characters 4-4)",
    ),
    (
        "this",
        "error: syntax error (characters 0-3)",
        "error: syntax error (characters 0-3)",
    ),
    ("day", "{} {} {} {0 1 0} {} {}", "{} {} {} {0 1 0} {} {}"),
    ("days", "{} {} {} {0 1 0} {} {}", "{} {} {} {0 1 0} {} {}"),
    (
        "seconds",
        "{} {} {} {0 0 1} {} {}",
        "{} {} {} {0 0 1} {} {}",
    ),
    ("s", "{} {} {-360 0} {} {} {}", "{} {} {-360 0} {} {} {}"),
    (
        "hours",
        "{} {} {} {0 0 3600} {} {}",
        "{} {} {} {0 0 3600} {} {}",
    ),
    (
        "1.5 hours",
        "error: syntax error (characters 1-1)",
        "error: syntax error (characters 1-1)",
    ),
    (
        "1 jan 2020.",
        "error: syntax error (characters 10-10)",
        "error: syntax error (characters 10-10)",
    ),
    (
        "in 3 days",
        "error: syntax error (characters 0-1)",
        "error: syntax error (characters 0-1)",
    ),
    ("12:30pm", "{} 45000 {} {} {} {}", "{} 45000 {} {} {} {}"),
    ("12:30PM", "{} 45000 {} {} {} {}", "{} 45000 {} {} {} {}"),
    ("12:30 p.m.", "{} 45000 {} {} {} {}", "{} 45000 {} {} {} {}"),
    ("12:30 P.M.", "{} 45000 {} {} {} {}", "{} 45000 {} {} {} {}"),
    ("12:30:45pm", "{} 45045 {} {} {} {}", "{} 45045 {} {} {} {}"),
    (
        "3 a.m",
        "error: syntax error (characters 1-4)",
        "error: syntax error (characters 1-4)",
    ),
    (
        "e.s.t.",
        "{} {} {-300 0} {} {} {}",
        "{} {} {-300 0} {} {} {}",
    ),
    (
        "n.z.d.t",
        "{} {} {720 1} {} {} {}",
        "{} {} {720 1} {} {} {}",
    ),
    (
        "10:00 -0500 est",
        "error: more than one time zone in string",
        "error: more than one time zone in string",
    ),
    (
        "20200115 T 102030",
        "{2020 1 15} 37230 {} {} {} {}",
        "{2020 1 15} 37230 {} {} {} {}",
    ),
    ("20200115 GMT 102030", "error: ", "error: "),
    (
        "20200115 t 10:20:30",
        "{2020 1 15} 37230 {} {} {} {}",
        "{2020 1 15} 37230 {} {} {} {}",
    ),
    (
        "2020-01-15 MST 10:20:30",
        "{2020 1 15} 37230 {-420 0} {} {} {}",
        "error: ",
    ),
    (
        "10:30 -05",
        "{} 37800 {-5 0} {} {} {}",
        "{} 37800 {-5 0} {} {} {}",
    ),
    (
        "10:30:15 -5",
        "{} 37815 {-5 0} {} {} {}",
        "{} 37815 {-5 0} {} {} {}",
    ),
    (
        "1 jan 2020 10:00:00 -0500",
        "{2020 1 1} 36000 {-300 0} {} {} {}",
        "{2020 1 1} 36000 {-300 0} {} {} {}",
    ),
    (
        "gmts",
        "error: syntax error (characters 0-3)",
        "error: syntax error (characters 0-3)",
    ),
    ("zs", "{} {} {0 0} {} {} {}", "{} {} {0 0} {} {} {}"),
    ("ss", "{} {} {-360 0} {} {} {}", "{} {} {-360 0} {} {} {}"),
    (
        "1 jan 2020 (comment) !",
        "error: syntax error (characters 10-21)",
        "error: syntax error (characters 10-21)",
    ),
    (
        "20200101 mst 102030",
        "{2020 1 1} 37230 {} {} {} {}",
        "error: ",
    ),
    ("nft", "{} {} {-210 0} {} {} {}", "{} {} {-180 0} {} {} {}"),
    ("jt", "{} {} {450 0} {} {} {}", "{} {} {420 0} {} {} {}"),
    ("cast", "{} {} {570 0} {} {} {}", "{} {} {540 0} {} {} {}"),
    ("it", "{} {} {210 0} {} {} {}", "{} {} {180 0} {} {} {}"),
    (
        "1 jan 2020 10:00:00 am",
        "{2020 1 1} 36000 {} {} {} {}",
        "{2020 1 1} 36000 {} {} {} {}",
    ),
    (
        "12:00:00 +0100",
        "error: syntax error (characters 14-14)",
        "{} 43200 {60 0} {} {} {}",
    ),
    (
        "Tues.",
        "error: syntax error (characters 0-4)",
        "error: syntax error (characters 0-4)",
    ),
    ("wed.", "{} {} {} {} {1 3} {}", "{} {} {} {} {1 3} {}"),
    (
        "sept.",
        "error: syntax error (characters 0-4)",
        "error: syntax error (characters 0-4)",
    ),
    (
        "mar 5",
        "{2023 3 5} {} {} {} {} {}",
        "{2023 3 5} {} {} {} {} {}",
    ),
    (
        "may 5",
        "{2023 5 5} {} {} {} {} {}",
        "{2023 5 5} {} {} {} {} {}",
    ),
    ("year", "{} {} {} {12 0 0} {} {}", "{} {} {} {12 0 0} {} {}"),
    (
        "fortnight ago",
        "{} {} {} {0 -14 0} {} {}",
        "{} {} {} {0 -14 0} {} {}",
    ),
    (
        "1 year ago 3 hours",
        "{} {} {} {-12 0 10800} {} {}",
        "{} {} {} {-12 0 10800} {} {}",
    ),
    (
        "stardate",
        "error: syntax error (characters 8-8)",
        "error: syntax error (characters 8-8)",
    ),
    (
        "stardate 1",
        "error: syntax error (characters 10-10)",
        "error: syntax error (characters 10-10)",
    ),
    (
        "1 jan 2020 +",
        "error: syntax error (characters 12-12)",
        "error: syntax error (characters 12-12)",
    ),
    (
        "next 3 weeks ago",
        "{} {} {} {0 -21 0} {} {}",
        "{} {} {} {0 -21 0} {} {}",
    ),
    (
        "1 jan 2020 a.m.",
        "error: syntax error (characters 10-14)",
        "error: syntax error (characters 10-14)",
    ),
    ("1:2 p.m.", "{} 46920 {} {} {} {}", "{} 46920 {} {} {} {}"),
    (
        "+5 days ago",
        "{} {} {} {0 -5 0} {} {}",
        "{} {} {} {0 -5 0} {} {}",
    ),
    (
        "5 jan 1999 12:00:00 -0500",
        "{1999 1 5} 43200 {-300 0} {} {} {}",
        "{1999 1 5} 43200 {-300 0} {} {} {}",
    ),
    (
        "99999 hours 99999 hours 99999 hours 99999 hours 99999 hours 99999 hours 99999 hours",
        "{} {} {} {0 0 -1774992496} {} {}",
        "{} {} {} {0 0 2519974800} {} {}",
    ),
    (
        "stardate 1.99999",
        "{1946 1 1} 0 {} {0 0 863991360} {} {}",
        "{1946 1 1} 0 {} {0 0 863991360} {} {}",
    ),
    (
        "1 jan 2020 10:00 99",
        "{99 1 1} 36000 {} {} {} {}",
        "{99 1 1} 36000 {} {} {} {}",
    ),
    (
        "Tue Nov 14 22:13:20 UTC 2023",
        "{2023 11 14} 80000 {0 0} {} {} {}",
        "{2023 11 14} 80000 {0 0} {} {} {}",
    ),
    (
        "Tue Nov 14 22:13:20 GMT 2023",
        "{2023 11 14} 80000 {0 0} {} {} {}",
        "{2023 11 14} 80000 {0 0} {} {} {}",
    ),
    (
        "Nov 14, 2023 10:00 pm",
        "{2023 11 14} 79200 {} {} {} {}",
        "{2023 11 14} 79200 {} {} {} {}",
    ),
    (
        "2023-11-14 22:13:20 +0000",
        "error: syntax error (characters 25-25)",
        "{2023 11 14} 80000 {0 0} {} {} {}",
    ),
    (
        ")",
        "error: syntax error (characters 0-0)",
        "error: syntax error (characters 0-0)",
    ),
    (
        "1 jan 2020 (a)(b) 10:00",
        "{2020 1 1} 36000 {} {} {} {}",
        "{2020 1 1} 36000 {} {} {} {}",
    ),
    ("(a (b)", "{} {} {} {} {} {}", "{} {} {} {} {} {}"),
    (
        "1\tjan\t2020",
        "{2020 1 1} {} {} {} {} {}",
        "{2020 1 1} {} {} {} {} {}",
    ),
    (
        "akdt",
        "error: syntax error (characters 0-3)",
        "{} {} {-540 1} {} {} {}",
    ),
    (
        "-2 days ago",
        "{} {} {} {0 2 0} {} {}",
        "{} {} {} {0 2 0} {} {}",
    ),
    (
        "next day",
        "{} {} {} {0 1 0} {} {}",
        "{} {} {} {0 1 0} {} {}",
    ),
    (
        "last day",
        "{} {} {} {0 -1 0} {} {}",
        "{} {} {} {0 -1 0} {} {}",
    ),
    (
        "last 2 days",
        "{} -1 {} {0 2 0} {} {}",
        "{} -3600 {} {0 2 0} {} {}",
    ),
    (
        "-1 tuesday",
        "{} {} {} {} {-1 2} {}",
        "{} {} {} {} {-1 2} {}",
    ),
    (
        "+ 2 days",
        "{} {} {} {0 2 0} {} {}",
        "{} {} {} {0 2 0} {} {}",
    ),
    (
        "ahst 1:00",
        "{} 3600 {-600 0} {} {} {}",
        "{} 3600 {-600 0} {} {} {}",
    ),
    (
        "4 july",
        "{2023 7 4} {} {} {} {} {}",
        "{2023 7 4} {} {} {} {} {}",
    ),
    (
        "1 jan 2020 zp4",
        "error: syntax error (characters 10-12)",
        "error: syntax error (characters 10-12)",
    ),
];

#[test]
fn oldscan_matches_tclsh_8_5_and_8_6() {
    let mut failures = Vec::new();
    for &(text, tcl85, tcl86) in CASES {
        for (grammar, expected) in [
            (ClockFreeScan::Oldscan85, tcl85),
            (ClockFreeScan::Oldscan86, tcl86),
        ] {
            let actual = scan(text, grammar);
            if actual != expected {
                failures.push(format!(
                    "{grammar:?} {text:?}: got {actual:?}, want {expected:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Character ranges count bytes of Tcl's string, where NUL is `C0 80`, and
/// a byte past ASCII outside a comment ends the input (both releases).
#[test]
fn error_ranges_count_tcl_string_bytes() {
    for (text, expected) in [
        ("(\u{e9})!", "error: syntax error (characters 0-4)"),
        (
            "1 jan (\u{20ac}\u{20ac}) 10:00 !",
            "error: syntax error (characters 17-17)",
        ),
        ("1 jan (\0) !", "error: syntax error (characters 5-11)"),
        ("1 jan 2020\0 10:00", "{2020 1 1} {} {} {} {} {}"),
        ("x\u{e9} 1", "{} {} {-660 0} {} {} {}"),
        ("1 jan 2020 \u{e9} 10:00", "{2020 1 1} {} {} {} {} {}"),
    ] {
        for grammar in [ClockFreeScan::Oldscan85, ClockFreeScan::Oldscan86] {
            assert_eq!(scan(text, grammar), expected, "{grammar:?} {text:?}");
        }
    }
}

#[test]
fn errors_carry_the_release_error_code() {
    let code = |text: &str, grammar| {
        let args = [text, "2023", "11", "14"].map(str::to_owned);
        oldscan(&mut TextOps, &args, grammar)
            .err()
            .and_then(|error| error.error_code().ok().flatten().map(str::to_owned))
    };
    assert_eq!(code("junk", ClockFreeScan::Oldscan85), None);
    assert_eq!(code("10:00 11:00", ClockFreeScan::Oldscan85), None);
    assert_eq!(
        code("junk", ClockFreeScan::Oldscan86).as_deref(),
        Some("TCL VALUE DATE PARSE")
    );
    assert_eq!(
        code("2020-01-15 MST 10:20:30", ClockFreeScan::Oldscan86).as_deref(),
        Some("TCL VALUE DATE PARSE")
    );
    assert_eq!(
        code("10:00 11:00", ClockFreeScan::Oldscan86).as_deref(),
        Some("TCL VALUE DATE MULTIPLE")
    );
}

#[test]
fn arity_and_base_fields_are_checked_as_c_does() {
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        match oldscan(&mut TextOps, &args, ClockFreeScan::Oldscan86) {
            Ok(value) => value,
            Err(error) => error.message().unwrap_or_default().to_owned(),
        }
    };
    assert_eq!(
        run(&["a", "1", "2"]),
        "wrong # args: should be \"::tcl::clock::Oldscan stringToParse baseYear baseMonth baseDay\""
    );
    assert_eq!(run(&["a", "x", "1", "2"]), "expected integer but got \"x\"");
    assert_eq!(run(&["1/2", "1999", "1", "2"]), "{1999 1 2} {} {} {} {} {}");
}
