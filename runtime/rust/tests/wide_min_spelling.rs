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

//! 8.4 and 8.5 spell a computed `INT64_MIN` `-8`, 8.4 reads a literal past
//! the wide range modulo 2^64, and 8.5's `format %d` takes its digits from the
//! same spelling (#2485). Measured on tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
//! 9.1.0.

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

const SCRIPT: &str = r#"proc p {} {set a [expr {-9223372036854775807-1}]; return "$a [expr {$a + 0}] [format %d $a]"}
set n [expr {-9223372036854775807-1}]
set out [list [expr {-9223372036854775807-1}] [expr {-9223372036854775808}] \
    [expr {wide(-9223372036854775807-1)}] [expr {~9223372036854775807}] \
    [format "%d %i %05d %.3d %+d|%x %X %o %u" $n $n $n $n $n $n $n $n $n] \
    [catch {format %ld $n} r]$r [catch {format "%lld %llx" $n $n} r]$r \
    [list $n [expr {$n + 0}] [expr {$n == -8}] [string equal $n -8]] \
    [expr {9223372036854775808}] [expr {18446744073709551615}] \
    [catch {expr {18446744073709551616}} r]$r [p]]
join $out \n
"#;

fn run(version: TclVersion) -> String {
    let mut interp = Interp::new();
    interp.set_runtime_version(version);
    assert_eq!(interp.eval_str(SCRIPT.as_bytes()), Code::Ok, "{version:?}");
    String::from_utf8_lossy(&interp.result_bytes()).into_owned()
}

#[test]
fn int64_min_is_spelled_as_each_release_spells_it() {
    for (releases, expected) in [
        (
            &[TclVersion::V8_4][..],
            r#"-8
-8
-8
-8
-9223372036854775808 -9223372036854775808 -9223372036854775808 -9223372036854775808 -9223372036854775808|8000000000000000 8000000000000000 1000000000000000000000 9223372036854775808
0-9223372036854775808
1bad field specifier "l"
-8 -8 0 1
-8
-1
1integer value too large to represent
-8 -8 -9223372036854775808"#,
        ),
        (
            &[TclVersion::V8_5][..],
            r"-8
-8
-8
-8
-8 -8 -0008 -008 -8|8000000000000000 8000000000000000 1000000000000000000000 9223372036854775808
0-8
0-8 -8000000000000000
-8 -8 0 1
9223372036854775808
18446744073709551615
018446744073709551616
-8 -8 -8",
        ),
        (
            &[TclVersion::V8_6][..],
            r"-9223372036854775808
-9223372036854775808
-9223372036854775808
-9223372036854775808
-9223372036854775808 -9223372036854775808 -9223372036854775808 -9223372036854775808 -9223372036854775808|8000000000000000 8000000000000000 1000000000000000000000 9223372036854775808
0-9223372036854775808
0-9223372036854775808 -8000000000000000
-9223372036854775808 -9223372036854775808 0 0
9223372036854775808
18446744073709551615
018446744073709551616
-9223372036854775808 -9223372036854775808 -9223372036854775808",
        ),
        (
            &[TclVersion::V9_0, TclVersion::V9_1][..],
            r"-9223372036854775808
-9223372036854775808
-9223372036854775808
-9223372036854775808
0 0 00000 000 +0|0 0 0 0
0-9223372036854775808
0-9223372036854775808 -8000000000000000
-9223372036854775808 -9223372036854775808 0 0
9223372036854775808
18446744073709551615
018446744073709551616
-9223372036854775808 -9223372036854775808 0",
        ),
    ] {
        for &release in releases {
            assert_eq!(run(release), expected, "{release:?}");
        }
    }
}
