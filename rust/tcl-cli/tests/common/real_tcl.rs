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

//! Small programs held to real Tcl: what each release of tclsh does with a
//! program, and what `tcl diag` should say about it.
//!
//! The outcomes table holds the program, the releases, the exit code and the
//! output. It is compared with every reference interpreter present. The
//! reports table holds one row per wanted report, with a status:
//!
//! - `expected`: reported, and right.
//! - `false`: reported today although real Tcl accepts the code.
//! - `missing`: not reported today although it should be. `*` stands for a
//!   line, code or severity that is not chosen yet.
//!
//! A fix changes the `false` and `missing` rows it settles, and the test fails
//! until it does.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use tcl_dialect::TclVersion;

const RELEASES: [&str; 5] = ["8.4", "8.5", "8.6", "9.0", "9.1"];

pub struct Report {
    pub file: PathBuf,
    pub line: usize,
    pub code: String,
    pub severity: String,
}

/// A new empty directory, removed when dropped.
pub struct ScratchDirectory(pub PathBuf);

impl ScratchDirectory {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "real-tcl-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The built `tcl` without the machine's own configuration.
pub fn tcl() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tcl"));
    command.env(
        "XDG_CONFIG_HOME",
        std::env::temp_dir().join("real-tcl-no-config"),
    );
    command
}

/// Every diagnostic of the built `tcl` for `files`, read as Tcl `release`.
pub fn diag(release: &str, files: &[PathBuf]) -> Vec<Report> {
    let output = tcl()
        .args(["diag", "--json", "--fail-on", "none", "--dialect"])
        .arg(format!("tcl{release}"))
        .args(files)
        .output()
        .expect("spawn tcl");
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let parsed = parsed.as_array().expect("one entry per file");
    assert_eq!(parsed.len(), files.len(), "every file is analysed");
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    parsed
        .iter()
        .flat_map(|entry| {
            let file = PathBuf::from(text(&entry["file"]));
            entry["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |row| Report {
                    file: file.clone(),
                    line: usize::try_from(row["line"].as_u64().unwrap()).unwrap(),
                    code: text(&row["code"]),
                    severity: text(&row["severity"]),
                })
        })
        .collect()
}

/// The tab-separated rows of a table, without its comment lines.
pub fn rows(table: &str) -> impl Iterator<Item = Vec<&str>> {
    table
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| line.split('\t').collect())
}

/// Whether a `8.4`, or `8.4-8.6`, column covers `release`.
pub fn covers(range: &str, release: &str) -> bool {
    let index = |wanted: &str| {
        RELEASES
            .iter()
            .position(|known| *known == wanted)
            .unwrap_or_else(|| panic!("unknown release {wanted}"))
    };
    let (first, last) = range.split_once('-').unwrap_or((range, range));
    (index(first)..=index(last)).contains(&index(release))
}

/// The exit code, then every line of output and the first line of the error,
/// without what differs between runs and releases: blank space and the number
/// in an object's automatic name.
pub fn outcome(tclsh: &Path, program: &Path, arguments: &[&str]) -> (String, String) {
    static OBJECT: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"oo::Obj\d+").unwrap());
    let directory = ScratchDirectory::new();
    let output = Command::new(tclsh)
        .arg(program)
        .args(arguments)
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
        OBJECT
            .replace_all(&text.join(" | "), "oo::Obj#")
            .into_owned(),
    )
}

/// Do `work` for each of `items` on every processor, and gather what it finds.
pub fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> Vec<R> + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        let running: Vec<_> = (0..threads.min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Vec::new();
                    while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                        found.extend(work(item));
                    }
                    found
                })
            })
            .collect();
        running
            .into_iter()
            .flat_map(|thread| thread.join().unwrap())
            .collect()
    })
}

pub struct Programs {
    /// Name and text of each program.
    pub texts: Vec<(String, String)>,
    pub outcomes: &'static str,
    pub reports: &'static str,
    /// What each program gets on its command line.
    pub arguments: &'static [&'static str],
    /// Style codes that say nothing about what a program does.
    pub ignored: &'static [&'static str],
}

impl Programs {
    /// The programs as files in one directory.
    pub fn write(&self) -> (ScratchDirectory, Vec<(String, PathBuf)>) {
        let directory = ScratchDirectory::new();
        let paths = self
            .texts
            .iter()
            .map(|(name, text)| {
                let path = directory.0.join(format!("{name}.tcl"));
                std::fs::write(&path, text).unwrap();
                (name.clone(), path)
            })
            .collect();
        (directory, paths)
    }

    /// The recorded exit code and output of a program.
    pub fn recorded(&self, name: &str, release: &str) -> Option<(String, String)> {
        rows(self.outcomes)
            .find(|row| row[0] == name && covers(row[1], release))
            .map(|row| (row[2].to_owned(), row[3].to_owned()))
    }

    pub fn check_tables(&self, releases: &[&str]) {
        let mut wrong = Vec::new();
        for (name, _) in &self.texts {
            if self.texts.iter().filter(|(other, _)| other == name).count() != 1 {
                wrong.push(format!("{name}: two programs have this name"));
            }
            for release in releases {
                let count = rows(self.outcomes)
                    .filter(|row| row[0] == name && covers(row[1], release))
                    .count();
                if count != 1 {
                    wrong.push(format!("{name}: {count} outcomes for Tcl {release}"));
                }
            }
        }
        for row in rows(self.outcomes).chain(rows(self.reports)) {
            if !self.texts.iter().any(|(name, _)| name == row[0]) {
                wrong.push(format!("{}: no such program", row[0]));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    pub fn check_outcomes(&self, releases: &[&str]) {
        let (_directory, paths) = self.write();
        let mut wrong = Vec::new();
        for release in releases {
            let version = TclVersion::from_version_string(release).unwrap();
            let Some(tclsh) = tcl_test_support::witness_tclsh(version) else {
                continue;
            };
            wrong.extend(in_parallel(&paths, |(name, path)| {
                let (exit, output) = outcome(&tclsh.path, path, self.arguments);
                let row = format!("{name}\t{release}\t{exit}\t{output}");
                let same = self.recorded(name, release) == Some((exit, output));
                (!same).then_some(row).into_iter().collect()
            }));
        }
        assert!(
            wrong.is_empty(),
            "real Tcl differs from the outcomes table:\n{}",
            wrong.join("\n")
        );
    }

    /// Compare the reports with the table, for `at_once` programs in one run.
    /// `tcl diag` reads its inputs as one project, so only a run of its own
    /// shows what a program gives alone.
    pub fn check_reports(&self, releases: &[&str], at_once: usize) {
        let (_directory, programs) = self.write();
        let paths: Vec<PathBuf> = programs.into_iter().map(|(_, path)| path).collect();
        let runs: Vec<(&str, &[PathBuf])> = releases
            .iter()
            .flat_map(|release| paths.chunks(at_once).map(move |share| (*release, share)))
            .collect();
        let reports = in_parallel(&runs, |(release, share)| {
            diag(release, share)
                .into_iter()
                .map(|report| (*release, report))
                .collect()
        });
        let mut found: BTreeMap<&str, BTreeMap<[String; 4], usize>> = BTreeMap::new();
        for (release, report) in reports {
            if self.ignored.contains(&report.code.as_str()) {
                continue;
            }
            let name = report.file.file_stem().unwrap().to_str().unwrap();
            let key = [
                name.to_owned(),
                report.line.to_string(),
                report.code,
                report.severity,
            ];
            *found.entry(release).or_default().entry(key).or_default() += 1;
        }
        let wrong: Vec<String> = releases
            .iter()
            .flat_map(|release| {
                self.report_differences(release, found.remove(release).unwrap_or_default())
            })
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// How the reports for Tcl `release` differ from the table.
    fn report_differences(
        &self,
        release: &str,
        mut found: BTreeMap<[String; 4], usize>,
    ) -> Vec<String> {
        let mut wrong = Vec::new();
        let applicable: Vec<_> = rows(self.reports)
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
                None => format!("Tcl {release}: {key:?} is not in the reports table"),
            });
        }
        wrong
    }
}
