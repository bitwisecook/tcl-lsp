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

//! Per-release grammars of the command kernels: `scan`'s integer width and
//! conversions,
//! `clock`'s surface, and `binary`'s field set.
//!
//! Each axis value is a closed enum implemented natively by its kernel in
//! `tcl-cmd-core`. A release selects one value per axis through its
//! [`crate::release_policy::ReleasePolicyFacts`], measured on the pinned
//! reference builds by `cargo xtask release-facts`
//! (`docs/design/registry/model/370-dialect-grammars.md`).

/// How `scan` stores an integer conversion without an `l` size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScanIntWidth {
    /// Tcl 8.4: C `strtol`/`strtoul` into a `long`; a value that fits 32
    /// bits unsigned is cast to a signed `int`, a wider one is kept, and a
    /// negative `%u` is spelled unsigned. `scan ffffffff %x` is `-1`.
    Wrap32Narrow,
    /// Tcl 8.5 and 8.6: the parsed number read as a C `long`, so a value
    /// within 64 bits unsigned of either sign wraps and a wider one
    /// saturates. `scan ffffffff %x` is `4294967295`.
    #[default]
    Full,
    /// Tcl 9.x: the parsed number read as a C `int`; a value outside
    /// `INT_MIN..=UINT_MAX` saturates, and `%u` reads the 32-bit result as
    /// unsigned 64-bit. `scan 1ffffffff %x` is `2147483647`.
    Saturate32,
}

/// The conversion characters and size modifiers `scan` accepts, and how its
/// format validation words a refusal (`ValidateFormat`, `tclScan.c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScanConversions {
    /// Tcl 8.4: `d e f g i o u x c n s [`, and `l`, `L` or `h` as one `long`
    /// size, so `%lld` is refused at its second `l`; a size on `c n s [` is
    /// an `'l' modifier`.
    Tcl84,
    /// Tcl 8.5: adds `E G X` and the `ll` bignum size, but refuses `%llu`;
    /// `L` is still `long`.
    Tcl85,
    /// Tcl 8.6: adds `b`, and every refusal carries a `TCL FORMAT` error code.
    Tcl86,
    /// Tcl 9.x: adds the `z t j q` sizes, accepts `%llu`, and `L` is a bignum.
    #[default]
    Tcl9,
}

impl ScanConversions {
    /// Whether `verb` is a conversion character of this grammar.
    #[must_use]
    pub const fn accepts_verb(self, verb: char) -> bool {
        match verb {
            'd' | 'e' | 'f' | 'g' | 'i' | 'o' | 'u' | 'x' | 'c' | 'n' | 's' | '[' => true,
            'E' | 'G' | 'X' => !matches!(self, Self::Tcl84),
            'b' => matches!(self, Self::Tcl86 | Self::Tcl9),
            _ => false,
        }
    }

    /// Whether `size`, as written, is a size modifier of this grammar.
    #[must_use]
    pub fn accepts_size(self, size: &str) -> bool {
        match size {
            "h" | "l" | "L" => true,
            "ll" => !matches!(self, Self::Tcl84),
            "z" | "t" | "j" | "q" => matches!(self, Self::Tcl9),
            _ => false,
        }
    }

    /// Whether `L` asks for a bignum rather than a `long`.
    #[must_use]
    pub const fn upper_l_is_big(self) -> bool {
        matches!(self, Self::Tcl9)
    }

    /// Whether `%llu` passes validation.
    #[must_use]
    pub const fn accepts_unsigned_bignum(self) -> bool {
        matches!(self, Self::Tcl9)
    }

    /// Whether a refusal carries a `TCL FORMAT` error code.
    #[must_use]
    pub const fn has_error_codes(self) -> bool {
        matches!(self, Self::Tcl86 | Self::Tcl9)
    }

    /// Whether a size on `%c`, `%n`, `%s` or `%[` is refused as an `'l'
    /// modifier` rather than a `field size modifier`.
    #[must_use]
    pub const fn names_l_modifier(self) -> bool {
        matches!(self, Self::Tcl84)
    }
}

/// `scan`'s grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ScanGrammar {
    /// Integer conversion width.
    pub int_width: ScanIntWidth,
    /// Accepted conversions and sizes.
    pub conversions: ScanConversions,
}

/// `clock add`'s unit words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ClockUnits {
    /// Tcl 8.4: no `clock add`.
    None,
    /// Tcl 8.5 and 8.6: each unit's singular or plural word, no `weekdays`.
    Tcl8,
    /// Tcl 9.x: any unique prefix of the unit table, `weekdays` included.
    #[default]
    Tcl9,
}

/// `clock format` and `clock scan`'s option and specifier grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ClockFormatGrammar {
    /// Tcl 8.4: `clock format` takes `-format` and `-gmt` and hands the
    /// format to `strftime` (`%Ez` is `+0000`); `clock scan` takes only
    /// `-base` and `-gmt`; the ensemble is `clicks`, `format`, `scan` and
    /// `seconds`.
    Strftime84,
    /// Tcl 8.5 on: the clock rewrite (TIP 173) parses formats itself
    /// (`%Ez` stays `%Ez`) and adds `-locale`, `-timezone` and `clock scan
    /// -format`.
    #[default]
    Tcl85,
}

/// `clock`'s grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ClockGrammar {
    /// `clock add` units.
    pub units: ClockUnits,
    /// Option and specifier grammar.
    pub format: ClockFormatGrammar,
    /// What a rejected option word is called.
    pub option_noun: ClockOptionNoun,
    /// The free-form `clock scan` grammar (no `-format`).
    pub free_scan: ClockFreeScan,
    /// `clock monotonic` (Tcl 9.1).
    pub monotonic: bool,
}

/// The free-form `clock scan` grammar, each a release of C's `tclGetDate.y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ClockFreeScan {
    /// Tcl 8.4: C's `TclGetDate` computes the time itself; a bare year is
    /// refused and a relative day keeps the base time of day.
    GetDate84,
    /// Tcl 8.5: `::tcl::clock::Oldscan` parses for `clock.tcl`'s
    /// `FreeScan`; no ISO 8601 zone, a bare number is a time of day.
    Oldscan85,
    /// Tcl 8.6: as 8.5, with ISO 8601 zones (`+0000`) and a bare four-digit
    /// number read as `hhmm`.
    Oldscan86,
    /// Tcl 9.1: C's `ClockFreeScan` over the 9.0 grammar, validated. A number
    /// too large for a field is truncated.
    #[default]
    Tcl9,
    /// Tcl 9.0.5: as 9.1, with numbers too large for a field out of range and
    /// half-hour zones (`IST`, `NST`) kept whole.
    Tcl905,
}

/// The noun `clock`'s option parsing reports a rejected word under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ClockOptionNoun {
    /// Tcl 8.4 and 8.5: `bad switch "-x"`, error code `CLOCK badSwitch`.
    Switch,
    /// Tcl 8.6 on: `bad option "-x"`, error code `CLOCK badOption`.
    #[default]
    Option,
}

impl ClockOptionNoun {
    /// The noun in the rejection message.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Switch => "switch",
            Self::Option => "option",
        }
    }

    /// The second element of the rejection's error code.
    #[must_use]
    pub const fn error_code(self) -> &'static str {
        match self {
            Self::Switch => "badSwitch",
            Self::Option => "badOption",
        }
    }
}

/// The field letters `binary format` and `binary scan` accept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BinaryFormats {
    /// Tcl 8.4: `a A b B h H c s S i I w W f d x X @`, and no `u` suffix.
    Tcl84,
    /// Tcl 8.5 on: adds `t n m r R q Q` and the `u` suffix (TIP 129, 275).
    #[default]
    Tcl85,
    /// Tcl 9.0 on: `binary scan` adds `C`, and a single-precision field packs
    /// a number no single holds as an infinity.
    Tcl90,
}

impl BinaryFormats {
    /// Whether `letter` is a field of `binary scan`.
    #[must_use]
    pub const fn scans(self, letter: u8) -> bool {
        self.packs(letter) || (letter == b'C' && matches!(self, Self::Tcl90))
    }

    /// Whether a number beyond the largest single packs as an infinity rather
    /// than as that largest one.
    #[must_use]
    pub const fn overflows_to_infinity(self) -> bool {
        matches!(self, Self::Tcl90)
    }

    /// Whether `letter` is a field of `binary format`.
    #[must_use]
    pub const fn packs(self, letter: u8) -> bool {
        match letter {
            b'a' | b'A' | b'b' | b'B' | b'h' | b'H' | b'c' | b's' | b'S' | b'i' | b'I' | b'w'
            | b'W' | b'f' | b'd' | b'x' | b'X' | b'@' => true,
            b't' | b'n' | b'm' | b'r' | b'R' | b'q' | b'Q' => !matches!(self, Self::Tcl84),
            _ => false,
        }
    }

    /// Whether a `u` after an integer field selects an unsigned reading.
    #[must_use]
    pub const fn has_unsigned_suffix(self) -> bool {
        !matches!(self, Self::Tcl84)
    }
}

/// `binary`'s grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BinaryGrammar {
    /// Accepted field letters and suffixes.
    pub formats: BinaryFormats,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TclVersion;

    #[test]
    fn releases_select_the_measured_kernel_grammars() {
        let width = |version: TclVersion| version.release_policy().scan.int_width;
        assert_eq!(width(TclVersion::V8_4), ScanIntWidth::Wrap32Narrow);
        assert_eq!(width(TclVersion::V8_5), ScanIntWidth::Full);
        assert_eq!(width(TclVersion::V8_6), ScanIntWidth::Full);
        assert_eq!(width(TclVersion::V9_0), ScanIntWidth::Saturate32);
        assert_eq!(width(TclVersion::V9_1), ScanIntWidth::Saturate32);
        let conversions = |version: TclVersion| version.release_policy().scan.conversions;
        assert_eq!(conversions(TclVersion::V8_4), ScanConversions::Tcl84);
        assert_eq!(conversions(TclVersion::V8_5), ScanConversions::Tcl85);
        assert_eq!(conversions(TclVersion::V8_6), ScanConversions::Tcl86);
        assert_eq!(conversions(TclVersion::V9_0), ScanConversions::Tcl9);
        assert_eq!(conversions(TclVersion::V9_1), ScanConversions::Tcl9);
        let clock = |version: TclVersion| version.release_policy().clock;
        assert_eq!(
            clock(TclVersion::V8_4),
            ClockGrammar {
                units: ClockUnits::None,
                format: ClockFormatGrammar::Strftime84,
                option_noun: ClockOptionNoun::Switch,
                free_scan: ClockFreeScan::GetDate84,
                monotonic: false,
            }
        );
        assert_eq!(clock(TclVersion::V8_5).free_scan, ClockFreeScan::Oldscan85);
        assert_eq!(clock(TclVersion::V8_6).free_scan, ClockFreeScan::Oldscan86);
        assert_eq!(clock(TclVersion::V9_0).free_scan, ClockFreeScan::Tcl905);
        assert_eq!(clock(TclVersion::V9_1).free_scan, ClockFreeScan::Tcl9);
        assert!(!clock(TclVersion::V9_0).monotonic);
        assert!(clock(TclVersion::V9_1).monotonic);
        assert_eq!(clock(TclVersion::V8_6).units, ClockUnits::Tcl8);
        assert_eq!(clock(TclVersion::V9_0).units, ClockUnits::Tcl9);
        assert_eq!(clock(TclVersion::V8_5).format, ClockFormatGrammar::Tcl85);
        assert_eq!(clock(TclVersion::V8_5).option_noun, ClockOptionNoun::Switch);
        assert_eq!(clock(TclVersion::V8_6).option_noun, ClockOptionNoun::Option);
        for version in TclVersion::ALL {
            let formats = version.release_policy().binary.formats;
            assert_eq!(formats.packs(b'm'), version >= TclVersion::V8_5);
            assert_eq!(formats.scans(b'C'), version >= TclVersion::V9_0);
            assert!(formats.packs(b'w'));
            assert!(!formats.packs(b'u'));
        }
    }
}
