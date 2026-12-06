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

//! Tcl 8.4's glibc `strftime` readings of the locale modifiers and composite
//! conversions. 8.5 on renders through [`super::format9`].

use super::{Civil, MONTHS, WEEKDAYS, hour12};

/// Whether glibc reads the locale modifier `modifier` (`E` or `O`) before
/// `letter`, dropping it; any other pair renders verbatim (tclsh 8.4.20: `%Ez`
/// is `+0000`, `%OC` is `19`, `%EE` stays `%EE`).
pub(super) fn modifies(modifier: char, letter: char) -> bool {
    if modifier == 'E' {
        return matches!(letter, 'C' | 'c' | 'x' | 'X' | 'y' | 'Y' | 'z');
    }
    matches!(
        letter,
        'C' | 'd' | 'e' | 'H' | 'I' | 'k' | 'l' | 'm' | 'M' | 'S' | 'u' | 'w' | 'y' | 'z'
    )
}

/// glibc's C-locale composites: `%D`/`%x` take a two-digit year and `%r` an
/// upper-case `AM`/`PM`.
pub(super) fn composite(c: &Civil, spec: char) -> String {
    match spec {
        'c' => format!(
            "{} {} {:2} {:02}:{:02}:{:02} {}",
            &WEEKDAYS[c.weekday as usize][..3],
            &MONTHS[(c.month - 1) as usize][..3],
            c.day,
            c.hour,
            c.min,
            c.sec,
            c.year
        ),
        'r' => format!(
            "{:02}:{:02}:{:02} {}",
            hour12(c.hour),
            c.min,
            c.sec,
            if c.hour < 12 { "AM" } else { "PM" }
        ),
        _ => format!("{:02}/{:02}/{:02}", c.month, c.day, c.year.rem_euclid(100)),
    }
}
