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
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program. If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

use tcl_dialect::TclVersion;
use tcl_runtime::interp::Interp;
use tcl_runtime_api::Code;

#[test]
fn tcloo_method_frames_use_the_release_selected_word_location() {
    let script = br"oo::class create C
info script replacement.tcl
set body {return [info frame 0]}
oo::define C method inlineDynamic {} $body
oo::define C {
    method blockDynamic {} $::body
    method blockLiteral {
    } {return [info frame 0]}
}
oo::define C method inlineLiteral {
} {return [info frame 0]}
oo::objdefine C method objectDynamic {} $body
proc summary {frame} {
    set file {}
    switch [dict exists $frame file] {
        1 {set file [file tail [dict get $frame file]]}
    }
    return [list [dict get $frame type] $file [dict get $frame line]]
}
C create o
proc install {body} {oo::define C method procDynamic {} $body}
install {return [info frame 0]}
oo::define C self method selfDynamic {} $body
list [summary [o inlineDynamic]] [summary [o blockDynamic]] \
    [summary [o blockLiteral]] [summary [o inlineLiteral]] [summary [C objectDynamic]] \
    [summary [o procDynamic]] [summary [C selfDynamic]]";
    for (release, expected) in [
        (
            TclVersion::V8_6,
            "{source provenance.tcl 4} {proc {} 1} {source provenance.tcl 8} \
             {source provenance.tcl 10} {source provenance.tcl 12} \
             {source provenance.tcl 21} {source provenance.tcl 23}",
        ),
        (
            TclVersion::V9_0,
            "{proc {} 1} {proc {} 1} {source provenance.tcl 8} \
             {source provenance.tcl 11} {proc {} 1} {proc {} 1} {proc {} 1}",
        ),
        (
            TclVersion::V9_1,
            "{proc {} 1} {proc {} 1} {source provenance.tcl 8} \
             {source provenance.tcl 11} {proc {} 1} {proc {} 1} {proc {} 1}",
        ),
    ] {
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        let completion = interp.eval_script_file_completion(script, b"/tmp/provenance.tcl");
        assert_eq!(completion.code, Code::Ok, "{release:?}: {completion:?}");
        assert_eq!(
            String::from_utf8_lossy(&completion.result),
            expected,
            "{release:?}"
        );
    }
}

#[test]
fn tcloo_method_frames_keep_literal_locations_through_aliases() {
    let script = br"oo::class create C
interp alias {} noPrefix {} oo::define
noPrefix C method plain \
    {} \
    {return [info frame 0]}
interp alias {} fixedClass {} oo::define C
fixedClass method fixedClassBody \
    {} \
    {return [info frame 0]}
interp alias {} chained {} fixedClass method
chained chainedBody \
    {} \
    {return [info frame 0]}
interp alias {} allFixed {} chained fixedBody {} {return [info frame 0]}
allFixed
set body {return [info frame 0]}
fixedClass method dynamicBody {} $body
proc forward {method body} {oo::define C method $method {} $body}
interp alias {} indirect {} forward
indirect forwardedBody {return [info frame 0]}
C create object
set results {}
foreach method {plain fixedClassBody chainedBody fixedBody dynamicBody forwardedBody} {
    set frame [object $method]
    set file {}
    switch [dict exists $frame file] {
        1 {set file [file tail [dict get $frame file]]}
    }
    lappend results [list [dict get $frame type] [dict get $frame line] $file]
}
set results";
    for (release, expected) in [
        (
            TclVersion::V8_6,
            "{source 3 aliased.tcl} {source 8 aliased.tcl} {source 13 aliased.tcl} \
             {proc 1 {}} {source 17 aliased.tcl} {proc 1 {}}",
        ),
        (
            TclVersion::V9_0,
            "{source 5 aliased.tcl} {source 9 aliased.tcl} {source 13 aliased.tcl} \
             {proc 1 {}} {proc 1 {}} {proc 1 {}}",
        ),
        (
            TclVersion::V9_1,
            "{source 5 aliased.tcl} {source 9 aliased.tcl} {source 13 aliased.tcl} \
             {proc 1 {}} {proc 1 {}} {proc 1 {}}",
        ),
    ] {
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        let completion = interp.eval_script_file_completion(script, b"aliased.tcl");
        assert_eq!(completion.code, Code::Ok, "{release:?}: {completion:?}");
        assert_eq!(
            String::from_utf8_lossy(&completion.result),
            expected,
            "{release:?}"
        );
    }
}

#[test]
fn a_continued_braced_word_keeps_the_inline_procedure_body_location() {
    let script = br#"proc preceded {} {
    foreach outer {1} \
        {
        error example
        foreach inner {1} {}
    }
}
proc quoted {} {
    foreach outer {1} "
        error example
        foreach inner {1} {}
    "
}
set traces {}
foreach command {preceded quoted} {
    catch $command
    lappend traces [string map [list \n { | }] $::errorInfo]
}
join $traces "\n"
"#;
    let expected = concat!(
        "example |     while executing | \"error example\" |     (procedure \"preceded\" line 3) | ",
        "    invoked from within | \"preceded\" |     invoked from within | \"catch $command\"\n",
        "example |     while executing | \"error example\" |     (procedure \"quoted\" line 3) | ",
        "    invoked from within | \"quoted\" |     invoked from within | \"catch $command\"",
    );
    for release in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        for entry in ["file", "stdin"] {
            let mut interp = Interp::new();
            interp.set_runtime_version(release);
            let completion = if entry == "file" {
                interp.eval_script_file_completion(script, b"continued.tcl")
            } else {
                interp.eval_stdin(script, |_, message| {
                    panic!("{release:?} {entry}: {}", String::from_utf8_lossy(message));
                })
            };
            assert_eq!(
                completion.code,
                Code::Ok,
                "{release:?} {entry}: {completion:?}"
            );
            assert_eq!(
                String::from_utf8_lossy(&completion.result),
                expected,
                "{release:?} {entry}"
            );
        }
    }
}

#[test]
fn tcloo_lifecycle_frames_use_the_release_selected_word_location() {
    let script = br"set results {}
proc record {label frame} {
    set file {}
    switch [dict exists $frame file] {
        1 {set file [file tail [dict get $frame file]]}
    }
    lappend ::results [list $label [dict get $frame type] [dict get $frame line] $file]
}
proc run {class} {[$class new] destroy}
oo::class create Direct
oo::define Direct constructor {} \
    {record new [info frame 0]}
oo::define Direct destructor \
    {record end [info frame 0]}
run Direct
oo::class create Block
oo::define Block {
    constructor {} {
        record new [info frame 0]
    }
    destructor {record end [info frame 0]}
}
run Block
oo::class create Aliased
interp alias {} define {} oo::define Aliased
define constructor {} \
    {record new [info frame 0]}
define destructor {record end [info frame 0]}
run Aliased
set body {record new [info frame 0]}
oo::define Aliased destructor $body
define constructor {} $body
run Aliased
set results";
    let nine = "{new source 12 life.tcl} {end source 14 life.tcl} {new source 19 life.tcl} \
                {end source 21 life.tcl} {new source 27 life.tcl} {end source 28 life.tcl} \
                {new proc 1 {}} {new proc 1 {}}";
    for (release, expected) in [
        (
            TclVersion::V8_6,
            "{new source 11 life.tcl} {end source 14 life.tcl} {new proc 2 {}} {end proc 1 {}} \
             {new source 27 life.tcl} {end proc 1 {}} {new proc 1 {}} {new proc 1 {}}",
        ),
        (TclVersion::V9_0, nine),
        (TclVersion::V9_1, nine),
    ] {
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        let completion = interp.eval_script_file_completion(script, b"life.tcl");
        assert_eq!(completion.code, Code::Ok, "{release:?}: {completion:?}");
        assert_eq!(
            String::from_utf8_lossy(&completion.result),
            expected,
            "{release:?}"
        );
    }
}

#[test]
fn literal_locations_stay_with_the_coroutine_that_recorded_them() {
    let script = br"set results {}
proc record {label frame} {
    lappend ::results [list $label [dict get $frame type] [dict get $frame line]]
}
interp alias {} pause {} yield
interp alias {} run {} eval
proc steps {} {
    pause {a literal}
    pause {another literal}
    record coroutine [info frame 0]
    return done
}
run {
    coroutine first steps
    coroutine second steps
    first
    record nested [info frame 0]
}
second
rename first {}
run {
    record after [info frame 0]
}
run {second}
oo::class create C
interp alias {} define {} oo::define C
define method where {} {return [info frame 0]}
record method [[C new] where]
set results";
    for release in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        let completion = interp.eval_script_file_completion(script, b"coroutine.tcl");
        assert_eq!(completion.code, Code::Ok, "{release:?}: {completion:?}");
        assert_eq!(
            String::from_utf8_lossy(&completion.result),
            "{nested source 17} {after source 22} {coroutine source 10} {method source 27}",
            "{release:?}"
        );
    }
}

#[test]
fn procedure_frames_name_the_command_that_now_holds_the_body() {
    let script = br"proc owner {frame} {
    switch [dict exists $frame proc] {0 {return none}}
    dict get $frame proc
}
namespace eval away {}
set results {}
proc p {} {rename p ::away::q; info frame 0}
lappend results [owner [p]]
proc p {} {rename p {}; info frame 0}
lappend results [owner [p]]
proc p {} {proc p {} {}; info frame 0}
lappend results [owner [p]]
proc p {} {
    interp hide {} p concealed
    set hidden [owner [info frame 0]]
    interp expose {} concealed shown
    list $hidden [owner [info frame 0]]
}
lappend results [p]
namespace eval gone {proc p {} {namespace delete ::gone; info frame 0}}
lappend results [owner [gone::p]]
proc watch {old new op} {lappend ::results [owner [info frame -1]]}
proc p {} {rename p traced}
trace add command p rename watch
p
set results";
    for release in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        let completion = interp.eval_script_file_completion(script, b"renamed.tcl");
        assert_eq!(completion.code, Code::Ok, "{release:?}: {completion:?}");
        assert_eq!(
            String::from_utf8_lossy(&completion.result),
            "::away::q none none {::concealed ::shown} ::gone::p ::traced",
            "{release:?}"
        );
    }
}

#[test]
fn method_frames_name_the_renamed_declarer() {
    let script = br"set results {}
oo::class create C {
    constructor {} {rename ::C ::D; lappend ::results [dict get [info frame 0] class]}
    method m {} {rename ::D ::E; dict get [info frame 0] class}
}
lappend results [[C new] m]
oo::object create o
oo::objdefine o method m {} {rename ::o ::p; dict get [info frame 0] object}
lappend results [o m]
oo::objdefine p method gone {} {rename ::p {}; dict get [info frame 0] object}
lappend results [p gone]";
    for release in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        let completion = interp.eval_script_file_completion(script, b"declarer.tcl");
        assert_eq!(completion.code, Code::Ok, "{release:?}: {completion:?}");
        assert_eq!(
            String::from_utf8_lossy(&completion.result),
            "::D ::E ::p {}",
            "{release:?}"
        );
    }
}

fn assert_placed(releases: &[TclVersion], script: &str, expected: &str) {
    for &release in releases {
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        let completion = interp.eval_script_file_completion(script.as_bytes(), b"placed.tcl");
        assert_eq!(completion.code, Code::Ok, "{release:?}: {completion:?}");
        assert_eq!(
            String::from_utf8_lossy(&completion.result),
            expected,
            "{release:?}"
        );
    }
}

#[test]
fn frames_locate_the_words_of_a_literal_expansion() {
    let script = r#"proc place {tag frame} {
    lappend ::placed "$tag [dict get $frame type] [dict get $frame line]"
}
{*}{proc a {} {info frame 0}}
place command [a]
proc b {*}{{} {
    info frame 0
}}
place multi-line [b]
proc c {*}"{} {info frame 0}"
place quoted [c]
proc d {*}{{}} {*}{{info frame 0}}
place two-lists [d]
proc e {*}{{} info\ frame\ 0}
place escaped-element [e]
proc f {*}[list {} {info frame 0}]
place computed [f]
proc g {*}{{} {info frame 0} \
}
place continued [g]
place eval [eval {*}{{info frame 0}}]
proc runner {body} {eval $body}
place forwarded [runner {*}{{info frame 0}}]
place namespace [namespace eval {*}{:: {info frame 0}}]
place apply [apply {*}{{{} {info frame 0}}}]
join $placed \n"#;
    let expected = concat!(
        "command source 4\n",
        "multi-line source 7\n",
        "quoted source 10\n",
        "two-lists source 12\n",
        "escaped-element proc 1\n",
        "computed proc 1\n",
        "continued proc 1\n",
        "eval source 21\n",
        "forwarded source 23\n",
        "namespace source 24\n",
        "apply source 25\n",
    );
    assert_placed(
        &[
            TclVersion::V8_5,
            TclVersion::V8_6,
            TclVersion::V9_0,
            TclVersion::V9_1,
        ],
        script,
        expected.trim_end(),
    );
}

#[test]
fn frames_locate_class_bodies_by_the_name_word() {
    let script = r#"proc place {tag frame} {
    lappend ::placed "$tag [dict get $frame type] [dict get $frame line]"
}
oo::class create A {
    method m {} {info frame 0}
}
place class [[A new] m]
oo::class create B {*}{{
    method m {} {info frame 0}
}}
place expanded-class [[B new] m]
oo::class create C \
{
    method m {} {info frame 0}
}
place name-line [[C new] m]
set name D
oo::class create $name {
    method m {} {info frame 0}
}
place substituted-name [[D new] m]
interp alias {} class {} oo::class create
class E {
    method m {} {info frame 0}
}
place alias [[E new] m]
set body {
    method m {} {info frame 0}
}
oo::class create F
oo::define F $body
place definition-variable [[F new] m]
oo::objdefine F {*}{method own {} {info frame 0}}
place object-method [F own]
join $placed \n"#;
    let expected = concat!(
        "class source 5\n",
        "expanded-class source 9\n",
        "name-line source 13\n",
        "substituted-name proc 1\n",
        "alias source 24\n",
        "definition-variable proc 1\n",
        "object-method source 33\n",
    );
    assert_placed(
        &[TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1],
        script,
        expected.trim_end(),
    );
}
