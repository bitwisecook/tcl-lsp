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

//! Tcl 8.4 and 8.5 read every hex digit after `\x` and keep the low 16 bits;
//! `\u` and `\U` need all their digits. The engine gates it on `REG_LONGHEX`.
//! Oracle: tclsh 8.4.20 and 8.5.19 against 8.6.18 and 9.0.5.

use tcl_regex::defs::{REG_ADVANCED, REG_LONGHEX};
use tcl_regex::{ExecOutcome, Regex};

/// Whether the pattern matches, or `None` when it does not compile.
fn matches(pattern: &str, subject: &str, cflags: i32) -> Option<bool> {
    let subject: Vec<u32> = subject.chars().map(u32::from).collect();
    let compiled = Regex::compile_str(pattern, REG_ADVANCED | cflags).ok()?;
    Some(matches!(
        compiled.exec(&subject, 0, 0),
        ExecOutcome::Matched(_)
    ))
}

#[test]
fn hex_escapes_follow_the_release() {
    for (pattern, subject, legacy, bounded) in [
        (r"^\x041$", "A", Some(true), Some(false)),
        (r"^a\x00b$", "a\u{b}", Some(true), Some(false)),
        (r"a\x00b", "a\0b", Some(false), Some(true)),
        (r"^\x10041$", "A", Some(true), Some(false)),
        (r"^\x4100000041$", "A", Some(true), Some(false)),
        (r"^[\x041]$", "A", Some(true), Some(false)),
        (r"[\x41-\x043]", "B", Some(true), None),
        (r"\u41", "A", None, Some(true)),
        (r"\U41", "A", None, Some(true)),
        (r"\u0041", "A", Some(true), Some(true)),
        (r"^\u00411$", "A1", Some(true), Some(true)),
        (r"\U00000041", "A", Some(true), Some(true)),
        (r"^\U00010041$", "A", Some(true), Some(false)),
        (r"\x", "x", None, None),
        (r"\xg", "x", None, None),
    ] {
        assert_eq!(matches(pattern, subject, REG_LONGHEX), legacy, "{pattern}");
        assert_eq!(matches(pattern, subject, 0), bounded, "{pattern}");
    }
}
