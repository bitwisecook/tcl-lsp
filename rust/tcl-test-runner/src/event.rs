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

//! What a run reports, and the two ways it is written.

use std::io::Write;

use serde::Serialize;

use crate::shell::ShellKind;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
}

/// tcltest's own count. Its skipped tests include those `-match` left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Totals {
    pub passed: usize,
    pub failed: usize,
}

impl Counts {
    pub fn add(&mut self, other: Self) {
        self.passed += other.passed;
        self.failed += other.failed;
        self.skipped += other.skipped;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Passed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum Event {
    Start {
        version: u32,
        tclsh: String,
        shell: ShellKind,
        tcl: String,
        tcltest: String,
    },
    File {
        file: String,
    },
    Test(TestEvent),
    /// What a test, or the file around the tests, printed.
    Output {
        file: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        test: Option<String>,
        stream: Stream,
        text: String,
    },
    FileEnd {
        file: String,
        #[serde(flatten)]
        counts: Counts,
        /// What tcltest counted, when the tests reported here differ.
        #[serde(rename = "tcltestCounts", skip_serializing_if = "Option::is_none")]
        tcltest_counts: Option<Totals>,
        /// Why the file did not run to its end, as the shell reported it.
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    End {
        #[serde(flatten)]
        counts: Counts,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestEvent {
    pub file: String,
    /// One-based line of the `test` command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<f64>,
    /// The constraints that skipped the test.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constraints: Option<String>,
    /// The shell that has the commands those constraints ask for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_shell: Option<ShellKind>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<Failure>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureKind {
    Setup,
    Result,
    ErrorCode,
    ReturnCode,
    Output,
    ErrorOutput,
    Cleanup,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub kind: FailureKind,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub match_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_info: Option<String>,
}

/// Writes events as JSON lines, or as text for a person.
pub struct Writer<'w> {
    out: &'w mut dyn Write,
    json: bool,
    /// Tests skipped for want of another shell, for the closing hint.
    needs: Vec<(ShellKind, usize)>,
}

impl<'w> Writer<'w> {
    pub fn new(out: &'w mut dyn Write, json: bool) -> Self {
        Self {
            out,
            json,
            needs: Vec::new(),
        }
    }

    pub fn write(&mut self, event: &Event) -> Result<(), String> {
        let written = if self.json {
            serde_json::to_string(event)
                .map_err(std::io::Error::from)
                .and_then(|line| writeln!(self.out, "{line}"))
        } else {
            self.write_text(event)
        };
        written
            .and_then(|()| self.out.flush())
            .map_err(|error| format!("cannot write the report: {error}"))
    }

    fn write_text(&mut self, event: &Event) -> std::io::Result<()> {
        match event {
            Event::Start {
                tclsh,
                shell,
                tcl,
                tcltest,
                ..
            } => writeln!(self.out, "{tclsh} ({shell}, Tcl {tcl}, tcltest {tcltest})"),
            Event::File { .. } | Event::Output { .. } => Ok(()),
            Event::Test(test) => self.write_test(test),
            Event::FileEnd {
                file,
                counts,
                tcltest_counts,
                error,
            } => {
                writeln!(self.out, "{file}: {}", summary(*counts))?;
                if let Some(Totals { passed, failed }) = tcltest_counts {
                    writeln!(
                        self.out,
                        "{file}: tcltest itself counted {passed} passed, {failed} failed"
                    )?;
                }
                match error {
                    Some(error) => writeln!(self.out, "{file}: stopped early: {error}"),
                    None => Ok(()),
                }
            }
            Event::End { counts } => {
                writeln!(self.out, "Total: {}", summary(*counts))?;
                for (shell, tests) in &self.needs {
                    writeln!(
                        self.out,
                        "{tests} skipped test(s) use commands only the {shell} shell has; run them with --shell {shell}"
                    )?;
                }
                Ok(())
            }
        }
    }

    fn write_test(&mut self, test: &TestEvent) -> std::io::Result<()> {
        if let Some(shell) = test.needs_shell {
            match self.needs.iter_mut().find(|(kind, _)| *kind == shell) {
                Some((_, tests)) => *tests += 1,
                None => self.needs.push((shell, 1)),
            }
        }
        if test.status != Status::Failed {
            return Ok(());
        }
        let line = test
            .line
            .map_or_else(String::new, |line| format!(":{line}"));
        let description = test
            .description
            .as_ref()
            .map_or_else(String::new, |text| format!(" ({text})"));
        writeln!(
            self.out,
            "{}{line}: FAILED {}{description}",
            test.file, test.name
        )?;
        for failure in &test.failures {
            for line in failure.message.lines() {
                writeln!(self.out, "    {line}")?;
            }
        }
        Ok(())
    }
}

fn summary(counts: Counts) -> String {
    format!(
        "{} passed, {} failed, {} skipped",
        counts.passed, counts.failed, counts.skipped
    )
}
