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

//! `incr` of an absent variable creates it from 8.5 and raises under 8.4, as
//! the registry's `safe_on_uninit` fact for `incr` says (#2313); 8.4 also
//! propagates a read-trace error the later releases swallow. Every row matches
//! tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

const SCRIPT: &str = r#"
    set out {}
    proc t {label script} {
        set code [catch {uplevel #0 $script} m]
        lappend ::out "$label: $code [list $m] [info exists ::n]"
    }
    t top {incr n}
    unset -nocomplain n
    t dynamic {set c incr; $c n 5}
    unset -nocomplain n
    proc p {} {incr x; return $x}
    t local {p}
    proc pa {} {array set a {k 1}; incr a(z); return $a(z)}
    t local-elem {pa}
    array set a {k 1}
    t elem {incr a(z)}
    t elem-array-missing {incr nosuch(z)}
    proc u {} {upvar 1 fresh f; incr f}
    t upvar {u}
    set e 4
    t existing {incr e}
    proc tr args {error STOP}
    set tv 1
    trace add variable tv read tr
    t read-trace {incr tv}
    join $out \n
"#;

fn run_at(version: TclVersion) -> String {
    let mut interp = Interp::new();
    interp.set_runtime_version(version);
    let code = interp.eval_str(SCRIPT.as_bytes());
    let result = String::from_utf8_lossy(&interp.result_bytes()).into_owned();
    assert_eq!(code, Code::Ok, "{version:?}: {result}");
    result
}

#[test]
fn incr_of_an_absent_cell_follows_the_selected_release() {
    assert_eq!(
        run_at(TclVersion::V8_4),
        "top: 1 {can't read \"n\": no such variable} 0\n\
         dynamic: 1 {can't read \"n\": no such variable} 0\n\
         local: 1 {can't read \"x\": no such variable} 0\n\
         local-elem: 1 {can't read \"a(z)\": no such element in array} 0\n\
         elem: 1 {can't read \"a(z)\": no such element in array} 0\n\
         elem-array-missing: 1 {can't read \"nosuch(z)\": no such variable} 0\n\
         upvar: 1 {can't read \"f\": no such variable} 0\n\
         existing: 0 5 0\n\
         read-trace: 1 {can't read \"tv\": STOP} 0"
    );
    for version in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        assert_eq!(
            run_at(version),
            "top: 0 1 1\n\
             dynamic: 0 5 1\n\
             local: 0 1 0\n\
             local-elem: 0 1 0\n\
             elem: 0 1 0\n\
             elem-array-missing: 0 1 0\n\
             upvar: 0 1 0\n\
             existing: 0 5 0\n\
             read-trace: 0 1 0",
            "{version:?}"
        );
    }
}
