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

//! One small program for each rule of tcltest.
//!
//! `outcomes.tsv` holds what tclsh 8.4 to 9.1 does with each program, and is
//! compared with every reference interpreter present. `reports.tsv` holds
//! what `tcl diag` should say, one row per report, with a status:
//!
//! - `expected`: reported, and right.
//! - `false`: reported today although real Tcl accepts the code.
//! - `missing`: not reported today although it should be. `*` stands for a
//!   code or severity that is not chosen yet.
//!
//! A fix changes the `false` and `missing` rows it settles, and the test fails
//! until it does.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tcl_dialect::TclVersion;

const RELEASES: [&str; 5] = ["8.4", "8.5", "8.6", "9.0", "9.1"];
const OUTCOMES: &str = include_str!("../fixtures/tcltest/outcomes.tsv");
const REPORTS: &str = include_str!("../fixtures/tcltest/reports.tsv");

/// The releases of a `8.4`, or `8.4-8.6`, column.
fn covers(range: &str, release: &str) -> bool {
    let index = |wanted: &str| {
        RELEASES
            .iter()
            .position(|known| *known == wanted)
            .unwrap_or_else(|| panic!("unknown release {wanted}"))
    };
    let (first, last) = range.split_once('-').unwrap_or((range, range));
    (index(first)..=index(last)).contains(&index(release))
}

fn programs() -> Vec<(String, PathBuf)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tcltest/programs");
    let mut found: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            (name, path)
        })
        .collect();
    found.sort();
    found
}

/// The exit code, then every line of output and the first line of the error,
/// with the blank space that differs between releases left out.
fn outcome(tclsh: &Path, program: &Path) -> (String, String) {
    let directory = super::ScratchDirectory::new();
    let output = Command::new(tclsh)
        .arg(program)
        .args(["-verbose", "ps"])
        .current_dir(&directory.0)
        .env_remove("TCL_LIBRARY")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let lines = |bytes: &[u8]| -> Vec<String> {
        String::from_utf8_lossy(bytes)
            .lines()
            .map(|line| line.trim().replace('\t', " "))
            .filter(|line| !line.is_empty())
            .collect()
    };
    let mut text = lines(&output.stdout);
    text.extend(
        lines(&output.stderr)
            .first()
            .map(|line| format!("stderr: {line}")),
    );
    if text.is_empty() {
        text.push("-".to_owned());
    }
    (
        output
            .status
            .code()
            .map_or_else(|| "signal".to_owned(), |code| code.to_string()),
        text.join(" | "),
    )
}

#[test]
fn every_program_has_one_outcome_per_release() {
    let mut wrong = Vec::new();
    for (name, _) in programs() {
        for release in RELEASES {
            let count = super::rows(OUTCOMES)
                .filter(|row| row[0] == name && covers(row[1], release))
                .count();
            if count != 1 {
                wrong.push(format!("{name}: {count} outcomes for Tcl {release}"));
            }
        }
    }
    let known: Vec<String> = programs().into_iter().map(|(name, _)| name).collect();
    for row in super::rows(OUTCOMES).chain(super::rows(REPORTS)) {
        if !known.iter().any(|name| name == row[0]) {
            wrong.push(format!("{}: no such program", row[0]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn real_tcl_gives_the_recorded_outcomes() {
    let mut wrong = Vec::new();
    for release in RELEASES {
        let version = TclVersion::from_version_string(release).unwrap();
        let Some(tclsh) = tcl_test_support::witness_tclsh(version) else {
            continue;
        };
        for (name, path) in programs() {
            let (exit, output) = outcome(&tclsh.path, &path);
            let recorded = super::rows(OUTCOMES)
                .find(|row| row[0] == name && covers(row[1], release))
                .map(|row| (row[2].to_owned(), row[3].to_owned()));
            if recorded != Some((exit.clone(), output.clone())) {
                wrong.push(format!("{name}\t{release}\t{exit}\t{output}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "real Tcl differs from outcomes.tsv:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn the_reports_are_the_recorded_ones() {
    check_reports(&["8.4", "8.6", "9.0"]);
}

#[test]
#[ignore = "repeats the reports check for the releases between; run explicitly with --ignored"]
fn the_reports_are_the_recorded_ones_on_the_other_releases() {
    check_reports(&["8.5", "9.1"]);
}

fn check_reports(releases: &[&str]) {
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let running: Vec<_> = releases
            .iter()
            .map(|release| scope.spawn(|| report_differences(release)))
            .collect();
        running
            .into_iter()
            .flat_map(|thread| thread.join().unwrap())
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How the reports for Tcl `release` differ from the table.
fn report_differences(release: &str) -> Vec<String> {
    let programs = programs();
    let paths: Vec<PathBuf> = programs.iter().map(|(_, path)| path.clone()).collect();
    let mut wrong = Vec::new();
    let mut found: BTreeMap<[String; 4], usize> = BTreeMap::new();
    for report in super::diag(release, &paths) {
        let name = report.file.file_stem().unwrap().to_str().unwrap();
        let key = [
            name.to_owned(),
            report.line.to_string(),
            report.code,
            report.severity,
        ];
        *found.entry(key).or_default() += 1;
    }
    let applicable: Vec<_> = super::rows(REPORTS)
        .filter(|row| covers(row[1], release))
        .collect();
    for row in &applicable {
        let key = [row[0], row[2], row[3], row[4]].map(str::to_owned);
        match row[5] {
            "expected" | "false" => match found.get_mut(&key) {
                Some(count) if *count > 0 => *count -= 1,
                _ if row[5] == "false" => wrong.push(format!(
                    "Tcl {release}: no longer reported, so remove the row: {row:?}"
                )),
                _ => wrong.push(format!("Tcl {release}: lost {row:?}")),
            },
            "missing" => {}
            status => panic!("unknown status {status}"),
        }
    }
    for (key, _) in found.iter().filter(|(_, count)| **count > 0) {
        let gap = applicable.iter().find(|row| {
            row[5] == "missing"
                && [row[0], row[2], row[3], row[4]]
                    .iter()
                    .zip(key)
                    .all(|(wanted, got)| *wanted == "*" || wanted == got)
        });
        wrong.push(match gap {
            Some(row) => format!(
                "Tcl {release}: {key:?} is now reported, so make its row `expected`: {row:?}"
            ),
            None => format!("Tcl {release}: {key:?} is not in reports.tsv"),
        });
    }
    wrong
}
