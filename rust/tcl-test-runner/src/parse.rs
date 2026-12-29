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

//! Reads what tcltest prints back into tests.
//!
//! tcltest has no machine-readable output. The lines `-verbose` asks for have
//! the same shape in tcltest 2.2 to 2.6, except that a test can print anything
//! in between, also without a newline at the end.

use std::time::Instant;

use crate::event::{Counts, Event, Failure, FailureKind, Status, Stream, TestEvent, Totals};
use crate::shell::ShellKind;
use crate::written::WrittenTests;

const LOCATION: &str = ": error: test failed: ";

pub struct Parser<'r> {
    file: &'r str,
    shell: ShellKind,
    written: &'r WrittenTests,
    /// The tests that started and have not ended, the innermost last. A test can
    /// run others, and it can print lines like tcltest's own.
    running: Vec<Running>,
    /// When the line being read was printed.
    now: Instant,
    line: Option<u32>,
    /// Blank lines not yet known to be the test's own.
    blank: usize,
    /// The line before closed a failure, which tcltest follows with a blank.
    closed: bool,
    failure: Option<Heading>,
    counts: Counts,
    /// Passed and failed, from the summary lines `cleanupTests` prints.
    summary: Counts,
    summarised: bool,
}

struct Running {
    name: String,
    started: Instant,
}

/// A failure being read, up to its closing `==== NAME FAILED`.
struct Heading {
    text: String,
    message: Vec<String>,
}

impl<'r> Parser<'r> {
    pub fn new(file: &'r str, shell: ShellKind, written: &'r WrittenTests) -> Self {
        Self {
            file,
            shell,
            written,
            running: Vec::new(),
            now: Instant::now(),
            line: None,
            blank: 0,
            closed: false,
            failure: None,
            counts: Counts::default(),
            summary: Counts::default(),
            summarised: false,
        }
    }

    /// The larger of what was seen and what tcltest counted: a test can close
    /// the channel tcltest reports on.
    pub fn counts(&self) -> Counts {
        Counts {
            passed: self.counts.passed.max(self.summary.passed),
            failed: self.counts.failed.max(self.summary.failed),
            skipped: self.counts.skipped,
        }
    }

    /// tcltest's own count, when the tests read do not add up to it.
    pub fn differing_counts(&self) -> Option<Totals> {
        let Counts { passed, failed, .. } = self.summary;
        let same = (passed, failed) == (self.counts.passed, self.counts.failed);
        (self.summarised && !same).then_some(Totals { passed, failed })
    }

    fn current(&self) -> Option<String> {
        self.running.last().map(|test| test.name.clone())
    }

    /// Whether a result for `name` can be tcltest's: with tests running, only
    /// one of them can end.
    fn can_end(&self, name: &str) -> bool {
        self.running.is_empty() || self.running.iter().any(|test| test.name == name)
    }

    pub fn stderr_line(&self, text: String) -> Event {
        Event::Output {
            file: self.file.to_owned(),
            test: self.current(),
            stream: Stream::Stderr,
            text,
        }
    }

    pub fn line(&mut self, line: &str, at: Instant) -> Vec<Event> {
        self.now = at;
        let mut events = Vec::new();
        if std::mem::take(&mut self.closed) && line.is_empty() {
            return events;
        }
        if self.failure.is_some() {
            self.failure_line(line, &mut events);
        } else if line.is_empty() {
            self.blank += 1;
        } else if !self.own_line(line, &mut events) {
            self.output(line, &mut events);
        }
        events
    }

    /// The end of the output; a failure cut short is still a failure.
    pub fn finish(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some(heading) = self.failure.take() {
            let name = self.current().unwrap_or_else(|| heading.text.clone());
            self.failed(&name, &heading, &mut events);
        }
        events
    }

    /// Whether tcltest wrote `line`, taking it in if so.
    fn own_line(&mut self, line: &str, events: &mut Vec<Event>) -> bool {
        if let Some((printed, name)) = marked(line, "---- ", " start") {
            self.output(printed, events);
            self.running.push(Running {
                name: name.to_owned(),
                started: self.now,
            });
            self.line = None;
            return true;
        }
        if let Some((printed, name)) =
            marked(line, "++++ ", " PASSED").filter(|(_, name)| self.can_end(name))
        {
            self.output(printed, events);
            let event = self.test(name, Status::Passed);
            events.push(event);
            return true;
        }
        if let Some((name, reason)) = line
            .strip_prefix("++++ ")
            .and_then(|rest| rest.split_once(" SKIPPED: "))
        {
            self.output("", events);
            let mut event = self.test(name, Status::Skipped);
            if let Event::Test(test) = &mut event {
                test.constraints = Some(reason.to_owned());
                test.needs_shell = self.shell_for(reason);
            }
            events.push(event);
            return true;
        }
        if let Some((place, _)) = line.split_once(LOCATION) {
            self.line = place
                .strip_prefix(self.file)
                .and_then(|rest| rest.strip_prefix(':'))
                .and_then(|line| line.parse().ok())
                // tcltest writes 0 when it cannot find the test.
                .filter(|&line| line > 0);
            return true;
        }
        if let Some(rest) = line.strip_prefix("==== ") {
            let heading = rest.strip_suffix(" FAILED");
            let ours = self.running.iter().any(|test| {
                rest.strip_prefix(test.name.as_str())
                    .is_some_and(|rest| rest.starts_with(' '))
            });
            if ours || (heading.is_some() && self.running.is_empty()) {
                self.blank = 0;
                self.failure = Some(Heading {
                    text: heading.unwrap_or(rest).to_owned(),
                    message: Vec::new(),
                });
                return true;
            }
        }
        if self.running.is_empty()
            && let Some(counts) = summary_counts(line)
        {
            self.summary.add(counts);
            self.summarised = true;
            self.blank = 0;
            return true;
        }
        self.summarised && self.running.is_empty() && is_summary_detail(line)
    }

    fn failure_line(&mut self, line: &str, events: &mut Vec<Event>) {
        let Some(heading) = self.failure.as_mut() else {
            return;
        };
        let closing = line
            .strip_prefix("==== ")
            .and_then(|rest| rest.strip_suffix(" FAILED"))
            .filter(|name| {
                let ours = heading.text.strip_prefix(name);
                ours.is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
                    && (self.running.is_empty() || self.running.iter().any(|t| t.name == *name))
            });
        let Some(name) = closing else {
            heading.message.push(line.to_owned());
            return;
        };
        if let Some(heading) = self.failure.take() {
            self.closed = true;
            self.failed(name, &heading, events);
        }
    }

    fn failed(&mut self, name: &str, heading: &Heading, events: &mut Vec<Event>) {
        let mut event = self.test(name, Status::Failed);
        if let Event::Test(test) = &mut event {
            test.failures = failures(&heading.message);
            let description = heading.text.get(name.len()..).unwrap_or_default().trim();
            if !description.is_empty() {
                test.description = Some(description.to_owned());
            }
        }
        events.push(event);
    }

    fn output(&mut self, text: &str, events: &mut Vec<Event>) {
        let blank = std::mem::take(&mut self.blank);
        let lines = std::iter::repeat_n("", blank).chain((!text.is_empty()).then_some(text));
        events.extend(lines.map(|text| Event::Output {
            file: self.file.to_owned(),
            test: self.current(),
            stream: Stream::Stdout,
            text: text.to_owned(),
        }));
    }

    fn test(&mut self, name: &str, status: Status) -> Event {
        let written = self.written.get(name);
        let started = self.running.iter().rposition(|test| test.name == name);
        let started = started.map(|at| {
            let started = self.running[at].started;
            self.running.truncate(at);
            started
        });
        match status {
            Status::Passed => self.counts.passed += 1,
            Status::Failed => self.counts.failed += 1,
            Status::Skipped => self.counts.skipped += 1,
        }
        Event::Test(TestEvent {
            file: self.file.to_owned(),
            line: self.line.take().or_else(|| written.map(|test| test.line)),
            name: name.to_owned(),
            description: written.and_then(|test| test.description.clone()),
            status,
            duration_ms: started.map(|at| milliseconds(self.now.duration_since(at))),
            constraints: None,
            needs_shell: None,
            failures: Vec::new(),
        })
    }

    /// The shell that would run a test skipped for `constraints`, when they are
    /// all commands of one: by convention such a constraint has the name of the
    /// command it looks for.
    fn shell_for(&self, constraints: &str) -> Option<ShellKind> {
        let mut shells = constraints.split_whitespace().map(ShellKind::with_command);
        let first = shells.next()??;
        (first != self.shell && shells.all(|shell| shell == Some(first))).then_some(first)
    }
}

/// Milliseconds to a tenth; the pipe between us is no more exact than that.
fn milliseconds(took: std::time::Duration) -> f64 {
    (took.as_secs_f64() * 10_000.0).round() / 10.0
}

/// What came before tcltest's own words on a line, and what stands between
/// `open` and `close`.
fn marked<'l>(line: &'l str, open: &str, close: &str) -> Option<(&'l str, &'l str)> {
    let rest = line.strip_suffix(close)?;
    let at = rest.find(open)?;
    Some((&rest[..at], &rest[at + open.len()..]))
}

/// The counts of `FILE:\tTotal\tN\tPassed\tN\tSkipped\tN\tFailed\tN`. Its
/// skipped tests include those `-match` left out, which are not reported.
fn summary_counts(line: &str) -> Option<Counts> {
    let (_, counts) = line.split_once(":\tTotal\t")?;
    let words: Vec<&str> = counts.split('\t').collect();
    let [_, "Passed", passed, "Skipped", _, "Failed", failed] = words[..] else {
        return None;
    };
    Some(Counts {
        passed: passed.parse().ok()?,
        failed: failed.parse().ok()?,
        skipped: 0,
    })
}

/// The lines `cleanupTests` prints after its summary line.
fn is_summary_detail(line: &str) -> bool {
    line == "Number of tests skipped for each constraint:"
        || line
            .strip_prefix('\t')
            .and_then(|rest| rest.split_once('\t'))
            .is_some_and(|(count, _)| count.parse::<usize>().is_ok())
        || (line.starts_with("Sourced ") && line.ends_with(" Test Files."))
}

/// The parts of a failure. Each starts with `---- `; what a test compared
/// comes as two of them, first what it got and then what it should have been.
fn failures(message: &[String]) -> Vec<Failure> {
    let mut sections: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in message {
        match (line.strip_prefix("---- "), sections.last_mut()) {
            (Some(title), _) => sections.push((title, Vec::new())),
            (None, Some((_, body))) => body.push(line),
            (None, None) => {}
        }
    }
    let mut found: Vec<Failure> = Vec::new();
    for (title, body) in sections {
        let body = body.join("\n");
        let raw = if body.is_empty() {
            title.to_owned()
        } else {
            format!("{title}\n{body}")
        };
        if let Some(info) = title.strip_prefix("errorInfo").and_then(after_colon) {
            if let Some(failure) = found.last_mut() {
                failure.error_info = Some(join(info, &body));
            }
            continue;
        }
        if title.starts_with("errorCode") {
            continue;
        }
        if let Some((_, expected)) = title.split_once(" should have been")
            && let Some(failure) = found.last_mut()
        {
            failure.match_mode = expected
                .strip_prefix(" (")
                .and_then(|rest| rest.strip_suffix(" matching):"))
                .map(str::to_owned);
            failure.expected = Some(if failure.match_mode.is_some() {
                body
            } else {
                let value = expected.strip_prefix(" one of").unwrap_or(expected);
                unquote(value.strip_prefix(':').unwrap_or(value).trim()).to_owned()
            });
            failure.message.push('\n');
            failure.message.push_str(&raw);
            continue;
        }
        let (kind, actual) = classify(title, body);
        found.push(Failure {
            kind,
            message: raw,
            expected: None,
            actual,
            match_mode: None,
            error_info: None,
        });
    }
    found
}

fn classify(title: &str, body: String) -> (FailureKind, Option<String>) {
    match title {
        "Result was:" => (FailureKind::Result, Some(body)),
        "Output was:" => (FailureKind::Output, Some(body)),
        "Error output was:" => (FailureKind::ErrorOutput, Some(body)),
        "Test setup failed:" => (FailureKind::Setup, None),
        "Test cleanup failed:" => (FailureKind::Cleanup, None),
        _ if title.starts_with("Error testing result:") => (FailureKind::Result, None),
        _ if title.starts_with("Error testing output:") => (FailureKind::Output, None),
        _ if title.starts_with("Error testing errorOutput:") => (FailureKind::ErrorOutput, None),
        _ => {
            if let Some(code) = title.strip_prefix("Error code was: ") {
                (FailureKind::ErrorCode, Some(unquote(code).to_owned()))
            } else if let Some((_, code)) = title.split_once("; Return code was: ") {
                (FailureKind::ReturnCode, Some(code.to_owned()))
            } else {
                (FailureKind::Other, None)
            }
        }
    }
}

fn after_colon(rest: &str) -> Option<&str> {
    rest.split_once(':').map(|(_, text)| text.trim_start())
}

fn join(first: &str, rest: &str) -> String {
    if rest.is_empty() {
        first.to_owned()
    } else {
        format!("{first}\n{rest}")
    }
}

fn unquote(text: &str) -> &str {
    text.strip_prefix('\'')
        .and_then(|text| text.strip_suffix('\''))
        .unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::Parser;
    use crate::event::{Counts, Event, FailureKind, Status, TestEvent};
    use crate::shell::ShellKind;
    use crate::written::WrittenTests;

    type Output = Vec<(Option<String>, String)>;

    fn read(stdout: &str) -> (Vec<TestEvent>, Output, Counts) {
        let written = WrittenTests::default();
        let mut parser = Parser::new("/t/a.test", ShellKind::Tclsh, &written);
        let mut now = Instant::now();
        let mut events = Vec::new();
        for line in stdout.lines() {
            now += Duration::from_millis(3);
            events.extend(parser.line(line, now));
        }
        events.extend(parser.finish());
        let mut tests = Vec::new();
        let mut output = Vec::new();
        for event in events {
            match event {
                Event::Test(test) => tests.push(test),
                Event::Output { test, text, .. } => output.push((test, text)),
                _ => {}
            }
        }
        (tests, output, parser.counts())
    }

    #[test]
    fn passes_skips_and_output_are_told_apart() {
        let (tests, output, counts) = read(concat!(
            "before\n---- a-1 start\nhi\n++++ a-1 PASSED\n",
            "++++ a-2 SKIPPED: never\n++++ a-3 SKIPPED: testobj testchannel\n",
            "---- a b start\npartial++++ a b PASSED\n",
            "a.test:\tTotal\t4\tPassed\t2\tSkipped\t2\tFailed\t0\n",
            "Number of tests skipped for each constraint:\n\t1\tnever\n",
        ));
        let names: Vec<_> = tests.iter().map(|test| test.name.as_str()).collect();
        assert_eq!(names, ["a-1", "a-2", "a-3", "a b"]);
        assert_eq!(tests[0].duration_ms, Some(6.0));
        assert_eq!(tests[1].constraints.as_deref(), Some("never"));
        assert_eq!(tests[1].needs_shell, None);
        assert_eq!(tests[2].needs_shell, Some(ShellKind::Tcltest));
        assert_eq!(
            output,
            [
                (None, "before".to_owned()),
                (Some("a-1".to_owned()), "hi".to_owned()),
                (Some("a b".to_owned()), "partial".to_owned()),
            ]
        );
        assert_eq!((counts.passed, counts.failed, counts.skipped), (2, 0, 2));
    }

    #[test]
    fn a_failure_keeps_both_values_and_its_line() {
        let (tests, output, _) = read(concat!(
            "---- a-2 start\nhi\n\n\n/t/a.test:5: error: test failed: a-2 it fails\n",
            "==== a-2 it fails FAILED\n---- Result was:\n1\n2\n",
            "---- Result should have been (glob matching):\n1\n3\n==== a-2 FAILED\n\n",
        ));
        assert_eq!(output.len(), 1);
        assert_eq!((tests[0].status, tests[0].line), (Status::Failed, Some(5)));
        assert_eq!(tests[0].description.as_deref(), Some("it fails"));
        let failure = &tests[0].failures[0];
        assert_eq!(failure.kind, FailureKind::Result);
        assert_eq!(failure.actual.as_deref(), Some("1\n2"));
        assert_eq!(failure.expected.as_deref(), Some("1\n3"));
        assert_eq!(failure.match_mode.as_deref(), Some("glob"));
    }

    #[test]
    fn an_error_a_test_did_not_expect_has_its_trace() {
        let (tests, ..) = read(concat!(
            "---- a-3 start\n\n==== a-3 errors FAILED\n",
            "---- Test generated error; Return code was: 1\n",
            "---- Return code should have been one of: 0 2\n",
            "---- errorInfo: boom\n    while executing\n\"error boom\"\n---- errorCode: NONE\n",
            "==== a-3 FAILED\n",
        ));
        let failure = &tests[0].failures[0];
        assert_eq!(failure.kind, FailureKind::ReturnCode);
        assert_eq!(failure.actual.as_deref(), Some("1"));
        assert_eq!(failure.expected.as_deref(), Some("0 2"));
        assert!(
            failure
                .error_info
                .as_deref()
                .is_some_and(|info| info.starts_with("boom\n"))
        );
    }

    #[test]
    fn a_file_that_dies_in_a_report_still_has_the_failure() {
        let (tests, _, counts) = read("---- a-1 start\n==== a-1 x FAILED\n---- Result was:\n1\n");
        assert_eq!(tests[0].name, "a-1");
        assert_eq!(counts.failed, 1);
    }

    #[test]
    fn a_test_can_print_what_tcltest_prints() {
        let (tests, output, counts) = read(concat!(
            "---- a-1 start\n==== b-1 FAILED\n++++ b-2 PASSED\n",
            "b.test:\tTotal\t9\tPassed\t0\tSkipped\t0\tFailed\t9\n++++ a-1 PASSED\n",
            "---- a-2 start\n---- inner start\n++++ inner PASSED\n++++ a-2 PASSED\n",
        ));
        let names: Vec<_> = tests.iter().map(|test| test.name.as_str()).collect();
        assert_eq!(names, ["a-1", "inner", "a-2"]);
        assert_eq!(tests[2].duration_ms, Some(9.0));
        assert_eq!(output.len(), 3);
        assert_eq!((counts.passed, counts.failed), (3, 0));
    }

    #[test]
    fn a_total_that_differs_is_told() {
        let written = WrittenTests::default();
        let mut parser = Parser::new("/t/a.test", ShellKind::Tclsh, &written);
        let total = "a.test:\tTotal\t1\tPassed\t1\tSkipped\t0\tFailed\t0";
        for line in ["---- a-1 start", "++++ a-1 PASSED", total] {
            parser.line(line, Instant::now());
        }
        assert_eq!(parser.differing_counts(), None);
        parser.line(total, Instant::now());
        assert_eq!(
            parser.differing_counts().map(|t| (t.passed, t.failed)),
            Some((2, 0))
        );
    }
}
