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

//! Differential: Tcl 8.5 and 8.6 implement `clock format`, `scan` and `add`
//! in the library's `clock.tcl` over private C workers. With each release's
//! real library selected, the VM's workers must give that release's tclsh
//! answers.

use std::path::Path;

use tcl_compile::compile_service::BytecodeCompileService;
use tcl_dialect::{DialectProfile, TclVersion};
use tcl_test_support::{locate_source_tree, run_script_from_source_tree};
use tcl_vm::Value;

/// Each probe returns one line; every zone is explicit so the host's does not
/// matter.
const PROBE: &str = r"
proc probe {} {
    set lines {}
    foreach script {
        {clock format 0 -gmt 1}
        {clock format 86400 -format %Y-%m-%d -timezone :UTC}
        {clock format 1700000000 -timezone :America/New_York}
        {clock format 1700000000 -format {%c %Z} -timezone :Europe/Paris}
        {clock format 1700000000 -format {%G-W%V-%u %j %Ez} -timezone +0530}
        {clock format 0 -bogus 1}
        {clock format 0 -gmt 1 -timezone :UTC}
        {clock scan 2020-01-02 -format %Y-%m-%d -gmt 1}
        {clock scan {2020-01-02 10:00} -format {%Y-%m-%d %H:%M} -timezone :America/New_York}
        {clock scan 2020-W05-3 -format %G-W%V-%u -gmt 1}
        {clock add 0 1 day -gmt 1}
        {clock add 1700000000 1 month 2 weeks -timezone :Europe/London}
        {clock add 0 1 d -gmt 1}
        {::tcl::clock::GetJulianDayFromEraYearMonthDay {era BCE year 1 month 1 dayOfMonth 1} 2299161}
        {::tcl::clock::GetJulianDayFromEraYearWeekDay {era CE iso8601Year 2020 iso8601Week 5 dayOfWeek 3} 2299161}
        {::tcl::clock::GetJulianDayFromEraYearMonthDay {era XX year 1 month 1 dayOfMonth 1} 2299161}
        {::tcl::clock::GetJulianDayFromEraYearMonthDay {era CE year 1} 2299161}
        {::tcl::clock::ConvertLocalToUTC {localSeconds 3600} {{-9223372036854775808 3600 0 X}} 2299161}
        {::tcl::clock::ConvertLocalToUTC {localseconds 3600} {} 2299161}
        {::tcl::clock::GetDateFields 86400 {{-9223372036854775808 -18000 0 EST}} 2299161}
        {::tcl::clock::ParseFormatArgs 0 -gmt 1}
        {set cs {}; foreach c [lsort [info commands ::tcl::clock::\[A-Zg\]*]] {if {[info procs $c] eq {}} {lappend cs $c}}; set cs}
        {clock scan 1999 -base 1700000000 -gmt 1}
        {clock scan {Jan 1 2000} -base 1700000000 -gmt 1}
        {clock scan {next monday} -base 1700000000 -gmt 1}
        {clock scan {1 day ago} -base 1700000000 -gmt 1}
        {clock scan {Tue, 14 Nov 2023 22:13:20 +0100} -base 1700000000 -gmt 1}
        {clock scan {12/25/2023 3pm} -base 1700000000 -timezone :America/New_York}
        {clock scan {next friday} -base 1700000000 -timezone :Europe/Paris}
        {clock scan {last month} -base 1706659200 -gmt 1}
        {clock scan garbage -base 1700000000 -gmt 1}
        {clock scan 10:00 -format %H:%M -timezone CEST -base 1700000000}
        {llength [info commands ::tcl::clock::monotonic]}
        {::tcl::clock::catch {error inner} m}
    } {
        set code [catch $script result]
        set errorCode [expr {$code ? $::errorCode : {}}]
        lappend lines [list $code $result $errorCode]
    }
    join $lines \n
}
";

#[test]
fn private_clock_worker_arity_uses_invoked_name() {
    crate::install_surfaces();
    for profile_name in ["tcl8.5", "tcl8.6"] {
        let profile = tcl_dialect::DialectProfile::find(profile_name).unwrap();
        let mut vm =
            tcl_vm::test_support::native_vm_for_profile(profile, Box::new(std::io::sink()));
        vm.set_compiler(Box::new(BytecodeCompileService::default()));
        for (member, usage) in [
            ("getenv", "name"),
            ("Oldscan", "stringToParse baseYear baseMonth baseDay"),
            ("ConvertLocalToUTC", "dict tzdata changeover"),
            ("GetDateFields", "seconds tzdata changeover"),
            ("GetJulianDayFromEraYearMonthDay", "dict changeover"),
            ("GetJulianDayFromEraYearWeekDay", "dict changeover"),
        ] {
            for prefix in ["tcl::clock::", "::tcl::clock::"] {
                let name = format!("{prefix}{member}");
                let result = vm.try_eval_source(&name).unwrap();
                assert!(!result.code.is_ok(), "{profile_name} {name}");
                assert_eq!(
                    result.result.to_str().as_ref(),
                    format!("wrong # args: should be \"{name} {usage}\""),
                    "{profile_name} {name}"
                );
            }
        }
    }
}

fn vm_for(release: TclVersion) -> tcl_vm::Vm {
    let mut vm = tcl_vm::test_support::native_vm_for_release(release, Box::new(std::io::sink()));
    let profile =
        DialectProfile::find(release.dialect_profile_name()).expect("the release has a profile");
    vm.set_compiler(Box::new(BytecodeCompileService::for_profile(profile)));
    vm
}

#[test]
fn c9_julian_workers_match_native_results() {
    crate::install_surfaces();
    for version in [TclVersion::V9_0, TclVersion::V9_1] {
        let mut vm = vm_for(version);
        for (command, expected) in [
            (
                "::tcl::clock::GetJulianDayFromEraYearMonthDay {era CE year 2024 month 1 dayOfMonth 1} 2299161",
                "era CE year 2024 month 1 dayOfMonth 1 julianDay 2460311",
            ),
            (
                "::tcl::clock::GetJulianDayFromEraYearWeekDay {era CE iso8601Year 2020 iso8601Week 5 dayOfWeek 3} 2299161",
                "era CE iso8601Year 2020 iso8601Week 5 dayOfWeek 3 julianDay 2458878",
            ),
        ] {
            let result = vm.try_eval_source(command).expect("command compiles");
            assert!(result.code.is_ok(), "{version:?}: {command}");
            assert_eq!(
                result.result.to_str().as_ref(),
                expected,
                "{version:?}: {command}"
            );
        }
    }
}

fn tclvm_probe(release: TclVersion, library: &Path) -> String {
    let mut vm = vm_for(release);
    vm.set_var(
        "::tcl_library",
        Value::string(library.to_string_lossy().into_owned()),
    )
    .expect("test library path is settable");
    let init = vm.init_library();
    assert!(
        init.code.is_ok(),
        "{release:?} init.tcl failed: {}",
        init.result.to_str()
    );
    let reached = vm
        .eval_source(&format!("{PROBE}\nprobe"))
        .expect("the probe compiles");
    assert!(
        reached.code.is_ok(),
        "{release:?} probe failed: {}",
        reached.result.to_str()
    );
    reached.result.to_str().to_string()
}

#[test]
fn clock_matches_tclsh_on_every_release() {
    crate::install_surfaces();
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for release in TclVersion::ALL {
        let Some(tree) =
            locate_source_tree(&repo_root, release, None).expect("source tree discovery")
        else {
            eprintln!("skipping {release:?}: no source tree");
            continue;
        };
        let oracle = match run_script_from_source_tree(
            &tree,
            release,
            format!("{PROBE}\nputs [probe]").as_bytes(),
        ) {
            Ok(outcome) => String::from_utf8_lossy(&outcome.stdout)
                .trim_end()
                .to_owned(),
            Err(error) => {
                eprintln!("skipping {release:?}: {error}");
                continue;
            }
        };
        let actual = tclvm_probe(release, &tree.library_dir());
        for (index, (want, got)) in oracle.lines().zip(actual.lines()).enumerate() {
            assert_eq!(got, want, "{release:?} probe {index}");
        }
        assert_eq!(
            actual.lines().count(),
            oracle.lines().count(),
            "{release:?}"
        );
    }
}

/// msgcat's `DefaultUnknown` compiles `format $src {*}$args` in a procedure;
/// 8.6 on has a `format` compiler, so the body falls back to plain dispatch.
#[test]
fn an_expanded_format_word_in_a_procedure_runs_by_plain_dispatch() {
    crate::install_surfaces();
    for release in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let mut vm = vm_for(release);
        let reached = vm
            .eval_source("proc q {a args} {format $a {*}$args}; list [q x] [q %s-%s a b]")
            .expect("the script compiles");
        assert!(
            reached.code.is_ok(),
            "{release:?}: {}",
            reached.result.to_str()
        );
        assert_eq!(&*reached.result.to_str(), "x a-b", "{release:?}");
    }
}
