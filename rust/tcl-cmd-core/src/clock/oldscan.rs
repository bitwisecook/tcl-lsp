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

//! `::tcl::clock::Oldscan`, the free-form `clock scan` worker of Tcl 8.5 and
//! 8.6 (`generic/tclGetDate.y`).
//!
//! The parser runs the LALR tables Bison generated for each release's
//! grammar (`generic/tclDate.c`) under Bison's own driver, so it accepts,
//! rejects and reduces in exactly C's order: the lexer is called lazily, a
//! reduction sees the lookahead's digit count, and a syntax error reports the
//! lookahead's character range. Arithmetic is C's: `time_t` wraps, and every
//! field but 8.6's relative seconds is narrowed to an `int` on the way out.

use tcl_dialect::ClockFreeScan;
use tcl_syntax::value::ValueOps;

use crate::error::CmdError;

const END: u8 = 0;
const UNDEFINED: u8 = 2;
const AGO: u8 = 3;
const DAY: u8 = 4;
const DAY_ZONE: u8 = 5;
const ID: u8 = 6;
const MERIDIAN: u8 = 7;
const MONTH: u8 = 8;
const MONTH_UNIT: u8 = 9;
const STARDATE: u8 = 10;
const SEC_UNIT: u8 = 11;
const UNUMBER: u8 = 13;
const ZONE: u8 = 14;
const EPOCH: u8 = 15;
const DST: u8 = 16;
const ISO_BASE: u8 = 17;
const DAY_UNIT: u8 = 18;
const NEXT: u8 = 19;
const TERMINALS: u8 = 26;
const FINAL_STATE: usize = 2;

const MER_AM: i64 = 0;
const MER_PM: i64 = 1;
const MER_24: i64 = 2;

const DST_ON: i64 = 0;
const DST_OFF: i64 = 1;
const DST_MAYBE: i64 = 2;

/// A semantic action of `tclGetDate.y`, named by its production.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    Nothing,
    ItemTime,
    ItemZone,
    ItemDate,
    ItemOrdinalMonth,
    ItemDay,
    ItemRelative,
    ItemIso,
    ItemTrek,
    /// `tUNUMBER tMERIDIAN`
    TimeHourMeridian,
    /// `tUNUMBER ':' tUNUMBER o_merid`
    TimeHourMinute,
    /// 8.5: `tUNUMBER ':' tUNUMBER '-' tUNUMBER`
    TimeHourMinuteZone,
    /// `tUNUMBER ':' tUNUMBER ':' tUNUMBER o_merid`
    TimeHourMinuteSecond,
    /// 8.5: `tUNUMBER ':' tUNUMBER ':' tUNUMBER '-' tUNUMBER`
    TimeHourMinuteSecondZone,
    /// `tZONE tDST`
    ZoneDst,
    /// `tZONE`
    Zone,
    /// `tDAYZONE`
    DayZone,
    /// 8.6: `sign tUNUMBER`
    ZoneOffset,
    /// `tDAY` and `tDAY ','`
    Day,
    /// `tUNUMBER tDAY`
    DayOrdinal,
    /// `sign tUNUMBER tDAY`
    DaySignedOrdinal,
    /// `tNEXT tDAY`
    DayNext,
    /// `tUNUMBER '/' tUNUMBER`
    DateMonthDay,
    /// `tUNUMBER '/' tUNUMBER '/' tUNUMBER`
    DateMonthDayYear,
    /// `tISOBASE`
    DateIsoBase,
    /// `tUNUMBER '-' tMONTH '-' tUNUMBER`
    DateDayMonthNameYear,
    /// `tUNUMBER '-' tUNUMBER '-' tUNUMBER`
    DateYearMonthDay,
    /// `tMONTH tUNUMBER`
    DateMonthNameDay,
    /// `tMONTH tUNUMBER ',' tUNUMBER`
    DateMonthNameDayYear,
    /// `tUNUMBER tMONTH`
    DateDayMonthName,
    /// `tEPOCH`
    DateEpoch,
    /// `tUNUMBER tMONTH tUNUMBER`
    DateDayMonthNameYearBare,
    /// `tNEXT tMONTH`
    OrdinalMonthNext,
    /// `tNEXT tUNUMBER tMONTH`
    OrdinalMonthNth,
    /// 8.6: `tUNUMBER '-' tUNUMBER '-' tUNUMBER tZONE tUNUMBER ':' tUNUMBER ':' tUNUMBER`
    IsoExtended,
    /// `tISOBASE tZONE tISOBASE`
    IsoBaseZoneBase,
    /// `tISOBASE tZONE tUNUMBER ':' tUNUMBER ':' tUNUMBER`
    IsoBaseZoneTime,
    /// `tISOBASE tISOBASE`
    IsoBaseBase,
    /// `tSTARDATE tUNUMBER '.' tUNUMBER`
    Trek,
    /// `relunits tAGO`
    RelativeAgo,
    /// `sign tUNUMBER unit`
    RelativeSigned,
    /// `tUNUMBER unit`
    RelativeCount,
    /// `tNEXT unit`
    RelativeNext,
    /// `tNEXT tUNUMBER unit`
    RelativeNextCount,
    /// `unit`
    RelativeUnit,
    SignMinus,
    SignPlus,
    UnitSeconds,
    UnitDays,
    UnitMonths,
    /// `number: tUNUMBER`
    Number,
    /// `o_merid: /* NULL */`
    NoMeridian,
}

/// One release's Bison output: the parse tables and its rule actions.
struct Grammar {
    release: Release,
    pact: &'static [i8],
    pact_default: i8,
    defact: &'static [u8],
    pgoto: &'static [i8],
    defgoto: &'static [i8],
    table: &'static [u8],
    check: &'static [u8],
    lhs: &'static [u8],
    rhs_len: &'static [u8],
    rules: &'static [Rule; 57],
    minus: u8,
    comma: u8,
    slash: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Release {
    Tcl85,
    Tcl86,
}

use Rule::{
    DateDayMonthName, DateDayMonthNameYear, DateDayMonthNameYearBare, DateEpoch, DateIsoBase,
    DateMonthDay, DateMonthDayYear, DateMonthNameDay, DateMonthNameDayYear, DateYearMonthDay, Day,
    DayNext, DayOrdinal, DaySignedOrdinal, DayZone, IsoBaseBase, IsoBaseZoneBase, IsoBaseZoneTime,
    IsoExtended, ItemDate, ItemDay, ItemIso, ItemOrdinalMonth, ItemRelative, ItemTime, ItemTrek,
    ItemZone, NoMeridian, Nothing, Number, OrdinalMonthNext, OrdinalMonthNth, RelativeAgo,
    RelativeCount, RelativeNext, RelativeNextCount, RelativeSigned, RelativeUnit, SignMinus,
    SignPlus, TimeHourMeridian, TimeHourMinute, TimeHourMinuteSecond, TimeHourMinuteSecondZone,
    TimeHourMinuteZone, Trek, UnitDays, UnitMonths, UnitSeconds, Zone, ZoneDst, ZoneOffset,
};

/// Tcl 8.5.19's `tclDate.c` (Bison 2.3).
static GRAMMAR_85: Grammar = Grammar {
    release: Release::Tcl85,
    pact: &[
        -22, 2, -22, -21, -22, -4, -22, 1, -22, 22, 18, -22, 8, -22, 40, -22, -22, -22, -22, -22,
        -22, -22, -22, -22, -22, -22, 32, 28, -22, -22, -22, 24, 26, -22, -22, 42, 47, -5, 49, -22,
        -22, 15, -22, -22, -22, 48, -22, -22, 43, 50, 51, -22, 17, 44, 46, 45, 52, -22, -22, -22,
        -22, -22, -22, -22, -22, 56, 57, -22, 58, 60, 61, 62, -3, -22, -22, -22, -22, 59, 63, -22,
        64, -22, -22,
    ],
    pact_default: -22,
    defact: &[
        2, 0, 1, 21, 20, 0, 53, 0, 51, 54, 19, 34, 28, 52, 0, 49, 50, 3, 4, 5, 8, 6, 7, 10, 11, 9,
        43, 0, 48, 12, 22, 31, 0, 23, 13, 33, 0, 0, 0, 45, 18, 0, 40, 25, 36, 0, 46, 42, 0, 0, 0,
        35, 55, 0, 0, 26, 0, 38, 37, 47, 24, 44, 32, 41, 56, 0, 0, 14, 0, 0, 0, 0, 55, 15, 29, 30,
        27, 0, 0, 16, 0, 17, 39,
    ],
    pgoto: &[
        -22, -22, -22, -22, -22, -22, -22, -22, -22, -22, -22, -22, -22, -9, -22, 6,
    ],
    defgoto: &[
        -1, 1, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 67,
    ],
    table: &[
        39, 30, 2, 53, 64, 46, 3, 4, 54, 31, 5, 6, 7, 8, 32, 9, 10, 11, 78, 12, 13, 14, 41, 15, 64,
        42, 33, 16, 56, 34, 35, 6, 57, 8, 40, 47, 59, 65, 66, 61, 13, 48, 36, 37, 43, 38, 49, 60,
        44, 6, 50, 8, 6, 45, 8, 51, 58, 6, 13, 8, 52, 13, 55, 62, 63, 68, 13, 69, 70, 72, 73, 74,
        71, 75, 76, 77, 81, 82, 79, 80,
    ],
    check: &[
        9, 22, 0, 8, 7, 14, 4, 5, 13, 13, 8, 9, 10, 11, 13, 13, 14, 15, 21, 17, 18, 19, 14, 21, 7,
        17, 4, 25, 13, 7, 8, 9, 17, 11, 16, 3, 45, 20, 21, 48, 18, 13, 20, 21, 4, 23, 22, 4, 8, 9,
        24, 11, 9, 13, 11, 13, 8, 9, 18, 11, 13, 18, 13, 13, 13, 21, 18, 21, 23, 13, 13, 13, 20,
        13, 13, 13, 13, 13, 72, 20,
    ],
    lhs: &[
        0, 26, 27, 27, 28, 28, 28, 28, 28, 28, 28, 28, 28, 29, 29, 29, 29, 29, 30, 30, 30, 31, 31,
        31, 31, 31, 32, 32, 32, 32, 32, 32, 32, 32, 32, 32, 33, 33, 34, 34, 34, 35, 36, 36, 37, 37,
        37, 37, 37, 38, 38, 39, 39, 39, 40, 41, 41,
    ],
    rhs_len: &[
        0, 2, 0, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 4, 5, 6, 7, 2, 1, 1, 1, 2, 2, 3, 2, 3, 5, 1, 5,
        5, 2, 4, 2, 1, 3, 2, 3, 3, 7, 2, 4, 2, 1, 3, 2, 2, 3, 1, 1, 1, 1, 1, 1, 1, 0, 1,
    ],
    rules: &[
        Nothing,
        Nothing,
        Nothing,
        Nothing,
        ItemTime,
        ItemZone,
        ItemDate,
        ItemOrdinalMonth,
        ItemDay,
        ItemRelative,
        ItemIso,
        ItemTrek,
        Nothing,
        TimeHourMeridian,
        TimeHourMinute,
        TimeHourMinuteZone,
        TimeHourMinuteSecond,
        TimeHourMinuteSecondZone,
        ZoneDst,
        Zone,
        DayZone,
        Day,
        Day,
        DayOrdinal,
        DaySignedOrdinal,
        DayNext,
        DateMonthDay,
        DateMonthDayYear,
        DateIsoBase,
        DateDayMonthNameYear,
        DateYearMonthDay,
        DateMonthNameDay,
        DateMonthNameDayYear,
        DateDayMonthName,
        DateEpoch,
        DateDayMonthNameYearBare,
        OrdinalMonthNext,
        OrdinalMonthNth,
        IsoBaseZoneBase,
        IsoBaseZoneTime,
        IsoBaseBase,
        Trek,
        RelativeAgo,
        Nothing,
        RelativeSigned,
        RelativeCount,
        RelativeNext,
        RelativeNextCount,
        RelativeUnit,
        SignMinus,
        SignPlus,
        UnitSeconds,
        UnitDays,
        UnitMonths,
        Number,
        NoMeridian,
        Nothing,
    ],
    minus: 21,
    comma: 22,
    slash: 23,
};

/// Tcl 8.6.18's `tclDate.c` (Bison 3.8.2).
static GRAMMAR_86: Grammar = Grammar {
    release: Release::Tcl86,
    pact: &[
        -18, 2, -18, -17, -18, -4, -18, 10, -18, 22, 8, -18, 18, -18, 39, -18, -18, -18, -18, -18,
        -18, -18, -18, -18, -18, -18, 25, 21, -18, -18, -18, 16, 14, -18, -18, 28, 36, 41, -5, -18,
        -18, 5, -18, -18, -18, 47, -18, -18, 42, 46, 48, -18, -6, 40, 43, 44, 49, -18, -18, -18,
        -18, -18, -18, -18, -18, 50, -18, 51, 55, 57, 58, 65, -18, -18, 59, 54, -18, 62, 63, 60,
        -18, 64, 61, 66, -18,
    ],
    pact_default: -18,
    defact: &[
        2, 0, 1, 20, 18, 0, 53, 0, 51, 54, 17, 33, 27, 52, 0, 49, 50, 3, 4, 5, 8, 6, 7, 10, 11, 9,
        43, 0, 48, 12, 21, 30, 0, 22, 13, 32, 0, 0, 0, 45, 16, 0, 40, 24, 35, 0, 46, 42, 19, 0, 0,
        34, 55, 25, 0, 0, 0, 38, 36, 47, 23, 44, 31, 41, 56, 0, 14, 0, 0, 0, 0, 55, 26, 28, 29, 0,
        15, 0, 0, 0, 39, 0, 0, 0, 37,
    ],
    pgoto: &[
        -18, -18, -18, -18, -18, -18, -18, -18, -18, -18, -18, -18, -18, -9, -18, 7,
    ],
    defgoto: &[0, 1, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 66],
    table: &[
        39, 64, 2, 54, 30, 46, 3, 4, 55, 31, 5, 6, 7, 8, 65, 9, 10, 11, 56, 12, 13, 14, 57, 32, 40,
        15, 33, 16, 47, 34, 35, 6, 41, 8, 48, 42, 59, 49, 50, 61, 13, 51, 36, 43, 37, 38, 60, 44,
        6, 52, 8, 6, 45, 8, 53, 58, 6, 13, 8, 62, 13, 63, 67, 71, 72, 13, 68, 69, 73, 70, 74, 75,
        64, 77, 78, 79, 80, 82, 76, 84, 81, 83,
    ],
    check: &[
        9, 7, 0, 8, 21, 14, 4, 5, 13, 13, 8, 9, 10, 11, 20, 13, 14, 15, 13, 17, 18, 19, 17, 13, 16,
        23, 4, 25, 3, 7, 8, 9, 14, 11, 13, 17, 45, 21, 24, 48, 18, 13, 20, 4, 22, 23, 4, 8, 9, 13,
        11, 9, 13, 11, 13, 8, 9, 18, 11, 13, 18, 13, 22, 13, 13, 18, 23, 23, 13, 20, 13, 13, 7, 14,
        20, 13, 13, 13, 71, 13, 20, 20,
    ],
    lhs: &[
        0, 26, 27, 27, 28, 28, 28, 28, 28, 28, 28, 28, 28, 29, 29, 29, 30, 30, 30, 30, 31, 31, 31,
        31, 31, 32, 32, 32, 32, 32, 32, 32, 32, 32, 32, 33, 33, 34, 34, 34, 34, 35, 36, 36, 37, 37,
        37, 37, 37, 38, 38, 39, 39, 39, 40, 41, 41,
    ],
    rhs_len: &[
        0, 2, 0, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 4, 6, 2, 1, 1, 2, 1, 2, 2, 3, 2, 3, 5, 1, 5, 5,
        2, 4, 2, 1, 3, 2, 3, 11, 3, 7, 2, 4, 2, 1, 3, 2, 2, 3, 1, 1, 1, 1, 1, 1, 1, 0, 1,
    ],
    rules: &[
        Nothing,
        Nothing,
        Nothing,
        Nothing,
        ItemTime,
        ItemZone,
        ItemDate,
        ItemOrdinalMonth,
        ItemDay,
        ItemRelative,
        ItemIso,
        ItemTrek,
        Nothing,
        TimeHourMeridian,
        TimeHourMinute,
        TimeHourMinuteSecond,
        ZoneDst,
        Zone,
        DayZone,
        ZoneOffset,
        Day,
        Day,
        DayOrdinal,
        DaySignedOrdinal,
        DayNext,
        DateMonthDay,
        DateMonthDayYear,
        DateIsoBase,
        DateDayMonthNameYear,
        DateYearMonthDay,
        DateMonthNameDay,
        DateMonthNameDayYear,
        DateDayMonthName,
        DateEpoch,
        DateDayMonthNameYearBare,
        OrdinalMonthNext,
        OrdinalMonthNth,
        IsoExtended,
        IsoBaseZoneBase,
        IsoBaseZoneTime,
        IsoBaseBase,
        Trek,
        RelativeAgo,
        Nothing,
        RelativeSigned,
        RelativeCount,
        RelativeNext,
        RelativeNextCount,
        RelativeUnit,
        SignMinus,
        SignPlus,
        UnitSeconds,
        UnitDays,
        UnitMonths,
        Number,
        NoMeridian,
        Nothing,
    ],
    minus: 23,
    comma: 21,
    slash: 22,
};

/// C's `HOUR(n/d)`: 8.5's macro multiplies before it divides, 8.6's casts
/// the quotient first.
fn hour(release: Release, numerator: i64, denominator: i64) -> i64 {
    match release {
        Release::Tcl85 => 60 * numerator / denominator,
        Release::Tcl86 => 60 * (numerator / denominator),
    }
}

/// `MonthDayTable`.
const MONTH_DAY_TABLE: &[(&str, u8, i64)] = &[
    ("january", MONTH, 1),
    ("february", MONTH, 2),
    ("march", MONTH, 3),
    ("april", MONTH, 4),
    ("may", MONTH, 5),
    ("june", MONTH, 6),
    ("july", MONTH, 7),
    ("august", MONTH, 8),
    ("september", MONTH, 9),
    ("sept", MONTH, 9),
    ("october", MONTH, 10),
    ("november", MONTH, 11),
    ("december", MONTH, 12),
    ("sunday", DAY, 0),
    ("monday", DAY, 1),
    ("tuesday", DAY, 2),
    ("tues", DAY, 2),
    ("wednesday", DAY, 3),
    ("wednes", DAY, 3),
    ("thursday", DAY, 4),
    ("thur", DAY, 4),
    ("thurs", DAY, 4),
    ("friday", DAY, 5),
    ("saturday", DAY, 6),
];

/// `UnitsTable`.
const UNITS_TABLE: &[(&str, u8, i64)] = &[
    ("year", MONTH_UNIT, 12),
    ("month", MONTH_UNIT, 1),
    ("fortnight", DAY_UNIT, 14),
    ("week", DAY_UNIT, 7),
    ("day", DAY_UNIT, 1),
    ("hour", SEC_UNIT, 60 * 60),
    ("minute", SEC_UNIT, 60),
    ("min", SEC_UNIT, 60),
    ("second", SEC_UNIT, 1),
    ("sec", SEC_UNIT, 1),
];

/// `OtherTable`.
const OTHER_TABLE: &[(&str, u8, i64)] = &[
    ("tomorrow", DAY_UNIT, 1),
    ("yesterday", DAY_UNIT, -1),
    ("today", DAY_UNIT, 0),
    ("now", SEC_UNIT, 0),
    ("last", UNUMBER, -1),
    ("this", SEC_UNIT, 0),
    ("next", NEXT, 1),
    ("ago", AGO, 1),
    ("epoch", EPOCH, 0),
    ("stardate", STARDATE, 0),
];

/// `TimezoneTable`: name, token and `HOUR(numerator/denominator)`; the last
/// column marks the Alaska zones 8.6 added.
const TIMEZONE_TABLE: &[(&str, u8, i64, i64, bool)] = &[
    ("gmt", ZONE, 0, 1, false),
    ("ut", ZONE, 0, 1, false),
    ("utc", ZONE, 0, 1, false),
    ("uct", ZONE, 0, 1, false),
    ("wet", ZONE, 0, 1, false),
    ("bst", DAY_ZONE, 0, 1, false),
    ("wat", ZONE, 1, 1, false),
    ("at", ZONE, 2, 1, false),
    ("nft", ZONE, 7, 2, false),
    ("nst", ZONE, 7, 2, false),
    ("ndt", DAY_ZONE, 7, 2, false),
    ("ast", ZONE, 4, 1, false),
    ("adt", DAY_ZONE, 4, 1, false),
    ("est", ZONE, 5, 1, false),
    ("edt", DAY_ZONE, 5, 1, false),
    ("cst", ZONE, 6, 1, false),
    ("cdt", DAY_ZONE, 6, 1, false),
    ("mst", ZONE, 7, 1, false),
    ("mdt", DAY_ZONE, 7, 1, false),
    ("pst", ZONE, 8, 1, false),
    ("pdt", DAY_ZONE, 8, 1, false),
    ("yst", ZONE, 9, 1, false),
    ("ydt", DAY_ZONE, 9, 1, false),
    ("akst", ZONE, 9, 1, true),
    ("akdt", DAY_ZONE, 9, 1, true),
    ("hst", ZONE, 10, 1, false),
    ("hdt", DAY_ZONE, 10, 1, false),
    ("cat", ZONE, 10, 1, false),
    ("ahst", ZONE, 10, 1, false),
    ("nt", ZONE, 11, 1, false),
    ("idlw", ZONE, 12, 1, false),
    ("cet", ZONE, -1, 1, false),
    ("cest", DAY_ZONE, -1, 1, false),
    ("met", ZONE, -1, 1, false),
    ("mewt", ZONE, -1, 1, false),
    ("mest", DAY_ZONE, -1, 1, false),
    ("swt", ZONE, -1, 1, false),
    ("sst", DAY_ZONE, -1, 1, false),
    ("fwt", ZONE, -1, 1, false),
    ("fst", DAY_ZONE, -1, 1, false),
    ("eet", ZONE, -2, 1, false),
    ("bt", ZONE, -3, 1, false),
    ("it", ZONE, -7, 2, false),
    ("zp4", ZONE, -4, 1, false),
    ("zp5", ZONE, -5, 1, false),
    ("ist", ZONE, -11, 2, false),
    ("zp6", ZONE, -6, 1, false),
    ("wast", ZONE, -7, 1, false),
    ("wadt", DAY_ZONE, -7, 1, false),
    ("jt", ZONE, -15, 2, false),
    ("cct", ZONE, -8, 1, false),
    ("jst", ZONE, -9, 1, false),
    ("jdt", DAY_ZONE, -9, 1, false),
    ("kst", ZONE, -9, 1, false),
    ("kdt", DAY_ZONE, -9, 1, false),
    ("cast", ZONE, -19, 2, false),
    ("cadt", DAY_ZONE, -19, 2, false),
    ("east", ZONE, -10, 1, false),
    ("eadt", DAY_ZONE, -10, 1, false),
    ("gst", ZONE, -10, 1, false),
    ("nzt", ZONE, -12, 1, false),
    ("nzst", ZONE, -12, 1, false),
    ("nzdt", DAY_ZONE, -12, 1, false),
    ("idle", ZONE, -12, 1, false),
    ("dst", DST, 0, 1, false),
];

/// `MilitaryTable`: letter and hours; 8.6 adds `HOUR(100)` to mark them.
const MILITARY_TABLE: &[(u8, i64)] = &[
    (b'a', -1),
    (b'b', -2),
    (b'c', -3),
    (b'd', -4),
    (b'e', -5),
    (b'f', -6),
    (b'g', -7),
    (b'h', -8),
    (b'i', -9),
    (b'k', -10),
    (b'l', -11),
    (b'm', -12),
    (b'n', 1),
    (b'o', 2),
    (b'p', 3),
    (b'q', 4),
    (b'r', 5),
    (b's', 6),
    (b't', 7),
    (b'u', 8),
    (b'v', 9),
    (b'w', 10),
    (b'x', 11),
    (b'y', 12),
    (b'z', 0),
];

fn military_bias(release: Release) -> i64 {
    match release {
        Release::Tcl85 => 0,
        Release::Tcl86 => hour(release, 100, 1),
    }
}

fn table_word(table: &[(&str, u8, i64)], word: &[u8]) -> Option<(u8, i64)> {
    table
        .iter()
        .find(|(name, ..)| name.as_bytes() == word)
        .map(|&(_, token, value)| (token, value))
}

fn timezone_word(release: Release, word: &[u8]) -> Option<(u8, i64)> {
    TIMEZONE_TABLE
        .iter()
        .filter(|row| release == Release::Tcl86 || !row.4)
        .find(|row| row.0.as_bytes() == word)
        .map(|&(_, token, numerator, denominator, _)| {
            (token, hour(release, numerator, denominator))
        })
}

/// C's `LookupWord`, which edits the word as it goes.
fn lookup_word(release: Release, mut word: Vec<u8>) -> (u8, i64) {
    word.make_ascii_lowercase();
    if word == b"am" || word == b"a.m." {
        return (MERIDIAN, MER_AM);
    }
    if word == b"pm" || word == b"p.m." {
        return (MERIDIAN, MER_PM);
    }
    let abbreviated = match word.len() {
        3 => true,
        4 if word[3] == b'.' => {
            word.truncate(3);
            true
        }
        _ => false,
    };
    for &(name, token, value) in MONTH_DAY_TABLE {
        let matched = if abbreviated {
            name.as_bytes().get(..3) == Some(&word[..])
        } else {
            name.as_bytes() == word
        };
        if matched {
            return (token, value);
        }
    }
    if let Some(found) = timezone_word(release, &word) {
        return found;
    }
    if let Some(found) = table_word(UNITS_TABLE, &word) {
        return found;
    }
    if word.len() > 1 && word.last() == Some(&b's') {
        word.pop();
        if let Some(found) = table_word(UNITS_TABLE, &word) {
            return found;
        }
    }
    if let Some(found) = table_word(OTHER_TABLE, &word) {
        return found;
    }
    if let [letter] = word[..]
        && letter.is_ascii_alphabetic()
        && let Some(&(_, hours)) = MILITARY_TABLE.iter().find(|(name, _)| *name == letter)
    {
        return (ZONE, hour(release, hours, 1) + military_bias(release));
    }
    let before = word.len();
    word.retain(|&byte| byte != b'.');
    if word.len() != before
        && let Some(found) = timezone_word(release, &word)
    {
        return found;
    }
    (ID, 0)
}

/// One token from `TclDatelex`, with the character range `yyerror` reports.
struct Token {
    symbol: u8,
    value: i64,
    first: usize,
    last: usize,
}

/// C's `TclDatelex` over the string's bytes.
struct Lexer<'a> {
    input: &'a [u8],
    position: usize,
}

impl Lexer<'_> {
    /// The byte at `index`, with C's terminating NUL past the end.
    fn byte(&self, index: usize) -> u8 {
        self.input.get(index).copied().unwrap_or(0)
    }

    fn next(&mut self, grammar: &Grammar, digit_count: &mut i64) -> Token {
        let first = self.position;
        loop {
            while matches!(
                self.byte(self.position),
                b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r'
            ) {
                self.position += 1;
            }
            let c = self.byte(self.position);
            if c.is_ascii_digit() {
                let mut value = 0_i64;
                let mut count = 0;
                while self.byte(self.position).is_ascii_digit() {
                    value = value
                        .wrapping_mul(10)
                        .wrapping_add(i64::from(self.byte(self.position) - b'0'));
                    count += 1;
                    self.position += 1;
                }
                *digit_count = count;
                let symbol = if count >= 6 { ISO_BASE } else { UNUMBER };
                return Token {
                    symbol,
                    value,
                    first,
                    last: self.position - 1,
                };
            }
            if c.is_ascii_alphabetic() {
                let mut word = Vec::new();
                while matches!(self.byte(self.position), b'.' | b'a'..=b'z' | b'A'..=b'Z') {
                    if word.len() < 19 {
                        word.push(self.byte(self.position));
                    }
                    self.position += 1;
                }
                let (symbol, value) = lookup_word(grammar.release, word);
                return Token {
                    symbol,
                    value,
                    first,
                    last: self.position - 1,
                };
            }
            if c != b'(' {
                let last = self.position;
                self.position += 1;
                let symbol = match c {
                    // C's `char` is signed: NUL and every byte past ASCII
                    // read as end of input.
                    0 | 0x80..=0xff => END,
                    b':' => 20,
                    b'.' => 24,
                    b'+' => 25,
                    b'-' => grammar.minus,
                    b',' => grammar.comma,
                    b'/' => grammar.slash,
                    _ => UNDEFINED,
                };
                return Token {
                    symbol,
                    value: 0,
                    first,
                    last,
                };
            }
            let mut depth = 0_i64;
            loop {
                let c = self.byte(self.position);
                self.position += 1;
                match c {
                    0 => {
                        return Token {
                            symbol: END,
                            value: 0,
                            first,
                            last: self.position - 1,
                        };
                    }
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
                if depth <= 0 {
                    break;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RelativeField {
    Seconds,
    Days,
    Months,
}

/// C's `DateInfo`.
#[derive(Debug)]
struct DateInfo {
    year: i64,
    month: i64,
    day: i64,
    have_date: i64,
    hour: i64,
    minutes: i64,
    seconds: i64,
    meridian: i64,
    have_time: i64,
    timezone: i64,
    dst_mode: i64,
    have_zone: i64,
    relative_month: i64,
    relative_day: i64,
    relative_seconds: i64,
    have_relative: i64,
    relative_field: Option<RelativeField>,
    month_ordinal: i64,
    have_ordinal_month: i64,
    day_ordinal: i64,
    day_number: i64,
    have_day: i64,
    digit_count: i64,
}

enum ParseFailure {
    Syntax { first: usize, last: usize },
    Abort,
}

impl DateInfo {
    fn new(year: i64, month: i64, day: i64) -> Self {
        Self {
            year,
            month,
            day,
            have_date: 0,
            hour: 0,
            minutes: 0,
            seconds: 0,
            meridian: MER_24,
            have_time: 0,
            timezone: 0,
            dst_mode: DST_MAYBE,
            have_zone: 0,
            relative_month: 0,
            relative_day: 0,
            relative_seconds: 0,
            have_relative: 0,
            relative_field: None,
            month_ordinal: 0,
            have_ordinal_month: 0,
            day_ordinal: 0,
            day_number: 0,
            have_day: 0,
            digit_count: 0,
        }
    }

    fn set_iso_date(&mut self, base: i64) {
        self.year = base / 10000;
        self.month = (base % 10000) / 100;
        self.day = base % 100;
    }

    fn set_iso_time(&mut self, base: i64) {
        self.hour = base / 10000;
        self.minutes = (base % 10000) / 100;
        self.seconds = base % 100;
    }

    fn add_relative(&mut self, amount: i64) {
        let field = match self.relative_field {
            Some(RelativeField::Seconds) => &mut self.relative_seconds,
            Some(RelativeField::Days) => &mut self.relative_day,
            Some(RelativeField::Months) => &mut self.relative_month,
            None => return,
        };
        *field = field.wrapping_add(amount);
    }

    /// The `iso` productions' `if ($n != HOUR(7)) YYABORT;` check.
    fn is_iso_t(release: Release, zone: i64) -> bool {
        zone == hour(release, 7, 1) + military_bias(release)
    }

    /// Run `rule`'s action over its right-hand side, returning `$$`.
    fn reduce(&mut self, release: Release, rule: Rule, rhs: &[i64]) -> Result<i64, ParseFailure> {
        let arg = |n: usize| rhs[n - 1];
        let mut result = rhs.first().copied().unwrap_or(0);
        match rule {
            Nothing => {}
            ItemTime => self.have_time += 1,
            ItemZone => self.have_zone += 1,
            ItemDate => self.have_date += 1,
            ItemOrdinalMonth => self.have_ordinal_month += 1,
            ItemDay => self.have_day += 1,
            ItemRelative => self.have_relative += 1,
            ItemIso => {
                self.have_time += 1;
                self.have_date += 1;
            }
            ItemTrek => {
                self.have_time += 1;
                self.have_date += 1;
                self.have_relative += 1;
            }
            RelativeAgo => {
                self.relative_seconds = self.relative_seconds.wrapping_neg();
                self.relative_month = self.relative_month.wrapping_neg();
                self.relative_day = self.relative_day.wrapping_neg();
            }
            RelativeSigned => self.add_relative(arg(1).wrapping_mul(arg(2)).wrapping_mul(arg(3))),
            RelativeCount => self.add_relative(arg(1).wrapping_mul(arg(2))),
            RelativeNext => self.add_relative(arg(2)),
            RelativeNextCount => self.add_relative(arg(2).wrapping_mul(arg(3))),
            RelativeUnit => self.add_relative(arg(1)),
            SignMinus => result = -1,
            SignPlus => result = 1,
            UnitSeconds | UnitDays | UnitMonths => {
                self.relative_field = Some(match rule {
                    UnitSeconds => RelativeField::Seconds,
                    UnitDays => RelativeField::Days,
                    _ => RelativeField::Months,
                });
            }
            Number => {
                if self.have_time != 0 && self.have_date != 0 && self.have_relative == 0 {
                    self.year = arg(1);
                } else {
                    self.have_time += 1;
                    if self.digit_count <= 2 {
                        self.hour = arg(1);
                        self.minutes = 0;
                    } else {
                        self.hour = arg(1) / 100;
                        self.minutes = arg(1) % 100;
                    }
                    self.seconds = 0;
                    self.meridian = MER_24;
                }
            }
            NoMeridian => result = MER_24,
            TimeHourMeridian
            | TimeHourMinute
            | TimeHourMinuteZone
            | TimeHourMinuteSecond
            | TimeHourMinuteSecondZone
            | ZoneDst
            | Zone
            | DayZone
            | ZoneOffset
            | Day
            | DayOrdinal
            | DaySignedOrdinal
            | DayNext => self.set_time_zone_day(release, rule, rhs),
            _ => self.set_date(release, rule, rhs)?,
        }
        Ok(result)
    }

    /// The `time`, `zone` and `day` actions.
    fn set_time_zone_day(&mut self, release: Release, rule: Rule, rhs: &[i64]) {
        let arg = |n: usize| rhs[n - 1];
        match rule {
            TimeHourMeridian => {
                self.hour = arg(1);
                self.minutes = 0;
                self.seconds = 0;
                self.meridian = arg(2);
            }
            TimeHourMinute => {
                self.hour = arg(1);
                self.minutes = arg(3);
                self.seconds = 0;
                self.meridian = arg(4);
            }
            TimeHourMinuteZone => {
                self.hour = arg(1);
                self.minutes = arg(3);
                self.meridian = MER_24;
                self.dst_mode = DST_OFF;
                self.timezone = numeric_zone(arg(5));
                self.have_zone += 1;
            }
            TimeHourMinuteSecond => {
                self.hour = arg(1);
                self.minutes = arg(3);
                self.seconds = arg(5);
                self.meridian = arg(6);
            }
            TimeHourMinuteSecondZone => {
                self.hour = arg(1);
                self.minutes = arg(3);
                self.seconds = arg(5);
                self.meridian = MER_24;
                self.dst_mode = DST_OFF;
                self.timezone = numeric_zone(arg(7));
                self.have_zone += 1;
            }
            ZoneDst | Zone => {
                self.timezone = arg(1);
                if release == Release::Tcl86 && self.timezone > hour(release, 12, 1) {
                    self.timezone -= hour(release, 100, 1);
                }
                self.dst_mode = if rule == ZoneDst { DST_ON } else { DST_OFF };
            }
            DayZone => {
                self.timezone = arg(1);
                self.dst_mode = DST_ON;
            }
            ZoneOffset => {
                self.timezone = arg(1).wrapping_neg().wrapping_mul(numeric_zone(arg(2)));
                self.dst_mode = DST_OFF;
            }
            Day => {
                self.day_ordinal = 1;
                self.day_number = arg(1);
            }
            DayOrdinal => {
                self.day_ordinal = arg(1);
                self.day_number = arg(2);
            }
            DaySignedOrdinal => {
                self.day_ordinal = arg(1).wrapping_mul(arg(2));
                self.day_number = arg(3);
            }
            DayNext => {
                self.day_ordinal = 2;
                self.day_number = arg(2);
            }
            _ => {}
        }
    }

    /// The `date`, `ordMonth`, `iso` and `trek` actions.
    fn set_date(&mut self, release: Release, rule: Rule, rhs: &[i64]) -> Result<(), ParseFailure> {
        let arg = |n: usize| rhs[n - 1];
        match rule {
            DateMonthDay => {
                self.month = arg(1);
                self.day = arg(3);
            }
            DateMonthDayYear => {
                self.month = arg(1);
                self.day = arg(3);
                self.year = arg(5);
            }
            DateIsoBase => self.set_iso_date(arg(1)),
            DateDayMonthNameYear => {
                self.day = arg(1);
                self.month = arg(3);
                self.year = arg(5);
            }
            DateYearMonthDay => {
                self.month = arg(3);
                self.day = arg(5);
                self.year = arg(1);
            }
            DateMonthNameDay => {
                self.month = arg(1);
                self.day = arg(2);
            }
            DateMonthNameDayYear => {
                self.month = arg(1);
                self.day = arg(2);
                self.year = arg(4);
            }
            DateDayMonthName => {
                self.month = arg(2);
                self.day = arg(1);
            }
            DateEpoch => {
                self.month = 1;
                self.day = 1;
                self.year = 1970;
            }
            DateDayMonthNameYearBare => {
                self.month = arg(2);
                self.day = arg(1);
                self.year = arg(3);
            }
            OrdinalMonthNext => {
                self.month_ordinal = 1;
                self.month = arg(2);
            }
            OrdinalMonthNth => {
                self.month_ordinal = arg(2);
                self.month = arg(3);
            }
            IsoExtended => {
                if !Self::is_iso_t(release, arg(6)) {
                    return Err(ParseFailure::Abort);
                }
                self.year = arg(1);
                self.month = arg(3);
                self.day = arg(5);
                self.hour = arg(7);
                self.minutes = arg(9);
                self.seconds = arg(11);
            }
            IsoBaseZoneBase => {
                if !Self::is_iso_t(release, arg(2)) {
                    return Err(ParseFailure::Abort);
                }
                self.set_iso_date(arg(1));
                self.set_iso_time(arg(3));
            }
            IsoBaseZoneTime => {
                if !Self::is_iso_t(release, arg(2)) {
                    return Err(ParseFailure::Abort);
                }
                self.set_iso_date(arg(1));
                self.hour = arg(3);
                self.minutes = arg(5);
                self.seconds = arg(7);
            }
            IsoBaseBase => {
                self.set_iso_date(arg(1));
                self.set_iso_time(arg(2));
            }
            Trek => {
                self.year = (arg(2) / 1000).wrapping_add(2323 - 377);
                self.day = 1;
                self.month = 1;
                let leap =
                    i64::from(self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0));
                self.relative_day = self
                    .relative_day
                    .wrapping_add((arg(2) % 1000).wrapping_mul(365 + leap) / 1000);
                self.relative_seconds = self
                    .relative_seconds
                    .wrapping_add(arg(4).wrapping_mul(144 * 60));
            }
            _ => {}
        }
        Ok(())
    }

    /// C's `ToSeconds`; 8.5 refuses an out-of-range field with -1.
    fn to_seconds(&self, release: Release) -> i64 {
        let (hours, minutes, seconds) = (self.hour, self.minutes, self.seconds);
        if release == Release::Tcl85 {
            let hours_in_range = if self.meridian == MER_24 {
                (0..=23).contains(&hours)
            } else {
                (1..=12).contains(&hours)
            };
            if !(0..=59).contains(&minutes) || !(0..=59).contains(&seconds) || !hours_in_range {
                return -1;
            }
        }
        let hours = match self.meridian {
            MER_AM => hours % 12,
            MER_PM => hours % 12 + 12,
            _ => hours,
        };
        hours
            .wrapping_mul(60)
            .wrapping_add(minutes)
            .wrapping_mul(60)
            .wrapping_add(seconds)
    }
}

/// `n % 100 + (n / 100) * 60`: an `hhmm` offset in minutes.
fn numeric_zone(n: i64) -> i64 {
    (n % 100).wrapping_add((n / 100).wrapping_mul(60))
}

/// Bison's `yyparse` over `grammar`'s tables.
fn parse(grammar: &Grammar, input: &[u8], info: &mut DateInfo) -> Result<(), ParseFailure> {
    let mut lexer = Lexer { input, position: 0 };
    let mut states: Vec<usize> = vec![0];
    let mut values: Vec<i64> = vec![0];
    let mut lookahead: Option<Token> = None;
    loop {
        let state = *states.last().unwrap_or(&0);
        if state == FINAL_STATE {
            return Ok(());
        }
        let mut action = None;
        let pact = grammar.pact[state];
        if pact != grammar.pact_default {
            let token = lookahead.get_or_insert_with(|| lexer.next(grammar, &mut info.digit_count));
            let index = i64::from(pact) + i64::from(token.symbol);
            if let Ok(index) = usize::try_from(index)
                && grammar.check.get(index) == Some(&token.symbol)
            {
                action = Some(grammar.table[index]);
            }
        }
        if let Some(next_state) = action {
            let token = lookahead.take().unwrap_or(Token {
                symbol: END,
                value: 0,
                first: 0,
                last: 0,
            });
            states.push(usize::from(next_state));
            values.push(token.value);
            continue;
        }
        let rule = usize::from(grammar.defact[state]);
        if rule == 0 {
            let (first, last) = lookahead.map_or((0, 0), |token| (token.first, token.last));
            return Err(ParseFailure::Syntax { first, last });
        }
        let length = usize::from(grammar.rhs_len[rule]);
        let base = values.len() - length;
        let result = info.reduce(grammar.release, grammar.rules[rule], &values[base..])?;
        values.truncate(base);
        states.truncate(base);
        let top = *states.last().unwrap_or(&0);
        let symbol = usize::from(grammar.lhs[rule] - TERMINALS);
        let goto = i64::from(grammar.pgoto[symbol]) + i64::try_from(top).unwrap_or(i64::MAX);
        let next_state = usize::try_from(goto)
            .ok()
            .filter(|&index| grammar.check.get(index).map(|&check| usize::from(check)) == Some(top))
            .map_or_else(
                || usize::try_from(grammar.defgoto[symbol]).unwrap_or(0),
                |index| usize::from(grammar.table[index]),
            );
        states.push(next_state);
        values.push(result);
    }
}

/// C's `(int)` narrowing.
fn c_int(value: i64) -> i64 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    i64::from(i32::from_le_bytes([a, b, c, d]))
}

fn date_error(release: Release, message: String, code: &str) -> CmdError {
    match release {
        Release::Tcl85 => CmdError::new(message),
        Release::Tcl86 => CmdError::with_error_code(message, code),
    }
}

/// `Oldscan`'s six results, each `None` when absent.
pub(super) struct Scanned {
    pub date: Option<[i64; 3]>,
    pub time: Option<i64>,
    pub zone: Option<[i64; 2]>,
    pub relative: Option<[i64; 3]>,
    pub weekday: Option<[i64; 2]>,
    pub ordinal_month: Option<[i64; 2]>,
}

/// `::tcl::clock::Oldscan stringToParse baseYear baseMonth baseDay`, C's
/// `TclClockOldscanObjCmd`: the parsed `{year month day}`, time of day in
/// seconds, `{minutesEast dstFlag}`, `{months days seconds}`,
/// `{ordinal weekday}` and `{ordinal month}`, each empty when absent.
///
/// `grammar` picks the release's `tclGetDate.y`; releases without the worker
/// get 8.6's.
///
/// # Errors
/// Arity, a non-integer base field, a syntax error with its character range,
/// or a repeated field.
pub fn oldscan<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    grammar: ClockFreeScan,
) -> Result<O::Value, CmdError> {
    let [text, year, month, day] = args else {
        return Err(CmdError::wrong_args(
            "::tcl::clock::Oldscan stringToParse baseYear baseMonth baseDay",
        ));
    };
    let bytes = ops.as_bytes(text);
    let year = ops.as_c_int(year)?;
    let month = ops.as_c_int(month)?;
    let day = ops.as_c_int(day)?;
    let scanned = scan_fields(&bytes, [year, month, day], grammar)?;
    let fields = [
        ints(ops, scanned.date.as_ref().map(<[i64; 3]>::as_slice)),
        match scanned.time {
            Some(time) => ops.new_int(time),
            None => ops.empty(),
        },
        ints(ops, scanned.zone.as_ref().map(<[i64; 2]>::as_slice)),
        ints(ops, scanned.relative.as_ref().map(<[i64; 3]>::as_slice)),
        ints(ops, scanned.weekday.as_ref().map(<[i64; 2]>::as_slice)),
        ints(
            ops,
            scanned.ordinal_month.as_ref().map(<[i64; 2]>::as_slice),
        ),
    ];
    Ok(ops.new_list(fields.into()))
}

/// [`oldscan`] over the string's bytes and the base `[year, month, day]`.
pub(super) fn scan_fields(
    bytes: &[u8],
    [year, month, day]: [i32; 3],
    grammar: ClockFreeScan,
) -> Result<Scanned, CmdError> {
    let grammar = match grammar {
        ClockFreeScan::Oldscan85 => &GRAMMAR_85,
        ClockFreeScan::GetDate84
        | ClockFreeScan::Oldscan86
        | ClockFreeScan::Tcl9
        | ClockFreeScan::Tcl905 => &GRAMMAR_86,
    };
    let release = grammar.release;
    // Tcl's strings carry NUL as the two bytes C0 80.
    let mut input = Vec::with_capacity(bytes.len());
    for &byte in bytes {
        if byte == 0 {
            input.extend_from_slice(&[0xc0, 0x80]);
        } else {
            input.push(byte);
        }
    }
    let mut info = DateInfo::new(i64::from(year), i64::from(month), i64::from(day));
    match parse(grammar, &input, &mut info) {
        Ok(()) => {}
        Err(ParseFailure::Syntax { first, last }) => {
            return Err(date_error(
                release,
                format!("syntax error (characters {first}-{last})"),
                "TCL VALUE DATE PARSE",
            ));
        }
        Err(ParseFailure::Abort) => {
            return Err(date_error(release, String::new(), "TCL VALUE DATE PARSE"));
        }
    }
    for (count, what) in [
        (info.have_date, "date"),
        (info.have_time, "time of day"),
        (info.have_zone, "time zone"),
        (info.have_day, "weekday"),
        (info.have_ordinal_month, "ordinal month"),
    ] {
        if count > 1 {
            return Err(date_error(
                release,
                format!("more than one {what} in string"),
                "TCL VALUE DATE MULTIPLE",
            ));
        }
    }
    let relative_seconds = match release {
        Release::Tcl85 => c_int(info.relative_seconds),
        Release::Tcl86 => info.relative_seconds,
    };
    Ok(Scanned {
        date: (info.have_date != 0).then(|| [c_int(info.year), c_int(info.month), c_int(info.day)]),
        time: (info.have_time != 0).then(|| c_int(info.to_seconds(release))),
        zone: (info.have_zone != 0)
            .then(|| [c_int(info.timezone.wrapping_neg()), 1 - info.dst_mode]),
        relative: (info.have_relative != 0).then(|| {
            [
                c_int(info.relative_month),
                c_int(info.relative_day),
                relative_seconds,
            ]
        }),
        weekday: (info.have_day != 0 && info.have_date == 0)
            .then(|| [c_int(info.day_ordinal), c_int(info.day_number)]),
        ordinal_month: (info.have_ordinal_month != 0)
            .then(|| [c_int(info.month_ordinal), c_int(info.month)]),
    })
}

/// A result field: the integers when present, else the empty list.
fn ints<O: ValueOps>(ops: &mut O, fields: Option<&[i64]>) -> O::Value {
    let items = fields
        .unwrap_or_default()
        .iter()
        .map(|&field| ops.new_int(field))
        .collect();
    ops.new_list(items)
}

#[cfg(test)]
#[path = "oldscan_tests.rs"]
mod tests;
