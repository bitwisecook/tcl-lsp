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
//! the wide range modulo 2^64, 8.5's `format %d` takes its digits from the
//! same spelling, and 8.4's double read parses it (#2485). Measured on tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
//! 9.1.0.

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

#[cfg(have_tommath)]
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

#[cfg(have_tommath)]
fn run(version: TclVersion) -> String {
    let mut interp = Interp::new();
    interp.set_runtime_version(version);
    assert_eq!(interp.eval_str(SCRIPT.as_bytes()), Code::Ok, "{version:?}");
    String::from_utf8_lossy(&interp.result_bytes()).into_owned()
}

#[cfg(have_tommath)]
#[test]
fn classic_wide_operations_wrap_under_tcl_8_4() {
    let script = br#"set n 9223372036854775807
list [expr {1 << 62}] [expr {1 << 63}] [expr {1 << 64}] [expr {1 << 65}] \
    [expr {-2 >> 63}] [expr {-2 >> 64}] [expr {2 >> 64}] \
    [catch {expr {1 << -1}} left] $left [catch {expr {-2 >> -64}} right] $right \
    [expr {9223372036854775807 + 1}] [expr {-9223372036854775807 - 2}] [expr {0x4000000000000000 * 2}] \
    [expr {(-9223372036854775807 - 1) / -1}] [incr n] [expr {$n < 0}]
"#;
    let classic = b"4611686018427387904 -8 0 0 -1 -1 0 0 -8 0 -2 \
        -8 9223372036854775807 -8 -8 -8 1";
    let modern = b"4611686018427387904 9223372036854775808 18446744073709551616 \
        36893488147419103232 -1 -1 0 1 {negative shift argument} 1 {negative shift argument} \
        9223372036854775808 -9223372036854775809 9223372036854775808 9223372036854775808 \
        9223372036854775808 0";
    for (release, expected) in [
        (TclVersion::V8_4, classic.as_slice()),
        (TclVersion::V8_5, modern.as_slice()),
        (TclVersion::V8_6, modern.as_slice()),
        (TclVersion::V9_0, modern.as_slice()),
        (TclVersion::V9_1, modern.as_slice()),
    ] {
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        assert_eq!(interp.eval_str(script), Code::Ok, "{release:?}");
        assert_eq!(
            String::from_utf8_lossy(&interp.result_bytes()),
            String::from_utf8_lossy(expected),
            "{release:?}"
        );
    }
}

/// Its script needs `expr`, so the numeric tower.
#[cfg(have_tommath)]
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

const READS_SCRIPT: &str = r"proc wmin {} {set n -9223372036854775807; incr n -1; return $n}
proc lmin {} {set n -9223372036854775808; lsort -integer [list $n]; return $n}
proc hex {b} {binary scan $b H* h; return $h}
set out {}
foreach p {wmin lmin} {
    lappend out [list $p [format %.0f [$p]] [hex [binary format d [$p]]] [hex [binary format d1 [list [$p]]]]]
    lappend out [list $p [hex [binary format w [$p]]] [hex [binary format W1 [list [$p]]]] [hex [binary format i [$p]]] [hex [binary format c1 [list [$p]]]]]
    lappend out [list $p [lsort -integer [list [$p] -9]] [lsort -integer -decreasing -unique [list -9 [$p] -8]]]
    lappend out [list $p [lsort -real [list [$p] -9]] [lsort -real -unique [list -8 [$p]]]]
    lappend out [list $p [catch {return -code [$p]} r] $r]
}
lappend out [lsort -real {0x10 1}]
lappend out [lsort -integer {1 3000000000 -5}]
join $out \n
";

/// A double read of a held integer parses its spelling on 8.4 and widens the
/// held integer from 8.5; an integer read (a `binary format` integer field, an
/// `lsort -integer` key) takes the held integer on every release.
#[test]
fn int64_min_reads_as_each_release_reads_it() {
    for (releases, expected) in [
        (
            &[TclVersion::V8_4][..],
            r#"wmin -8 00000000000020c0 00000000000020c0
wmin 0000000000000080 8000000000000000 00000000 00
wmin {-8 -9} {-8 -9 -8}
wmin {-9 -8} -8
wmin 1 {bad completion code "-8": must be ok, error, return, break, continue, or an integer}
lmin -9223372036854775808 000000000000e0c3 000000000000e0c3
lmin 0000000000000080 8000000000000000 00000000 00
lmin {-9223372036854775808 -9} {-8 -9 -9223372036854775808}
lmin {-9223372036854775808 -9} {-9223372036854775808 -8}
lmin 1 {bad completion code "-9223372036854775808": must be ok, error, return, break, continue, or an integer}
1 0x10
-5 1 3000000000"#,
        ),
        (
            &[TclVersion::V8_5][..],
            r#"wmin -9223372036854775808 000000000000e0c3 000000000000e0c3
wmin 0000000000000080 8000000000000000 00000000 00
wmin {-8 -9} {-8 -9 -8}
wmin {-8 -9} {-8 -8}
wmin 1 {bad completion code "-8": must be ok, error, return, break, continue, or an integer}
lmin -9223372036854775808 000000000000e0c3 000000000000e0c3
lmin 0000000000000080 8000000000000000 00000000 00
lmin {-9223372036854775808 -9} {-8 -9 -9223372036854775808}
lmin {-9223372036854775808 -9} {-9223372036854775808 -8}
lmin 1 {bad completion code "-9223372036854775808": must be ok, error, return, break, continue, or an integer}
1 0x10
-5 1 3000000000"#,
        ),
        (
            &[TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1][..],
            r#"wmin -9223372036854775808 000000000000e0c3 000000000000e0c3
wmin 0000000000000080 8000000000000000 00000000 00
wmin {-9223372036854775808 -9} {-8 -9 -9223372036854775808}
wmin {-9223372036854775808 -9} {-9223372036854775808 -8}
wmin 1 {bad completion code "-9223372036854775808": must be ok, error, return, break, continue, or an integer}
lmin -9223372036854775808 000000000000e0c3 000000000000e0c3
lmin 0000000000000080 8000000000000000 00000000 00
lmin {-9223372036854775808 -9} {-8 -9 -9223372036854775808}
lmin {-9223372036854775808 -9} {-9223372036854775808 -8}
lmin 1 {bad completion code "-9223372036854775808": must be ok, error, return, break, continue, or an integer}
1 0x10
-5 1 3000000000"#,
        ),
    ] {
        for &release in releases {
            let mut interp = Interp::new();
            interp.set_runtime_version(release);
            assert_eq!(
                interp.eval_str(READS_SCRIPT.as_bytes()),
                Code::Ok,
                "{release:?}"
            );
            let result = String::from_utf8_lossy(&interp.result_bytes()).into_owned();
            assert_eq!(result, expected, "{release:?}");
        }
    }
}
