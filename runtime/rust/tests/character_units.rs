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

//! The word, class, glob, regsub and reverse commands read the emulated
//! release's character units (#2177): 8.4 and 8.5 read U+1D11E as its four
//! UTF-8 bytes, each a Latin-1 character, 8.6 as a surrogate pair and 9.x as
//! one scalar. 8.6 classifies the pair whole in `string is`, by its low
//! sixteen bits, but each half in the compiled class test, and its `lsearch`,
//! `switch`, `array` and `dict` globs read it whole. 8.6's `string match`
//! reads units only where the compiled form finds either operand a string
//! or the command finds the subject untyped or a string, and otherwise
//! reads it whole.
//!
//! Measured on tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, and compared
//! again with each installed `tclsh`.
//!
//! The probe branches with `if`, which the no-libtommath build lacks.
#![cfg(have_tommath)]

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};
use tcl_runtime::CompletionCode;

const SCRIPT: &str = r#"set s "a${g}b c"
string length $s
proc hex v {binary scan [encoding convertto utf-8 $v] H* h; return $h}
proc compiled {s g} {
    set p "a${g}b c"
    list [string wordstart $s 3] [string wordend $s 0] [string wordstart $s 1] \
        [string is alnum "${g}x"] [string is print $g] [string is alpha -strict $g] \
        [string match "a?b*" $p] [string match "a??b*" $p] [string match "a????b*" $p]
}
set is is
set match match
set out [list [compiled $s $g] [string $is alnum "${g}x"] [string $is print $g] \
    [string is alpha -failindex f "a$g!"] $f \
    [string $match "a?b*" $s] [string $match "a??b*" $s] [string $match "a????b*" $s] \
    [regsub -all . "a${g}b" Z] [hex [regsub b "a${g}b" Z]] \
    [hex [regsub {(.)b} "a${g}b" {[&|\1]}]] [hex [regsub a "a${g}b" $g]] \
    [hex [regsub -start 2 . "a${g}b" Z]] \
    [if {[catch {string reverse "a${g}b"} r]} {set r -} else {hex $r}]]
set t "a${g}b"
array set A [list $t 1]
set l "a${g}b"
llength $l
lappend out [lsearch -glob [list $t] a????b] [lsearch -glob [list $t] a?b] \
    [switch -glob -- $t a?b {set x 1} a??b {set x 2} a????b {set x 4} default {set x 0}] \
    [llength [array names A a?b]] [llength [array names A a????b]] [llength [array get A a????b]] \
    [if {[catch {llength [dict keys [dict create $t 1] a?b]} r]} {set r -} else {set r}] \
    [string $match "a\[\ud7ff-\ue000\]*" $s] [string $match "a\[\ue000-$g\]*" $s] \
    [string match a?b $t] [string match a??b $t] [string $match a?b $t] [string $match a??b $t] \
    [string $match a?b $l] [string $match a??b $l]
"#;

const TCL8: &str = "{3 2 0 0 0 0 0 0 1} 0 0 0 2 0 0 1 ZZZZZZ 61c3b0c29dc284c29e5a \
                    61c3b0c29dc2845bc29e627cc29e5d c3b0c29dc284c29ec3b0c29dc284c29e62 61c3b05ac284c29e62";
const TCL86: &str = "{3 1 1 0 0 0 1 0 0} 1 1 0 2 0 1 0 ZZZZ 61f09d849e5a \
                     61eda0b45bedb49e627cedb49e5d f09d849ef09d849e62 61eda0b45a62";
const TCL9: &str = "{3 1 1 0 1 0 1 0 0} 0 1 0 1 1 0 0 ZZZ 61f09d849e5a \
                    615bf09d849e627cf09d849e5d f09d849ef09d849e62 61f09d849e5a";

#[test]
fn string_and_regsub_commands_read_the_releases_character_units() {
    for (release, want, tail) in [
        (TclVersion::V8_4, TCL8, "- 0 -1 4 0 1 2 - 0 1 0 0 0 0 0 0"),
        (
            TclVersion::V8_5,
            TCL8,
            "62c29ec284c29dc3b061 0 -1 4 0 1 2 0 0 1 0 0 0 0 0 0",
        ),
        (
            TclVersion::V8_6,
            TCL86,
            "62f09d849e61 -1 0 1 1 0 0 1 1 1 1 0 0 1 1 0",
        ),
        (
            TclVersion::V9_0,
            TCL9,
            "62f09d849e61 -1 0 1 1 0 0 1 0 1 1 0 1 0 1 0",
        ),
        (
            TclVersion::V9_1,
            TCL9,
            "62f09d849e61 -1 0 1 1 0 0 1 0 1 1 0 1 0 1 0",
        ),
    ] {
        let want = format!("{want} {tail}");
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        assert_eq!(interp.eval_str(b"encoding system utf-8"), Code::Ok);
        let script = format!("set g \"\u{1D11E}\"\n{SCRIPT}");
        let completion = interp.eval_stdin(script.as_bytes(), |_, _| {});
        let ours = String::from_utf8(completion.result).expect("utf-8");
        assert_eq!(completion.code, CompletionCode::Ok, "{release:?}: {ours}");
        assert_eq!(ours, want, "{release:?}");
        let Some(tclsh) = tcl_test_support::witness_tclsh(release) else {
            continue;
        };
        let script = format!(
            "set g [encoding convertfrom utf-8 \"\\xf0\\x9d\\x84\\x9e\"]\n{SCRIPT}puts $out\n"
        );
        let theirs = tcl_test_support::run_script(&tclsh.path, script.as_bytes())
            .expect("tclsh runs")
            .strict_text()
            .expect("tclsh answers");
        assert_eq!(ours, theirs, "{release:?} against tclsh");
    }
}
