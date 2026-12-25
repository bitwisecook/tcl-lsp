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

//! #3016: how many hex digits a `\x`, `\u` or `\U` in a pattern reads, as
//! tclsh 8.4.20, 8.5.19, 8.6.18 and 9.0.5 print it.

use crate::common;
use tcl_dialect::TclVersion;

const HEX_ESCAPES: &str = r#"foreach {re s} {
 {^\x041$} A {^a\x00b$} a\u000b {a\x00b} a\u0000b {[\x41-\x043]} B {\u41} A {\u0041} A
} { puts -nonewline "[catch {regexp -- $re [subst $s]} m]"; if {![string match *compile* $m]} {puts -nonewline $m}; puts -nonewline { } }"#;

#[test]
fn hex_escapes_follow_the_release() {
    crate::install_surfaces();
    for version in TclVersion::ALL {
        let expected = if matches!(version, TclVersion::V8_4 | TclVersion::V8_5) {
            "01 01 00 01 1 01 "
        } else {
            "00 00 01 1 01 01 "
        };
        let printed = common::vm_output(HEX_ESCAPES, version.dialect_profile_name());
        assert_eq!(printed.trim_end(), expected.trim_end(), "{version:?}");
    }
}
