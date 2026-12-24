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

//! Core constants and type aliases — the Rust analogue of `regex.h` and the
//! top of `regguts.h`. Faithful to Tcl 9's `generic/regcustom.h` parameters
//! (`chr` = 32-bit codepoint, `CHR_MAX = 0x10FFFF`, `color` = a small signed
//! integer, `DUPMAX = 255`).

use tcl_dialect::TclVersion;

/// A character: a Unicode codepoint. (`Tcl_UniChar` / `chr` in the C engine,
/// built with `CHRBITS == 32`.)
pub type Chr = u32;

/// What a `Chr` promotes to in arithmetic (`pchr`). We use `i64` so range
/// arithmetic such as `c + 1` past `CHR_MAX` cannot wrap.
pub type Pchr = i64;

/// A colour: an equivalence class of characters. The C engine uses `short`
/// with `COLORLESS == -1` and `WHITE == 0`; we widen to `i32` to index arenas
/// comfortably while preserving the sentinels.
pub type Color = i32;

/// `celt` — holds a `Chr`, or `NOCELT`.
pub type Celt = i64;

pub const CHR_MIN: Chr = 0x0000_0000;
pub const CHR_MAX: Chr = 0x0010_FFFF;
pub const NOCELT: Celt = -1;

pub const COLORLESS: Color = -1;
pub const WHITE: Color = 0;
/// Max colour value (`SHRT_MAX` upstream — we keep the same ceiling so the
/// `REG_ECOLORS` "too many colors" path triggers identically).
pub const MAX_COLOR: Color = 32767;

/// `_POSIX2_RE_DUP_MAX` — the largest bound in a `{m,n}` quantifier.
pub const DUPMAX: i32 = 255;
/// One past `DUPMAX`; the engine's "infinity" sentinel for `max`.
pub const DUPINF: i32 = DUPMAX + 1;

// compile flags (cflags) — regex.h

pub const REG_BASIC: i32 = 0o000000; // BREs
pub const REG_EXTENDED: i32 = 0o000001; // EREs
pub const REG_ADVF: i32 = 0o000002; // advanced features in EREs
pub const REG_ADVANCED: i32 = 0o000003; // AREs (= EXTENDED|ADVF)
pub const REG_QUOTE: i32 = 0o000004; // no special characters
pub const REG_NOSPEC: i32 = REG_QUOTE;
pub const REG_ICASE: i32 = 0o000010; // ignore case
pub const REG_NOSUB: i32 = 0o000020; // don't care about subexpressions
pub const REG_EXPANDED: i32 = 0o000040; // expanded format, whitespace & comments
pub const REG_NLSTOP: i32 = 0o000100; // \n doesn't match . or [^ ]
pub const REG_NLANCH: i32 = 0o000200; // ^ matches after \n, $ before
pub const REG_NEWLINE: i32 = 0o000300; // newlines are line terminators
pub const REG_PEND: i32 = 0o000400; // backward-compatibility hack
pub const REG_EXPECT: i32 = 0o001000; // report details on partial/limited matches
pub const REG_BOSONLY: i32 = 0o002000; // temporary kludge for BOS-only matches
pub const REG_DUMP: i32 = 0o004000;
pub const REG_FAKE: i32 = 0o010000;
pub const REG_PROGRESS: i32 = 0o020000;
/// Project-local: accept `\z` as a synonym for the `\Z` end-of-string anchor.
/// C Tcl 9.1.0 accepts it unconditionally (`regc_lex.c`); earlier releases
/// reject it as an invalid escape, so the one engine here gates it on a bit C
/// never assigns.
pub const REG_ZANCHOR: i32 = 0o040000;
/// Project-local: compile a minimum-zero quantifier over a capturing atom as
/// Tcl 8.4/8.5 do, `x{0,n}` as `x{1,n}|` with `x{1,n}` split into a prefix and
/// a capturing final `x`, instead of 8.6's iteration node.
pub const REG_SPLITSTAR: i32 = 0o100000;
/// Project-local: a star over an empty extent prefers one empty iteration, as
/// Tcl 9.0.5's `citerdissect` does.
pub const REG_EMPTYSTAR: i32 = 0o200000;
/// Project-local: read hex escapes as Tcl 8.4/8.5 do, `\x` with every digit
/// that follows and `\u` and `\U` with exactly four and eight.
pub const REG_LONGHEX: i32 = 0o400000;
/// Project-local: where [`unicode_flag`] keeps its release.
const UNICODE_SHIFT: i32 = 24;

/// Read character classes and case from `release`'s tables. Without this flag
/// they are the newest release's.
#[must_use]
pub const fn unicode_flag(release: TclVersion) -> i32 {
    (TclVersion::ALL.len() as i32 - 1 - release as i32) << UNICODE_SHIFT
}

/// The release whose tables `cflags` selects.
#[must_use]
pub fn unicode_release(cflags: i32) -> TclVersion {
    let back = usize::try_from(cflags >> UNICODE_SHIFT & 7).unwrap_or(0);
    *TclVersion::ALL
        .iter()
        .nth_back(back)
        .unwrap_or(&TclVersion::V9_1)
}

// execution flags (eflags) — regex.h

pub const REG_NOTBOL: i32 = 0o0001; // BOS is not BOL
pub const REG_NOTEOL: i32 = 0o0002; // EOS is not EOL
pub const REG_STARTEND: i32 = 0o0004;
pub const REG_FTRACE: i32 = 0o0010;
pub const REG_MTRACE: i32 = 0o0020;
pub const REG_SMALL: i32 = 0o0040;

// re_info bits — regex.h

pub const REG_UBACKREF: i32 = 0o000001;
pub const REG_ULOOKAHEAD: i32 = 0o000002;
pub const REG_UBOUNDS: i32 = 0o000004;
pub const REG_UBRACES: i32 = 0o000010;
pub const REG_UBSALNUM: i32 = 0o000020;
pub const REG_UPBOTCH: i32 = 0o000040;
pub const REG_UBBS: i32 = 0o000100;
pub const REG_UNONPOSIX: i32 = 0o000200;
pub const REG_UUNSPEC: i32 = 0o000400;
pub const REG_UUNPORT: i32 = 0o001000;
pub const REG_ULOCALE: i32 = 0o002000;
pub const REG_UEMPTYMATCH: i32 = 0o004000;
pub const REG_UIMPOSSIBLE: i32 = 0o010000;
pub const REG_USHORTEST: i32 = 0o020000;

/// Error codes (`regex.h`). `REG_OKAY` is the success value; the rest are the
/// `REG_*` compile / match failures whose *names* `reg.test` checks against
/// `errorCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Err {
    Okay = 0,
    Nomatch = 1,
    Badpat = 2,
    Ecollate = 3,
    Ectype = 4,
    Eescape = 5,
    Esubreg = 6,
    Ebrack = 7,
    Eparen = 8,
    Ebrace = 9,
    Badbr = 10,
    Erange = 11,
    Espace = 12,
    Badrpt = 13,
    Assert = 15,
    Invarg = 16,
    Mixed = 17,
    Badopt = 18,
    Etoobig = 19,
    Ecolors = 20,
}

impl Err {
    /// Whether the parser rejected the pattern's syntax or meaning, rather
    /// than stopping for a resource limit or an internal error.
    #[must_use]
    pub const fn is_pattern_error(self) -> bool {
        matches!(
            self,
            Self::Badpat
                | Self::Ecollate
                | Self::Ectype
                | Self::Eescape
                | Self::Esubreg
                | Self::Ebrack
                | Self::Eparen
                | Self::Ebrace
                | Self::Badbr
                | Self::Erange
                | Self::Badrpt
                | Self::Badopt
        )
    }

    /// The numeric `REG_*` code (the value a C caller / shim expects). `Okay`
    /// is `0`; the rest match `regex.h`.
    #[must_use]
    pub fn code(self) -> i32 {
        self as i32
    }

    /// Recover the error from its numeric `REG_*` code, or `None` if unknown.
    #[must_use]
    pub fn from_code(code: i32) -> Option<Err> {
        Some(match code {
            0 => Err::Okay,
            1 => Err::Nomatch,
            2 => Err::Badpat,
            3 => Err::Ecollate,
            4 => Err::Ectype,
            5 => Err::Eescape,
            6 => Err::Esubreg,
            7 => Err::Ebrack,
            8 => Err::Eparen,
            9 => Err::Ebrace,
            10 => Err::Badbr,
            11 => Err::Erange,
            12 => Err::Espace,
            13 => Err::Badrpt,
            15 => Err::Assert,
            16 => Err::Invarg,
            17 => Err::Mixed,
            18 => Err::Badopt,
            19 => Err::Etoobig,
            20 => Err::Ecolors,
            _ => return None,
        })
    }

    /// The bare error name as it appears in Tcl's `errorCode` — e.g.
    /// `REG_BADRPT` is reported as `BADRPT` (reg.test strips `REG_`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Err::Okay => "OKAY",
            Err::Nomatch => "NOMATCH",
            Err::Badpat => "BADPAT",
            Err::Ecollate => "ECOLLATE",
            Err::Ectype => "ECTYPE",
            Err::Eescape => "EESCAPE",
            Err::Esubreg => "ESUBREG",
            Err::Ebrack => "EBRACK",
            Err::Eparen => "EPAREN",
            Err::Ebrace => "EBRACE",
            Err::Badbr => "BADBR",
            Err::Erange => "ERANGE",
            Err::Espace => "ESPACE",
            Err::Badrpt => "BADRPT",
            Err::Assert => "ASSERT",
            Err::Invarg => "INVARG",
            Err::Mixed => "MIXED",
            Err::Badopt => "BADOPT",
            Err::Etoobig => "ETOOBIG",
            Err::Ecolors => "ECOLORS",
        }
    }

    /// The human-readable message (`regerror.c` / `regerrs.h`), used as the
    /// detail in `cannot compile regular expression pattern: <msg>`.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Err::Okay => "no errors detected",
            Err::Nomatch => "failed to match",
            Err::Badpat => "invalid regular expression",
            Err::Ecollate => "invalid collating element",
            Err::Ectype => "invalid character class",
            Err::Eescape => "invalid escape \\ sequence",
            Err::Esubreg => "invalid backreference number",
            Err::Ebrack => "brackets [] not balanced",
            Err::Eparen => "parentheses () not balanced",
            Err::Ebrace => "braces {} not balanced",
            Err::Badbr => "invalid repetition count(s)",
            Err::Erange => "invalid character range",
            Err::Espace => "out of memory",
            Err::Badrpt => "invalid quantifier operand",
            Err::Assert => "\"can't happen\" -- you found a bug",
            Err::Invarg => "invalid argument to regex routine",
            Err::Mixed => "character widths of regex and string differ",
            Err::Badopt => "invalid embedded option",
            Err::Etoobig => "nfa has too many states",
            Err::Ecolors => "too many colors",
        }
    }
}

/// One reported (sub-)match: half-open `[so, eo)` in **character** offsets.
/// `so == NO_MATCH` means the subexpression did not participate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegMatch {
    pub so: usize,
    pub eo: usize,
}

/// `(size_t)-1` — the engine's "did not participate" sentinel.
pub const NO_MATCH: usize = usize::MAX;
