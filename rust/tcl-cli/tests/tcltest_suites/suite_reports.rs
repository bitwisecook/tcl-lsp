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

//! The errors `tcl diag` reports on the test files of Tcl 9.0 and Tcllib 2.0.
//!
//! An `E` code says that the code fails. Inside a test that ran and passed in
//! real Tcl, and with the severity `error`, it is a false report.
//! `suite_reports.tsv` lists every such error with a status:
//!
//! - `false`: inside a test that passed.
//! - `unproven`: outside a test, or in one that was skipped or failed here.
//!
//! The number of `false` rows may only fall. A pull request checks a sample of
//! Tcl's files; the ignored test checks them all, and rewrites the table when
//! `TCLTEST_REPORTS_UPDATE=1` is set. It refuses a table with more false
//! reports, unless the variable is `accept-rise`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tcl_dialect::TclVersion;

const TABLE: &str = include_str!("../fixtures/tcltest/suite_reports.tsv");
const UPDATE: &str = "TCLTEST_REPORTS_UPDATE";
const TRUTH_LIMIT: Duration = Duration::from_secs(120);

/// Small files of Tcl's suite with many of its false reports.
const SAMPLE: [&str; 9] = [
    "coroutine.test",
    "error.test",
    "for-old.test",
    "foreach.test",
    "history.test",
    "if-old.test",
    "incr.test",
    "proc-old.test",
    "set-old.test",
];

/// File, line and code.
type Place = (String, usize, String);

struct Suite {
    name: &'static str,
    version: TclVersion,
    root: PathBuf,
}

impl Suite {
    fn tcl() -> Option<Self> {
        let tree =
            tcl_test_support::locate_source_tree(&super::repository_root(), TclVersion::V9_0, None)
                .expect("Tcl 9.0 source tree");
        if tree.is_none() {
            eprintln!("skipped: no Tcl 9.0 source tree (make ensure-tcl90-reference)");
        }
        Some(Self {
            name: "tcl9.0",
            version: TclVersion::V9_0,
            root: tree?.tests_dir().canonicalize().unwrap(),
        })
    }

    fn tcllib() -> Option<Self> {
        let root = std::env::var_os("TCLLIB_2_0_DIR").map_or_else(
            || super::repository_root().join("tmp/tcllib-2.0"),
            PathBuf::from,
        );
        if !root.is_dir() {
            eprintln!("skipped: no Tcllib 2.0 under tmp/ (fetch it, or set TCLLIB_2_0_DIR)");
            return None;
        }
        Some(Self {
            name: "tcllib2.0",
            version: TclVersion::V8_6,
            root: root.canonicalize().unwrap(),
        })
    }

    /// Every test file, the largest first.
    fn files(&self) -> Vec<String> {
        let mut found = Vec::new();
        let mut directories = vec![self.root.clone()];
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(directory).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    directories.push(path);
                } else if path
                    .extension()
                    .is_some_and(|extension| extension == "test")
                {
                    let name = path.strip_prefix(&self.root).unwrap();
                    let name = name.to_str().unwrap().replace('\\', "/");
                    found.push((std::cmp::Reverse(entry.metadata().unwrap().len()), name));
                }
            }
        }
        found.sort();
        found.into_iter().map(|(_, name)| name).collect()
    }

    /// How often `tcl diag` reports an error at each place in `files`.
    fn errors(&self, files: &[String]) -> BTreeMap<Place, usize> {
        let mut found = BTreeMap::new();
        for reports in in_parallel(files, |share| {
            let paths: Vec<PathBuf> = share.iter().map(|file| self.root.join(file)).collect();
            super::diag(self.version.version_string(), &paths)
        }) {
            for report in reports {
                if report.severity != "error" || !report.code.starts_with('E') {
                    continue;
                }
                let file = report.file.strip_prefix(&self.root).unwrap();
                let file = file.to_str().unwrap().replace('\\', "/");
                *found.entry((file, report.line, report.code)).or_default() += 1;
            }
        }
        found
    }

    /// The table's rows for `files`: the count and the status at each place.
    fn recorded(&self, files: &[String]) -> BTreeMap<Place, (usize, String)> {
        super::rows(TABLE)
            .filter(|row| row[0] == self.name && files.iter().any(|file| file == row[1]))
            .map(|row| {
                (
                    (
                        row[1].to_owned(),
                        row[2].parse().unwrap(),
                        row[3].to_owned(),
                    ),
                    (row[4].parse().unwrap(), row[5].to_owned()),
                )
            })
            .collect()
    }

    /// How the reports for `files` differ from the table.
    fn differences(&self, files: &[String]) -> Vec<String> {
        let found = self.errors(files);
        let recorded = self.recorded(files);
        let places: BTreeSet<&Place> = found.keys().chain(recorded.keys()).collect();
        places
            .into_iter()
            .filter_map(|place| {
                let now = found.get(place).copied().unwrap_or_default();
                let before = recorded.get(place).map_or(0, |(count, _)| *count);
                let change = match now.cmp(&before) {
                    std::cmp::Ordering::Equal => return None,
                    std::cmp::Ordering::Greater => "new error, so check it against real Tcl",
                    std::cmp::Ordering::Less => "error gone, so update the table",
                };
                let (file, line, code) = place;
                Some(format!(
                    "{} {file}:{line} {code}: {before} before, {now} now: {change}",
                    self.name
                ))
            })
            .collect()
    }

    /// The lines of `file` inside tests that passed under `tclsh`, without
    /// those a failed or skipped run of a test covers too.
    fn passed_lines(&self, tclsh: &Path, file: &str) -> BTreeSet<usize> {
        let directory = super::ScratchDirectory::new();
        let output = directory.0.join("passed-tests.out");
        let driver =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tcltest/passed_tests.tcl");
        let mut child = Command::new(tclsh)
            .arg(driver)
            .arg(self.root.join(file))
            .arg(&output)
            .current_dir(&directory.0)
            .env_remove("TCL_LIBRARY")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > TRUTH_LIMIT {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let (mut passed, mut other) = (BTreeSet::new(), BTreeSet::new());
        for row in std::fs::read_to_string(&output).unwrap_or_default().lines() {
            let mut words = row.split(' ');
            let outcome = words.next().unwrap();
            let mut number = || words.next().unwrap().parse::<usize>().unwrap();
            let (first, count) = (number(), number());
            match outcome {
                "Passed" => passed.extend(first..first + count),
                "Failed" | "Skipped" => other.extend(first..first + count),
                _ => {}
            }
        }
        passed.difference(&other).copied().collect()
    }

    /// Today's rows, with the status real Tcl gives them.
    fn table(&self) -> Vec<(Place, usize, &'static str)> {
        let tclsh = tcl_test_support::witness_tclsh(self.version)
            .expect("an update needs the reference interpreter");
        let errors = self.errors(&self.files());
        let files: Vec<String> = errors
            .keys()
            .map(|(file, ..)| file.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let passed: BTreeMap<String, BTreeSet<usize>> = in_parallel(&files, |share| {
            share
                .iter()
                .map(|file| (file.clone(), self.passed_lines(&tclsh.path, file)))
                .collect::<Vec<_>>()
        })
        .into_iter()
        .flatten()
        .collect();
        errors
            .into_iter()
            .map(|(place, count)| {
                let status = if passed[&place.0].contains(&place.1) {
                    "false"
                } else {
                    "unproven"
                };
                (place, count, status)
            })
            .collect()
    }
}

/// Deal `files` out to one thread per processor and gather what each gives.
fn in_parallel<T: Send>(files: &[String], work: impl Fn(&[String]) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let shares: Vec<Vec<String>> = (0..threads)
        .map(|offset| {
            files
                .iter()
                .skip(offset)
                .step_by(threads)
                .cloned()
                .collect()
        })
        .filter(|share: &Vec<String>| !share.is_empty())
        .collect();
    std::thread::scope(|scope| {
        let running: Vec<_> = shares
            .iter()
            .map(|share| scope.spawn(|| work(share)))
            .collect();
        running
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect()
    })
}

fn assert_unchanged(differences: &[String]) {
    assert!(
        differences.is_empty(),
        "the errors on test files changed:\n{}\n\n\
         To update the table: {UPDATE}=1 cargo test -p tcl-cli --test tcltest_suites \
         -- --ignored every_error_on_a_test_file_is_recorded",
        differences.join("\n")
    );
}

#[test]
fn a_sample_of_tcls_test_files_gets_no_new_error() {
    let Some(suite) = Suite::tcl() else { return };
    assert_unchanged(&suite.differences(&SAMPLE.map(str::to_owned)));
}

#[test]
#[ignore = "analyses the 590 test files of Tcl and Tcllib; run explicitly with --ignored"]
fn every_error_on_a_test_file_is_recorded() {
    let suites = [Suite::tcl(), Suite::tcllib()];
    let Ok(update) = std::env::var(UPDATE) else {
        let differences: Vec<String> = suites
            .iter()
            .flatten()
            .flat_map(|suite| suite.differences(&suite.files()))
            .collect();
        return assert_unchanged(&differences);
    };
    let mut table = "# suite\tfile\tline\tcode\tcount\tstatus\n".to_owned();
    for suite in suites {
        let suite = suite.expect("an update needs both suites");
        let rows = suite.table();
        let now: usize = rows
            .iter()
            .filter(|(_, _, status)| *status == "false")
            .map(|(_, count, _)| count)
            .sum();
        let before: usize = super::rows(TABLE)
            .filter(|row| row[0] == suite.name && row[5] == "false")
            .map(|row| row[4].parse::<usize>().unwrap())
            .sum();
        eprintln!("{}: {before} false reports before, {now} now", suite.name);
        assert!(
            now <= before || update == "accept-rise",
            "{}: false reports may only fall, and rose from {before} to {now}",
            suite.name
        );
        for ((file, line, code), count, status) in rows {
            writeln!(
                table,
                "{}\t{file}\t{line}\t{code}\t{count}\t{status}",
                suite.name
            )
            .unwrap();
        }
    }
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tcltest/suite_reports.tsv");
    std::fs::write(path, table).unwrap();
}
