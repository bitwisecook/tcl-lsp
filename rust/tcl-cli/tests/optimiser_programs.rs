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

//! `tcl opt` leaves what a program does as it was. Each program under
//! `fixtures/optimiser/` comes from the issue its `=== #N` heading names, or was found wrong under
//! the release it names. It
//! runs under every reference tclsh before and after the rewrite its own
//! release gets, and must exit, print and fail alike.

#[path = "optimiser_programs/common.rs"]
mod common;
#[path = "optimiser_programs/irules_events.rs"]
mod irules_events;
#[path = "optimiser_programs/later_value_transfers.rs"]
mod later_value_transfers;
#[path = "optimiser_programs/miscompiles.rs"]
mod miscompiles;
#[path = "optimiser_programs/rebound_builtins.rs"]
mod rebound_builtins;
#[path = "optimiser_programs/reports.rs"]
mod reports;
#[path = "optimiser_programs/rewrite.rs"]
mod rewrite;
#[path = "optimiser_programs/scratch.rs"]
mod scratch;
#[path = "optimiser_programs/script_reads.rs"]
mod script_reads;
#[path = "optimiser_programs/source_escapes.rs"]
mod source_escapes;
#[path = "optimiser_programs/transfer_witnesses.rs"]
mod transfer_witnesses;
#[path = "optimiser_programs/value_transfers.rs"]
mod value_transfers;

use common::{RELEASES, output_of, tcl};
use std::path::Path;
use std::process::Command;

/// `source` rewritten for `dialect`, or `None` when nothing was rewritten.
fn optimised(source: &str, dialect: &str) -> Option<String> {
    let output = output_of(
        tcl()
            .args(["opt", "--source", source, "--profile", "full"])
            .args(["--dialect", dialect]),
    );
    assert!(
        output.status.success(),
        "tcl opt under {dialect}: {}\n{source}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("utf-8 output");
    text.lines()
        .any(|line| line.starts_with("# optimised: "))
        .then_some(text)
}

/// What a program does: its exit code, what it prints, and the message it
/// fails with. The rest of a trace quotes the source, which a rewrite changes,
/// and Jim puts the failing line's number before the message.
fn behaviour(shell: &Path, script: &str) -> (Option<i32>, String, String) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "optimiser-program-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    std::fs::write(directory.join("program.tcl"), script).expect("scratch program");
    let output = Command::new(shell)
        .arg("program.tcl")
        .current_dir(&directory)
        .env("LC_ALL", "C.UTF-8")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("failed to run the Tcl shell");
    std::fs::remove_dir_all(&directory).expect("remove the scratch directory");
    let error = String::from_utf8_lossy(&output.stderr);
    let message = error.lines().next().unwrap_or_default();
    let message = message
        .split_once(": Error: ")
        .map_or(message, |(_, message)| message);
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        message.to_owned(),
    )
}

/// The `(heading, program)` pairs of one fixture file.
fn programs(fixture: &str) -> Vec<(&str, &str)> {
    fixture
        .strip_prefix("=== ")
        .expect("a fixture starts with a heading")
        .split("\n=== ")
        .map(|section| {
            section
                .split_once('\n')
                .expect("a program under its heading")
        })
        .collect()
}

fn assert_programs_run_alike(fixture: &str) {
    let tclshs = RELEASES.into_iter().filter_map(|release| {
        let version = tcl_dialect::TclVersion::from_version_string(release)?;
        let shell = tcl_test_support::witness_tclsh(version)?;
        Some((format!("tcl{release}"), shell.path))
    });
    let jimsh = tcl_test_support::locate_jimsh().expect("a usable jimsh");
    let shells = tclshs.chain(jimsh.map(|shell| ("jim".to_owned(), shell.path)));
    let mut changed = Vec::new();
    for (dialect, shell) in shells {
        for (issue, program) in programs(fixture) {
            let Some(rewritten) = optimised(program, &dialect) else {
                continue;
            };
            let before = behaviour(&shell, program);
            let after = behaviour(&shell, &rewritten);
            if before != after {
                changed.push(format!(
                    "{issue} under {dialect}:\n{program}\n{before:?}\n--- rewritten\n{rewritten}\n{after:?}"
                ));
            }
        }
    }
    assert!(
        changed.is_empty(),
        "{} rewrites change what a program does:\n{}",
        changed.len(),
        changed.join("\n")
    );
}

#[test]
fn programs_of_issues_before_2619_run_alike() {
    assert_programs_run_alike(include_str!("fixtures/optimiser/before_2619.txt"));
}

#[test]
fn programs_of_issues_from_2619_run_alike() {
    assert_programs_run_alike(include_str!("fixtures/optimiser/from_2619.txt"));
}

#[test]
fn programs_of_issues_from_3262_run_alike() {
    assert_programs_run_alike(include_str!("fixtures/optimiser/from_3262.txt"));
}

#[test]
fn programs_of_issues_from_3310_run_alike() {
    assert_programs_run_alike(include_str!("fixtures/optimiser/from_3310.txt"));
}

#[test]
fn programs_of_issues_from_3346_run_alike() {
    assert_programs_run_alike(include_str!("fixtures/optimiser/from_3346.txt"));
}

#[test]
fn programs_of_issues_from_3394_run_alike() {
    assert_programs_run_alike(include_str!("fixtures/optimiser/from_3394.txt"));
}

#[test]
fn programs_of_issues_from_3509_run_alike() {
    assert_programs_run_alike(include_str!("fixtures/optimiser/from_3509.txt"));
}

#[test]
fn programs_found_by_a_sweep_run_alike() {
    assert_programs_run_alike(include_str!("fixtures/optimiser/found_by_sweep.txt"));
}

/// tclsh 8.4 to 8.6 read a script in the locale's encoding, so an escape
/// written out as the character it stands for is another value there.
#[test]
fn an_escape_stays_an_escape_before_9_0() {
    for program in [
        "set x \\xc0; puts $x",
        "set x \\xc0; puts \"a $x\"",
        "set x \"\\u4e2d b\"; puts $x",
        "set r {}; append r \\xc0; append r b; puts $r",
        "puts [subst \"a\\xc0\"]",
        "puts [join [list a \\xc0] ,]",
        "proc p {} {return \\xc0}; puts [p]",
        "set a \\xe9; proc p {v} {puts $v}; p $a",
    ] {
        for release in ["8.4", "8.5", "8.6"] {
            let rewritten = optimised(program, &format!("tcl{release}"));
            assert!(
                rewritten.as_deref().is_none_or(str::is_ascii),
                "{release}: {rewritten:?}"
            );
        }
    }
    let raw = optimised("set x À; puts $x\n", "tcl8.6").expect("a rewrite");
    assert!(raw.contains("puts À"), "{raw}");
}

/// A store that a loop makes with a value it changes, one program to a line.
#[test]
fn stores_in_loops_keep_their_programs_alike() {
    let programs: String = include_str!("fixtures/optimiser/loop_stores.txt")
        .lines()
        .flat_map(|program| ["\n=== ", program, "\n", program])
        .collect();
    assert_programs_run_alike(programs.trim_start());
}

/// One program to a line. A callback replaces `string`, or leaves it alone.
#[test]
fn a_builtin_that_a_callback_may_replace_is_not_folded() {
    let programs: String = include_str!("fixtures/optimiser/callbacks.txt")
        .lines()
        .flat_map(|program| ["\n=== ", program, "\n", program])
        .collect();
    assert_programs_run_alike(programs.trim_start());
    for program in include_str!("fixtures/optimiser/callbacks.txt").lines() {
        let replaces_string = program.contains("proc ::string");
        for release in ["8.4", "8.6", "9.0"] {
            let rewritten = optimised(program, &format!("tcl{release}"))
                .is_some_and(|out| out.contains("puts 3") || out.contains("]3"));
            assert!(!(rewritten && replaces_string), "{release}: {program}");
        }
    }
}

/// #3256: a store goes only with the reads it feeds, so turning the rewrite of
/// the reads off keeps it.
#[test]
fn a_store_outlives_reads_whose_rewrite_is_disabled() {
    let source = "proc p {x} {\n    set n 41\n    puts $n\n    if {$x} {puts \"n=$n\"}\n}\np 1\n";
    for flags in [
        ["--profile", "full", "--disable", "O100,O102"],
        ["--profile", "off", "--enable", "O109"],
    ] {
        let mut args = vec!["opt", "--source", source, "--dialect", "tcl8.6"];
        args.extend(flags);
        assert!(common::run_tcl(&args).contains("set n 41"), "{flags:?}");
    }
}
