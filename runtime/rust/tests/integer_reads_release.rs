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

//! The releases' integer readers through the shared command cores:
//! `string is integer` reads a C `int` through 8.6 (8.4 and 8.5 also take a
//! magnitude up to 2^64 − 1), `string is wideinteger` an unsigned wide before
//! 9.0, `-failindex` stops where each release's reader stops, and 8.4 and 8.5
//! `lreplace` refuse a first index past the end. Each row was measured on
//! tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

fn run_at(version: TclVersion, script: &str) -> String {
    let mut interp = Interp::new();
    interp.set_runtime_version(version);
    let code = interp.eval_str(script.as_bytes());
    let result = String::from_utf8_lossy(&interp.result_bytes()).into_owned();
    assert_eq!(code, Code::Ok, "{version:?}: {result}");
    result
}

fn assert_rows(script: &str, want: [&str; 5]) {
    for (version, want) in TclVersion::ALL.into_iter().zip(want) {
        assert_eq!(run_at(version, script), want, "{version:?}: {script}");
    }
}

#[test]
fn string_is_integer_reads_the_releases_width() {
    const UP_TO_8_5: &str = "1 1 0 1 0 1 0 1 1 0 1";
    const ON_8_6: &str = "1 1 0 1 0 0 0 1 1 0 1";
    const FROM_9_0: &str = "1 1 1 1 1 1 1 1 1 0 1";
    assert_rows(
        "set r {}\nforeach v {2147483647 4294967295 4294967296 -4294967295 \
         9223372036854775807 18446744073709551615 18446744073709551616 0x7fffffff \
         { 12 } 12x {}} {lappend r [string is integer $v]}\nset r",
        [UP_TO_8_5, UP_TO_8_5, ON_8_6, FROM_9_0, FROM_9_0],
    );
}

#[test]
fn string_is_wideinteger_is_unsigned_before_9_0() {
    assert_rows(
        "set r {}\nforeach v {9223372036854775807 9223372036854775808 \
         18446744073709551615 -18446744073709551615 18446744073709551616} \
         {lappend r [catch {string is wideinteger $v}]}\nset r",
        [
            "1 1 1 1 1",
            "0 0 0 0 0",
            "0 0 0 0 0",
            "0 0 0 0 0",
            "0 0 0 0 0",
        ],
    );
    assert_rows(
        "set r {}\nforeach v {9223372036854775807 9223372036854775808 \
         18446744073709551615 -18446744073709551615 18446744073709551616} \
         {catch {lappend r [string is wideinteger $v]}}\nset r",
        ["", "1 1 1 1 0", "1 1 1 1 0", "1 0 0 0 0", "1 0 0 0 0"],
    );
}

#[test]
fn failindex_stops_where_the_releases_reader_stops() {
    assert_rows(
        "set r {}\nforeach v {12x 4294967296 99999999999999999999x { 12 x} abc 0x 0x1g \
         077 089 { -12} 9223372036854775808} {\nunset -nocomplain f\n\
         set ok [string is integer -failindex f $v]\n\
         lappend r $ok:[switch [info exists f] 1 {set f} 0 {format -}]\n}\nset r",
        [
            "0:2 0:-1 0:-1 0:4 0:0 0:1 0:3 1:- 0:1 1:- 0:-1",
            "0:2 0:-1 0:20 0:4 0:0 0:1 0:3 1:- 0:1 1:- 0:-1",
            "0:2 0:-1 0:20 0:4 0:0 0:1 0:3 1:- 0:1 1:- 0:-1",
            "0:2 1:- 0:20 0:4 0:0 0:1 0:3 1:- 1:- 1:- 1:-",
            "0:2 1:- 0:20 0:4 0:0 0:1 0:3 1:- 1:- 1:- 1:-",
        ],
    );
}

#[test]
fn lreplace_past_the_end_follows_the_release() {
    const FROM_8_6: &str = "0:a b c x|0:a b c|0:x|0:a b x c";
    assert_rows(
        "set r {}\nforeach args {{{a b c} 5 6 x} {{a b c} 3 3} {{} 1 1 x} {{a b c} 2 1 x}} {\n\
         set rc [catch {eval lreplace $args} m]\n\
         lappend r [switch $rc 0 {format %s:%s $rc $m} default \
         {format %s:%s:%s $rc $m $::errorCode}]\n}\njoin $r |",
        [
            "1:list doesn't contain element 5:NONE|1:list doesn't contain element 3:NONE|0:x|0:a b x c",
            "1:list doesn't contain element 5:NONE|1:list doesn't contain element 3:NONE|0:x|0:a b x c",
            FROM_8_6,
            FROM_8_6,
            FROM_8_6,
        ],
    );
}
