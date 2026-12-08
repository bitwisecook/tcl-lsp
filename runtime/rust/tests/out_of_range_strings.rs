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

//! 8.4's `Tcl_GetDoubleFromObj` refuses a spelling `strtod` reads only with
//! `ERANGE` (#2483): `format`, `lsort -real`, `lsearch -real` and `binary
//! format` raise the range error, arithmetic and math functions find no
//! number and `<` compares strings, while the boolean read takes the
//! rounded double. 8.5 reads each as a number. Measured on tclsh 8.4.20 and
//! 8.5.19, whose answers 8.6.18, 9.0.5 and 9.1.0 share.

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

const SCRIPT: &str = r#"proc probe {x} {
    foreach s {
        {expr {$x * 1}} {expr {sin($x)}} {format %f $x} {lsort -real [list $x 1]}
        {lsearch -exact -real [list $x 1] 1} {string length [binary format d $x]}
        {expr {$x < 1}} {expr {!$x}}
    } {
        set ::errorCode NONE
        set rc [catch $s r]
        lappend ::out "$x | $s | $rc $r | $::errorCode"
    }
}
foreach v {1e-320 1e-400 1e400} {
    probe $v
    lappend ::out "$v | top < | [expr {$v < 1}]"
}
join $::out \n
"#;

fn run(version: TclVersion) -> String {
    let mut interp = Interp::new();
    interp.set_runtime_version(version);
    assert_eq!(interp.eval_str(SCRIPT.as_bytes()), Code::Ok, "{version:?}");
    String::from_utf8_lossy(&interp.result_bytes()).into_owned()
}

#[test]
fn tcl_8_4_refuses_an_out_of_range_double_string() {
    assert_eq!(
        run(TclVersion::V8_4),
        r#"1e-320 | expr {$x * 1} | 1 can't use floating-point value as operand of "*" | NONE
1e-320 | expr {sin($x)} | 1 argument to math function didn't have numeric value | NONE
1e-320 | format %f $x | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e-320 | lsort -real [list $x 1] | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e-320 | lsearch -exact -real [list $x 1] 1 | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e-320 | string length [binary format d $x] | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e-320 | expr {$x < 1} | 0 0 | NONE
1e-320 | expr {!$x} | 0 0 | NONE
1e-320 | top < | 0
1e-400 | expr {$x * 1} | 1 can't use non-numeric string as operand of "*" | NONE
1e-400 | expr {sin($x)} | 1 argument to math function didn't have numeric value | NONE
1e-400 | format %f $x | 1 floating-point value too small to represent | ARITH UNDERFLOW {floating-point value too small to represent}
1e-400 | lsort -real [list $x 1] | 1 floating-point value too small to represent | ARITH UNDERFLOW {floating-point value too small to represent}
1e-400 | lsearch -exact -real [list $x 1] 1 | 1 floating-point value too small to represent | ARITH UNDERFLOW {floating-point value too small to represent}
1e-400 | string length [binary format d $x] | 1 floating-point value too small to represent | ARITH UNDERFLOW {floating-point value too small to represent}
1e-400 | expr {$x < 1} | 0 0 | NONE
1e-400 | expr {!$x} | 0 1 | NONE
1e-400 | top < | 0
1e400 | expr {$x * 1} | 1 can't use non-numeric string as operand of "*" | NONE
1e400 | expr {sin($x)} | 1 argument to math function didn't have numeric value | NONE
1e400 | format %f $x | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e400 | lsort -real [list $x 1] | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e400 | lsearch -exact -real [list $x 1] 1 | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e400 | string length [binary format d $x] | 1 floating-point value too large to represent | ARITH OVERFLOW {floating-point value too large to represent}
1e400 | expr {$x < 1} | 0 0 | NONE
1e400 | expr {!$x} | 0 0 | NONE
1e400 | top < | 0"#
    );
}

#[test]
fn later_releases_read_an_out_of_range_double_string_as_a_number() {
    let expected = r#"1e-320 | expr {$x * 1} | 0 1e-320 | NONE
1e-320 | expr {sin($x)} | 0 1e-320 | NONE
1e-320 | format %f $x | 0 0.000000 | NONE
1e-320 | lsort -real [list $x 1] | 0 1e-320 1 | NONE
1e-320 | lsearch -exact -real [list $x 1] 1 | 0 1 | NONE
1e-320 | string length [binary format d $x] | 0 8 | NONE
1e-320 | expr {$x < 1} | 0 1 | NONE
1e-320 | expr {!$x} | 0 0 | NONE
1e-320 | top < | 1
1e-400 | expr {$x * 1} | 0 0.0 | NONE
1e-400 | expr {sin($x)} | 0 0.0 | NONE
1e-400 | format %f $x | 0 0.000000 | NONE
1e-400 | lsort -real [list $x 1] | 0 1e-400 1 | NONE
1e-400 | lsearch -exact -real [list $x 1] 1 | 0 1 | NONE
1e-400 | string length [binary format d $x] | 0 8 | NONE
1e-400 | expr {$x < 1} | 0 1 | NONE
1e-400 | expr {!$x} | 0 1 | NONE
1e-400 | top < | 1
1e400 | expr {$x * 1} | 0 Inf | NONE
1e400 | expr {sin($x)} | 1 domain error: argument not in valid range | ARITH DOMAIN {domain error: argument not in valid range}
1e400 | format %f $x | 0 inf | NONE
1e400 | lsort -real [list $x 1] | 0 1 1e400 | NONE
1e400 | lsearch -exact -real [list $x 1] 1 | 0 1 | NONE
1e400 | string length [binary format d $x] | 0 8 | NONE
1e400 | expr {$x < 1} | 0 0 | NONE
1e400 | expr {!$x} | 0 0 | NONE
1e400 | top < | 0"#;
    for version in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        assert_eq!(run(version), expected, "{version:?}");
    }
}
