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
