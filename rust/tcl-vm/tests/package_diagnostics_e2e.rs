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

//! `package` diagnostics per release: message and `errorCode`, pinned against
//! real tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0 (#2229).
//!
//! Structured package codes (`TCL PACKAGE …`, `TCL VALUE VERSION…`) arrive at
//! 8.6; 8.4 and 8.5 leave `errorCode` at `NONE`, except that 8.5 already
//! reports `TCL LOOKUP PACKAGE name` for `package present`.

use tcl_compiler::compile_service::BytecodeCompileService;
use tcl_dialect::TclVersion;
use tcl_vm::{CompileService, Vm};

fn run_for_version(src: &str, version: TclVersion) -> String {
    let profile = tcl_registry::model::ingress::resolve_environment(version.dialect_name())
        .analyser_profile();
    let service = BytecodeCompileService::for_profile(profile);
    let asm = service
        .compile_for_profile(src, profile)
        .expect("test script compiles for its selected profile");
    let mut vm = Vm::new();
    vm.set_runtime_version(version);
    vm.set_compiler(Box::new(service));
    let completion = vm.run_module(&asm);
    assert!(
        completion.code.is_ok(),
        "{version:?}: {}",
        completion.result.to_str()
    );
    completion.result.to_str().to_string()
}

/// Runs `body` at the global level and answers `{code message errorCode}`.
const PROBE: &str = r"
proc probe {body} {
    global errorCode
    set errorCode SENTINEL
    set code [catch {uplevel #0 $body} msg]
    list $code $msg $errorCode
}
";

fn probe(version: TclVersion, setup: &str, body: &str) -> String {
    let src = format!("{PROBE}\n{setup}\nprobe {{{body}}}");
    run_for_version(&src, version)
}

/// `(setup, body, message, errorCode on 8.6+)`; every case answers `NONE` on
/// 8.4 and 8.5.
const STRUCTURED_FROM_8_6: &[(&str, &str, &str, &str)] = &[
    (
        "package forget foo; package ifneeded foo 1 break",
        "package require foo 1",
        "attempt to provide package foo 1 failed: bad return code: 3",
        "TCL PACKAGE BADRESULT",
    ),
    (
        "package forget foo; package ifneeded foo 1 continue",
        "package require foo 1",
        "attempt to provide package foo 1 failed: bad return code: 4",
        "TCL PACKAGE BADRESULT",
    ),
    (
        "package forget foo; package ifneeded foo 1 return",
        "package require foo 1",
        "attempt to provide package foo 1 failed: bad return code: 2",
        "TCL PACKAGE BADRESULT",
    ),
    (
        "package forget foo; package ifneeded foo 1 {package provide foo 2}",
        "package require foo 1",
        "attempt to provide package foo 1 failed: package foo 2 provided instead",
        "TCL PACKAGE WRONGPROVIDE",
    ),
    (
        "package forget foo; package ifneeded foo 1 {}",
        "package require foo 1",
        "attempt to provide package foo 1 failed: no version of package foo provided",
        "TCL PACKAGE UNPROVIDED",
    ),
    (
        "package forget foo; package ifneeded foo 1 {package require foo 1}",
        "package require foo 1",
        "circular package dependency: attempt to provide foo 1 requires foo 1",
        "TCL PACKAGE CIRCULARITY",
    ),
    (
        "package forget foo; package provide foo 1",
        "package require foo 2",
        "version conflict for package \"foo\": have 1, need 2",
        "TCL PACKAGE VERSIONCONFLICT",
    ),
    (
        "package forget foo; package provide foo 1",
        "package present foo 2",
        "version conflict for package \"foo\": have 1, need 2",
        "TCL PACKAGE VERSIONCONFLICT",
    ),
    (
        "package forget p; package provide p 1.2",
        "package provide p 1.3",
        "conflicting versions provided for package \"p\": 1.2, then 1.3",
        "TCL PACKAGE VERSIONCONFLICT",
    ),
    (
        "package forget nope",
        "package require nope",
        "can't find package nope",
        "TCL PACKAGE UNFOUND",
    ),
    (
        "package forget nope",
        "package require nope 1.2",
        "can't find package nope 1.2",
        "TCL PACKAGE UNFOUND",
    ),
    (
        "",
        "package require foo x.y",
        "expected version number but got \"x.y\"",
        "TCL VALUE VERSION",
    ),
    (
        "",
        "package provide foo 1.x",
        "expected version number but got \"1.x\"",
        "TCL VALUE VERSION",
    ),
    (
        "",
        "package ifneeded foo 1.x {}",
        "expected version number but got \"1.x\"",
        "TCL VALUE VERSION",
    ),
    (
        "",
        "package vcompare a 1",
        "expected version number but got \"a\"",
        "TCL VALUE VERSION",
    ),
    (
        "proc unk args {return -code break}; package forget bar; package unknown unk",
        "package require bar",
        "bad return code: 3",
        "TCL PACKAGE BADRESULT",
    ),
];

#[test]
fn structured_package_error_codes_begin_at_tcl_eight_six() {
    for version in TclVersion::ALL {
        for &(setup, body, message, code) in STRUCTURED_FROM_8_6 {
            let expected_code = if version >= TclVersion::V8_6 {
                code
            } else {
                "NONE"
            };
            let expected = tcl_syntax::list::join_list(["1", message, expected_code]);
            assert_eq!(
                probe(version, setup, body),
                expected,
                "{version:?}: {setup}; {body}"
            );
        }
    }
}

/// A malformed range is a 8.5+ diagnostic of its own (8.4 has no ranges and
/// reports the whole word as a bad version); its code is structured from 8.6.
#[test]
fn version_range_diagnostic_per_release() {
    for version in TclVersion::ALL {
        let expected = match version {
            TclVersion::V8_4 => tcl_syntax::list::join_list([
                "1",
                "expected version number but got \"1-2-3\"",
                "NONE",
            ]),
            TclVersion::V8_5 => tcl_syntax::list::join_list([
                "1",
                "expected versionMin-versionMax but got \"1-2-3\"",
                "NONE",
            ]),
            _ => tcl_syntax::list::join_list([
                "1",
                "expected versionMin-versionMax but got \"1-2-3\"",
                "TCL VALUE VERSIONRANGE",
            ]),
        };
        assert_eq!(
            probe(version, "", "package vsatisfies 1 1-2-3"),
            expected,
            "{version:?}"
        );
    }
}

/// `package present` names the package in a `TCL LOOKUP PACKAGE` code from 8.5.
#[test]
fn package_present_lookup_code_begins_at_tcl_eight_five() {
    for version in TclVersion::ALL {
        let code = if version >= TclVersion::V8_5 {
            "TCL LOOKUP PACKAGE nope"
        } else {
            "NONE"
        };
        let expected = tcl_syntax::list::join_list(["1", "package nope is not present", code]);
        assert_eq!(
            probe(version, "package forget nope", "package present nope"),
            expected,
            "{version:?}"
        );
    }
}

/// A loader's own error keeps its own code in every release.
#[test]
fn loader_error_keeps_its_own_error_code() {
    for version in TclVersion::ALL {
        let expected = tcl_syntax::list::join_list(["1", "boom", "NONE"]);
        assert_eq!(
            probe(
                version,
                "package forget foo; package ifneeded foo 1 {error boom}",
                "package require foo 1"
            ),
            expected,
            "{version:?}"
        );
        let expected = tcl_syntax::list::join_list(["1", "boom", "MY CODE"]);
        assert_eq!(
            probe(
                version,
                "package forget foo; package ifneeded foo 1 {error boom {} {MY CODE}}",
                "package require foo 1"
            ),
            expected,
            "{version:?}"
        );
    }
}

/// 8.4 predates TIP 268's `exactly` spelling: an `-exact` miss or conflict
/// names the bare version there.
#[test]
fn exact_requirement_spelling_per_release() {
    for version in TclVersion::ALL {
        let (need, code) = match version {
            TclVersion::V8_4 => ("1.1", "NONE"),
            TclVersion::V8_5 => ("exactly 1.1", "NONE"),
            _ => ("exactly 1.1", "TCL PACKAGE VERSIONCONFLICT"),
        };
        let message = format!("version conflict for package \"foo\": have 1, need {need}");
        assert_eq!(
            probe(
                version,
                "package forget foo; package provide foo 1",
                "package require -exact foo 1.1"
            ),
            tcl_syntax::list::join_list(["1", &message, code]),
            "{version:?}"
        );
        let code = if version >= TclVersion::V8_6 {
            "TCL PACKAGE UNFOUND"
        } else {
            "NONE"
        };
        let message = format!("can't find package nope {need}");
        assert_eq!(
            probe(
                version,
                "package forget nope",
                "package require -exact nope 1.1"
            ),
            tcl_syntax::list::join_list(["1", &message, code]),
            "{version:?}"
        );
    }
}

/// Tcl package.test 3.15/3.16, and the explicit callback requirements.
#[test]
fn package_unknown_receives_the_release_specific_requirements() {
    let capture = r"
proc pkgUnknown args {
    global seen
    set seen $args
    package provide [lindex $args 0] 2.0
}
package unknown pkgUnknown
";
    for version in TclVersion::ALL {
        let legacy = version == TclVersion::V8_4;
        for (command, expected) in [
            (
                "package require {a b}",
                if legacy { "{a b} {}" } else { "{a b} 0-" },
            ),
            ("package require t 2.0", "t 2.0"),
            (
                "package require -exact t 2.0",
                if legacy { "t 2.0 -exact" } else { "t 2.0-2.0" },
            ),
        ] {
            let input = format!("{capture}\n{command}\nset seen");
            assert_eq!(
                run_for_version(&input, version),
                expected,
                "{version:?}: {command}"
            );
        }
        let multiple = format!(
            "{capture}\nset seen skipped\nset rc [catch {{package require t 2.0 3.0}} msg]\nlist $rc $seen"
        );
        assert_eq!(
            run_for_version(&multiple, version),
            if legacy { "1 skipped" } else { "0 {t 2.0 3.0}" },
            "{version:?}"
        );
        let error = run_for_version(
            r#"
proc pkgUnknown args {
    error "testing package unknown"
}
package unknown pkgUnknown
list [catch {package require t} msg] $msg $::errorInfo
"#,
            version,
        );
        let callback = if legacy {
            "pkgUnknown t {}"
        } else {
            "pkgUnknown t 0-"
        };
        assert!(
            error.starts_with("1 {testing package unknown} "),
            "{version:?}: {error}"
        );
        assert!(
            error.contains(&format!(
                "\n\"{callback}\"\n    (\"package unknown\" script)"
            )),
            "{version:?}: {error}"
        );
    }
}

#[test]
fn package_require_validates_selected_loader_version_per_release() {
    const ORDINARY: &str = "package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes; package provide witness 2.0}; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";
    const REQUIREMENT_COMPATIBLE: &str = "package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 2.1 {set ::marker yes; package provide witness 2.0}; set rc [catch {package require witness 2.0} result]; list $rc $result [package provide witness] $marker $errorCode";
    const REQUIREMENT_INCOMPATIBLE: &str = "package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.1 {set ::marker yes; package provide witness 2.0}; set rc [catch {package require witness 3.0} result]; list $rc $result [package provide witness] $marker $errorCode";
    const EXACT_SELECTED: &str = "package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes; package provide witness 2.0}; set rc [catch {package require -exact witness 3.0} result]; list $rc $result [package provide witness] $marker $errorCode";
    const EXACT_MATCH: &str = "package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes; package provide witness 3.0}; set rc [catch {package require -exact witness 3.0} result]; list $rc $result [package provide witness] $marker $errorCode";
    const EXACT_UNSELECTED: &str = "package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes; package provide witness 3.0}; set rc [catch {package require -exact witness 2.0} result]; list $rc $result [package provide witness] $marker $errorCode";
    const NO_PROVIDE: &str = "package unknown {}; set marker no; set errorCode NONE; package ifneeded witness 3.0 {set ::marker yes}; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";
    for release in TclVersion::ALL {
        let modern = !matches!(release, TclVersion::V8_4 | TclVersion::V8_5);
        let mismatch_code = if modern {
            "{TCL PACKAGE WRONGPROVIDE}"
        } else {
            "NONE"
        };
        let unfound_code = if modern {
            "{TCL PACKAGE UNFOUND}"
        } else {
            "NONE"
        };
        let unprovided_code = if modern {
            "{TCL PACKAGE UNPROVIDED}"
        } else {
            "NONE"
        };
        let check = |script: &str, expected: String, label: &str| {
            assert_eq!(
                run_for_version(script, release),
                expected,
                "{release:?}: {label}"
            );
        };

        if release == TclVersion::V8_4 {
            check(
                ORDINARY,
                "0 2.0 2.0 yes NONE".to_owned(),
                "ordinary unconstrained legacy accept",
            );
            check(
                REQUIREMENT_COMPATIBLE,
                "0 2.0 2.0 yes NONE".to_owned(),
                "compatible legacy accept",
            );
        } else {
            check(
                ORDINARY,
                format!(
                    "1 {{attempt to provide package witness 3.0 failed: package witness 2.0 provided instead}} {{}} yes {mismatch_code}"
                ),
                "ordinary",
            );
            check(
                REQUIREMENT_COMPATIBLE,
                format!(
                    "1 {{attempt to provide package witness 2.1 failed: package witness 2.0 provided instead}} {{}} yes {mismatch_code}"
                ),
                "compatible",
            );
        }
        check(
            REQUIREMENT_INCOMPATIBLE,
            format!(
                "1 {{attempt to provide package witness 3.1 failed: package witness 2.0 provided instead}} {{}} yes {mismatch_code}"
            ),
            "incompatible",
        );
        check(
            EXACT_SELECTED,
            format!(
                "1 {{attempt to provide package witness 3.0 failed: package witness 2.0 provided instead}} {{}} yes {mismatch_code}"
            ),
            "selected exact",
        );
        check(
            EXACT_MATCH,
            "0 3.0 3.0 yes NONE".to_owned(),
            "exact success",
        );
        let exact_unfound = if release == TclVersion::V8_4 {
            format!("1 {{can't find package witness 2.0}} {{}} no {unfound_code}")
        } else {
            format!("1 {{can't find package witness exactly 2.0}} {{}} no {unfound_code}")
        };
        check(EXACT_UNSELECTED, exact_unfound, "unselected exact");
        check(
            NO_PROVIDE,
            format!(
                "1 {{attempt to provide package witness 3.0 failed: no version of package witness provided}} {{}} yes {unprovided_code}"
            ),
            "no provide",
        );
    }
}

#[test]
fn package_require_validates_callback_registered_loader_without_direct_provide() {
    const WRONG: &str = "proc discover {name args} {package ifneeded $name 3.0 {set ::marker yes; package provide witness 2.0}}; package unknown discover; set marker no; set errorCode NONE; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";
    const MATCH: &str = "proc discover {name args} {package ifneeded $name 3.0 {set ::marker yes; package provide witness 3.0}}; package unknown discover; set marker no; set errorCode NONE; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";
    const NO_PROVIDE: &str = "proc discover {name args} {package ifneeded $name 3.0 {set ::marker yes}}; package unknown discover; set marker no; set errorCode NONE; set rc [catch {package require witness} result]; list $rc $result [package provide witness] $marker $errorCode";
    for release in TclVersion::ALL {
        let modern = !matches!(release, TclVersion::V8_4 | TclVersion::V8_5);
        let wrong = if release == TclVersion::V8_4 {
            "0 2.0 2.0 yes NONE".to_owned()
        } else if modern {
            "1 {attempt to provide package witness 3.0 failed: package witness 2.0 provided instead} {} yes {TCL PACKAGE WRONGPROVIDE}".to_owned()
        } else {
            "1 {attempt to provide package witness 3.0 failed: package witness 2.0 provided instead} {} yes NONE".to_owned()
        };
        let no_provide = if modern {
            "1 {attempt to provide package witness 3.0 failed: no version of package witness provided} {} yes {TCL PACKAGE UNPROVIDED}".to_owned()
        } else {
            "1 {attempt to provide package witness 3.0 failed: no version of package witness provided} {} yes NONE".to_owned()
        };
        for (label, script, expected) in [
            ("wrong", WRONG, wrong),
            ("match", MATCH, "0 3.0 3.0 yes NONE".to_owned()),
            ("no provide", NO_PROVIDE, no_provide),
        ] {
            assert_eq!(
                run_for_version(script, release),
                expected,
                "{release:?}: {label}"
            );
        }
    }
}

fn retry_row(message: &str, error_code: &str, unnamed: &str, named: &str) -> String {
    tcl_syntax::list::join_list([
        "1", message, "", "1", error_code, "1", unnamed, named, "1", message, "", "1", error_code,
        "1", unnamed, named, "2",
    ])
}

#[test]
fn package_require_failure_keeps_loader_for_retry_and_records_frame() {
    const SCRIPT: &str = include_str!("../../../runtime/rust/tests/fixtures/c88_loader_retry.tcl");

    for release in TclVersion::ALL {
        let structured = release >= TclVersion::V8_6;
        let code = if structured {
            "TCL PACKAGE WRONGPROVIDE"
        } else {
            "NONE"
        };
        let unprovided = if structured {
            "TCL PACKAGE UNPROVIDED"
        } else {
            "NONE"
        };
        let (unnamed, named) = if release == TclVersion::V8_4 {
            ("1", "0")
        } else {
            ("0", "1")
        };
        let wrong = retry_row(
            "attempt to provide package witness 3.0 failed: package witness 2.0 provided instead",
            code,
            unnamed,
            named,
        );
        let absent = retry_row(
            "attempt to provide package absent 3.0 failed: no version of package absent provided",
            unprovided,
            unnamed,
            named,
        );
        let expected = tcl_syntax::list::join_list([wrong, absent]);
        assert_eq!(run_for_version(SCRIPT, release), expected, "{release:?}");
    }
}

#[test]
fn tcl84_package_require_rejects_malformed_arity_before_callback() {
    let expected = tcl_syntax::list::join_list([
        "1",
        r#"wrong # args: should be "package require ?-exact? package ?version?""#,
        "untouched",
        "NONE",
    ]);
    for call in [
        "package require",
        "package require -exact",
        "package require -exact p",
        "package require -exact p 2.0 3.0",
        "package require p 2.0 3.0",
    ] {
        let input = format!(
            "proc remember args {{set ::seen $args; error stop}}; package unknown remember; \
             set seen untouched; list [catch {{{call}}} msg] $msg $seen $::errorCode"
        );
        assert_eq!(
            run_for_version(&input, TclVersion::V8_4),
            expected,
            "{call}"
        );
    }
}

#[test]
fn package_forget_matches_pinned_tcl_releases() {
    const SCRIPT: &str =
        include_str!("../../../runtime/rust/tests/fixtures/c101_package_forget.tcl");
    const EXPECTED: [(TclVersion, &str); 5] = [
        (
            TclVersion::V8_4,
            include_str!("../../../runtime/rust/tests/fixtures/c101_package_forget/8.4.expected"),
        ),
        (
            TclVersion::V8_5,
            include_str!("../../../runtime/rust/tests/fixtures/c101_package_forget/8.5.expected"),
        ),
        (
            TclVersion::V8_6,
            include_str!("../../../runtime/rust/tests/fixtures/c101_package_forget/8.6.expected"),
        ),
        (
            TclVersion::V9_0,
            include_str!("../../../runtime/rust/tests/fixtures/c101_package_forget/9.0.expected"),
        ),
        (
            TclVersion::V9_1,
            include_str!("../../../runtime/rust/tests/fixtures/c101_package_forget/9.1.expected"),
        ),
    ];
    for (release, expected) in EXPECTED {
        assert_eq!(
            run_for_version(SCRIPT, release),
            expected.trim_end_matches('\n'),
            "{release:?}"
        );
    }
}

#[test]
fn package_files_matches_pinned_tcl_releases() {
    const DIR: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../runtime/rust/tests/fixtures/c102_package_files"
    );
    const EXPECTED: [(TclVersion, &str); 5] = [
        (
            TclVersion::V8_4,
            include_str!(
                "../../../runtime/rust/tests/fixtures/c102_package_files/expected/8.4.expected"
            ),
        ),
        (
            TclVersion::V8_5,
            include_str!(
                "../../../runtime/rust/tests/fixtures/c102_package_files/expected/8.5.expected"
            ),
        ),
        (
            TclVersion::V8_6,
            include_str!(
                "../../../runtime/rust/tests/fixtures/c102_package_files/expected/8.6.expected"
            ),
        ),
        (
            TclVersion::V9_0,
            include_str!(
                "../../../runtime/rust/tests/fixtures/c102_package_files/expected/9.0.expected"
            ),
        ),
        (
            TclVersion::V9_1,
            include_str!(
                "../../../runtime/rust/tests/fixtures/c102_package_files/expected/9.1.expected"
            ),
        ),
    ];
    let script = format!("set ::base {{{DIR}}}\nsource [file join $::base cases.tcl]");
    for (release, expected) in EXPECTED {
        assert_eq!(
            run_for_version(&script, release),
            expected.trim_end_matches('\n'),
            "{release:?}"
        );
    }
}
