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

//! A relative qualified variable name also resolves from the global namespace
//! under Tcl 8.4-8.6 when the context path holds no such variable; 9.0 dropped
//! that alternate path (TIP 278). `upvar 1` from a proc called inside a
//! namespace selects through the same rule (#2311). The rows run on the
//! runtime and, where present, on the pinned tclsh of each release.

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

const SCRIPT: &str = r#"
namespace eval ::rel {variable q rootrel; variable a; array set a {k ak}}
namespace eval ::rel::sub {variable q subq}
namespace eval ::x {proc caller {} {::rootlink}}
namespace eval ::y {namespace eval rel {}; proc caller {} {::rootlink}}
proc ::rootlink {} {upvar 1 rel::q alias; return $alias}
namespace eval ::x {proc rd {} {set rel::q}}
set out {}
proc row {label script} {
    set code [catch {uplevel #0 $script} m]
    lappend ::out "$label: $code [list $m]"
}
row upvar-missing-child {::x::caller}
row upvar-empty-child {list [::y::caller] [info exists ::y::rel::q]}
row create-missing-child {namespace eval ::x {set rel::new N}}
row write-empty-child {namespace eval ::y {set rel::q W}; list $::rel::q [info exists ::y::rel::q]}
row create-empty-child {namespace eval ::y {set rel::fresh F}; list [info exists ::y::rel::fresh] [info exists ::rel::fresh]}
row element {namespace eval ::x {set rel::a(k)}}
row nested {namespace eval ::y {set rel::sub::q}}
row exists {list [namespace eval ::x {info exists rel::q}] [namespace eval ::y {info exists rel::q}]}
row proc-read {::x::rd}
row array {namespace eval ::x {array names rel::a}}
row upvar-zero {namespace eval ::x {upvar 0 rel::q lq; set lq}}
row unset {namespace eval ::x {unset rel::q}; info exists ::rel::q}
set out [join $out \n]
"#;

const TCL8: &str = "upvar-missing-child: 0 rootrel\n\
    upvar-empty-child: 0 {rootrel 0}\n\
    create-missing-child: 1 {can't set \"rel::new\": parent namespace doesn't exist}\n\
    write-empty-child: 0 {W 0}\n\
    create-empty-child: 0 {1 0}\n\
    element: 0 ak\n\
    nested: 0 subq\n\
    exists: 0 {1 1}\n\
    proc-read: 0 W\n\
    array: 0 k\n\
    upvar-zero: 0 W\n\
    unset: 0 0";

const TCL9: &str =
    "upvar-missing-child: 1 {can't access \"rel::q\": parent namespace doesn't exist}\n\
    upvar-empty-child: 1 {can't read \"alias\": no such variable}\n\
    create-missing-child: 1 {can't set \"rel::new\": parent namespace doesn't exist}\n\
    write-empty-child: 0 {rootrel 1}\n\
    create-empty-child: 0 {1 0}\n\
    element: 1 {can't read \"rel::a(k)\": no such variable}\n\
    nested: 1 {can't read \"rel::sub::q\": no such variable}\n\
    exists: 0 {0 1}\n\
    proc-read: 1 {can't read \"rel::q\": no such variable}\n\
    array: 0 {}\n\
    upvar-zero: 1 {can't access \"rel::q\": parent namespace doesn't exist}\n\
    unset: 1 {can't unset \"rel::q\": no such variable}";

const RELEASES: [(TclVersion, &str); 5] = [
    (TclVersion::V8_4, TCL8),
    (TclVersion::V8_5, TCL8),
    (TclVersion::V8_6, TCL8),
    (TclVersion::V9_0, TCL9),
    (TclVersion::V9_1, TCL9),
];

fn runtime_rows(version: TclVersion) -> String {
    let mut interp = Interp::new();
    interp.set_runtime_version(version);
    let code = interp.eval_str(SCRIPT.as_bytes());
    let result = String::from_utf8_lossy(&interp.result_bytes()).into_owned();
    assert_eq!(code, Code::Ok, "{version:?}: {result}");
    result
}

fn tclsh_rows(version: TclVersion) -> Option<String> {
    let tclsh = tcl_test_support::witness_tclsh(version)?;
    let source = format!("{SCRIPT}\nputs -nonewline $out\n");
    let outcome = tcl_test_support::run_script(&tclsh.path, source.as_bytes()).expect("run tclsh");
    Some(outcome.strict_text().expect("tclsh succeeds"))
}

#[test]
fn relative_qualified_names_follow_the_release_search_path() {
    for (version, expected) in RELEASES {
        assert_eq!(runtime_rows(version), expected, "runtime {version:?}");
        if let Some(rows) = tclsh_rows(version) {
            assert_eq!(rows, expected, "tclsh {version:?}");
        }
    }
}
