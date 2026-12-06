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

//! Reference cases for Tcl 9 clock scan format boundaries.

use tcl_dialect::TclVersion;

use super::{Expected, TCL90, check};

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
