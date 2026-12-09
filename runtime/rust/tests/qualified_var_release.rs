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

/// An `upvar` alias keeps its undefined target in the target's table, as C's
/// `Var.refCount` does, until the last alias goes: the target blocks the 8.x
/// alternate path and the global fallback, and `info vars` does not list it.
/// An element alias holds the element, so unsetting the whole array releases
/// the array name.
const HELD_SCRIPT: &str = r#"
set out {}
proc row {label script} {
    set code [catch {uplevel #0 $script} m]
    lappend ::out "$label: $code [list $m]"
}
namespace eval ::rel {variable q global}
namespace eval ::x::rel {}
row review {
    upvar #0 ::x::rel::q link
    namespace eval ::x {set rel::q local}
    list $link $::rel::q [info exists ::x::rel::q]
}
namespace eval ::y::rel {}
row info-vars-undefined {
    upvar #0 ::y::rel::q ylink
    list [info vars ::y::rel::*] [info exists ::y::rel::q] [info exists ylink]
}
row read-through-fallback {namespace eval ::y {set rel::q}}
namespace eval ::z::rel {}
proc mk {} {
    upvar #0 ::z::rel::q zl
    return [info vars ::z::rel::*]
}
row proc-link {list [mk] [info vars ::z::rel::*] [namespace eval ::z {set rel::q}]}
namespace eval ::w::rel {}
row local-qualified {
    upvar 0 ::w::rel::q wl
    namespace eval ::w {set rel::q fromw}
    list $wl $::rel::q
}
namespace eval ::v {}
row unqualified-fallback {
    upvar #0 ::v::gx vlink
    set ::gx global
    namespace eval ::v {set gx}
}
namespace eval ::q {}
row which-held {
    upvar #0 ::q::u ul
    list [namespace which -variable ::q::u] [info vars ::q::*] [info exists ::q::u]
}
row which-released {
    proc mkr {} {upvar #0 ::q::r rl; namespace which -variable ::q::r}
    list [mkr] [namespace which -variable ::q::r]
}
row unset-link {
    upvar #0 ::q::s sl
    set sl 1
    unset sl
    list [namespace which -variable ::q::s] [info exists ::q::s] [info vars ::q::*]
}
row redirect {
    namespace eval ::p::rel {}
    namespace eval ::rel {variable t global}
    upvar #0 ::p::rel::t tl
    upvar #0 ::rel::t tl
    namespace eval ::p {set rel::t}
}
row global-held {
    proc g {} {global nog; namespace eval ::q {set nog viaq}; set nog}
    list [g] [info exists ::q::nog]
}
set ::ea(k) global
namespace eval ::e {variable ea; array set ea {k local}}
row element-array-unset {
    upvar #0 ::e::ea(k) eal
    unset ::e::ea
    list [namespace which -variable ::e::ea] [info exists ::e::ea]
}
row element-array-fallback {namespace eval ::e {set ea(k)}}
set ::eb(k) global
namespace eval ::e {variable eb; array set eb {k local}}
row element-unset {
    upvar #0 ::e::eb(k) ebl
    unset ::e::eb(k)
    list [namespace which -variable ::e::eb] [array exists ::e::eb] [info exists ebl]
}
row element-whole-held {
    namespace eval ::e {variable ec; array set ec {k local}}
    upvar #0 ::e::ec(k) ecl
    upvar #0 ::e::ec ecw
    unset ::e::ec
    list [namespace which -variable ::e::ec] [info exists ecw]
}
row element-fresh {
    upvar #0 ::e::ed(k) edl
    namespace which -variable ::e::ed
}
set out [join $out \n]
"#;

const HELD_TCL8: &str = "review: 0 {local global 1}\n\
    info-vars-undefined: 0 {{} 0 0}\n\
    read-through-fallback: 1 {can't read \"rel::q\": no such variable}\n\
    proc-link: 0 {{} {} global}\n\
    local-qualified: 0 {fromw global}\n\
    unqualified-fallback: 1 {can't read \"gx\": no such variable}\n\
    which-held: 0 {::q::u {} 0}\n\
    which-released: 0 {::q::r {}}\n\
    unset-link: 0 {::q::s 0 {}}\n\
    redirect: 0 global\n\
    global-held: 0 {viaq 0}\n\
    element-array-unset: 0 {{} 0}\n\
    element-array-fallback: 0 global\n\
    element-unset: 0 {::e::eb 1 0}\n\
    element-whole-held: 0 {::e::ec 0}\n\
    element-fresh: 0 ::e::ed";

const HELD_TCL9: &str = "review: 0 {local global 1}\n\
    info-vars-undefined: 0 {{} 0 0}\n\
    read-through-fallback: 1 {can't read \"rel::q\": no such variable}\n\
    proc-link: 1 {can't read \"rel::q\": no such variable}\n\
    local-qualified: 0 {fromw global}\n\
    unqualified-fallback: 1 {can't read \"gx\": no such variable}\n\
    which-held: 0 {::q::u {} 0}\n\
    which-released: 0 {::q::r {}}\n\
    unset-link: 0 {::q::s 0 {}}\n\
    redirect: 1 {can't read \"rel::t\": no such variable}\n\
    global-held: 1 {can't read \"nog\": no such variable}\n\
    element-array-unset: 0 {{} 0}\n\
    element-array-fallback: 1 {can't read \"ea(k)\": no such variable}\n\
    element-unset: 0 {::e::eb 1 0}\n\
    element-whole-held: 0 {::e::ec 0}\n\
    element-fresh: 0 ::e::ed";

const HELD_RELEASES: [(TclVersion, &str); 5] = [
    (TclVersion::V8_4, HELD_TCL8),
    (TclVersion::V8_5, HELD_TCL8),
    (TclVersion::V8_6, HELD_TCL8),
    (TclVersion::V9_0, HELD_TCL9),
    (TclVersion::V9_1, HELD_TCL9),
];

fn runtime_rows(script: &str, version: TclVersion) -> String {
    let mut interp = Interp::new();
    interp.set_runtime_version(version);
    let code = interp.eval_str(script.as_bytes());
    let result = String::from_utf8_lossy(&interp.result_bytes()).into_owned();
    assert_eq!(code, Code::Ok, "{version:?}: {result}");
    result
}

fn tclsh_rows(script: &str, version: TclVersion) -> Option<String> {
    let tclsh = tcl_test_support::witness_tclsh(version)?;
    let source = format!("{script}\nputs -nonewline $out\n");
    let outcome = tcl_test_support::run_script(&tclsh.path, source.as_bytes()).expect("run tclsh");
    Some(outcome.strict_text().expect("tclsh succeeds"))
}

fn assert_rows(script: &str, releases: [(TclVersion, &str); 5]) {
    for (version, expected) in releases {
        assert_eq!(
            runtime_rows(script, version),
            expected,
            "runtime {version:?}"
        );
        if let Some(rows) = tclsh_rows(script, version) {
            assert_eq!(rows, expected, "tclsh {version:?}");
        }
    }
}

#[test]
fn relative_qualified_names_follow_the_release_search_path() {
    assert_rows(SCRIPT, RELEASES);
}

#[test]
fn an_alias_holds_its_undefined_target_in_the_search_path() {
    assert_rows(HELD_SCRIPT, HELD_RELEASES);
}
