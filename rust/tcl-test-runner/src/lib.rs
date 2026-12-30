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

//! Runs tcltest files in a real Tcl shell and reports each test as it ends.
//!
//! [`run`] is the whole of `tcl test`; `tcl-lsp-server --tcltest` hands it the
//! same arguments, so an editor needs no second program. The JSON it writes is
//! described in `docs/references/tcl-test-json.md`.

#![forbid(unsafe_code)]

mod event;
mod options;
mod parse;
mod shell;

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use tcl_compiler::analyser::Analyser;
use tcl_lexer::LineIndex;

pub use options::{Options, USAGE};

use event::{Counts, Event, Stream, Writer};
use parse::Parser;
use shell::Shell;

/// Every test passed or was skipped.
pub const PASSED: u8 = 0;
/// A test failed, or a file stopped before its end.
pub const FAILED: u8 = 1;
/// Nothing could be run.
pub const NOT_RUN: u8 = 2;

/// Sourcing the file, rather than naming it to the shell, is what lets its
/// output reach us line by line: a shell buffers a pipe in blocks. An error is
/// shown as the shell would show it, without this script in the trace.
const DRIVER: &str = r#"
fconfigure stdout -buffering line
set argv0 [lindex $argv 0]
set argv [lrange $argv 1 end]
set argc [llength $argv]
if {[catch {source $argv0}] == 1} {
    regsub {\n    invoked from within\n"source \$argv0"$} $errorInfo {} errorInfo
    puts stderr $errorInfo
    exit 1
}
"#;

/// Run the files `options` names, writing the report to `out`, and return the
/// exit code. What could not be run at all is the error.
///
/// # Errors
///
/// When a path does not exist, no shell is found, or the shell has no tcltest.
pub fn run(options: &Options, out: &mut dyn Write) -> Result<u8, String> {
    let files = test_files(&options.paths)?;
    let shell = Shell::find(options)?;
    let driver = driver_file()?;
    let mut writer = Writer::new(out, options.json);
    writer.write(&Event::Start {
        version: 1,
        tclsh: shell.path.display().to_string(),
        shell: shell.kind,
        tcl: shell.tcl.clone(),
        tcltest: shell.tcltest.clone(),
    })?;
    let child = Arc::new(Mutex::new(None));
    if options.stop_on_eof {
        stop_on_eof(Arc::clone(&child));
    }
    let mut total = Counts::default();
    let mut clean = true;
    for path in &files {
        let run = FileRun {
            options,
            shell: &shell,
            driver: driver.path(),
            path,
            child: &child,
        };
        let (counts, whole) = run.report(&mut writer)?;
        clean &= whole && counts.failed == 0;
        total.add(counts);
    }
    writer.write(&Event::End { counts: total })?;
    Ok(if clean { PASSED } else { FAILED })
}

fn driver_file() -> Result<tempfile::NamedTempFile, String> {
    let write = || {
        let mut file = tempfile::Builder::new()
            .prefix("tcl-test-")
            .suffix(".tcl")
            .tempfile()?;
        file.write_all(DRIVER.as_bytes())?;
        file.flush()?;
        std::io::Result::Ok(file)
    };
    write().map_err(|error| format!("cannot write a temporary file: {error}"))
}

/// The files `paths` name, absolute. A directory stands for its own `*.test`
/// files, as it does for `runAllTests`.
fn test_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for path in paths {
        let shown = path.display();
        let path = std::path::absolute(path).map_err(|error| format!("{shown}: {error}"))?;
        if !path.is_dir() {
            if !path.is_file() {
                return Err(format!("no such file: {shown}"));
            }
            files.push(path);
            continue;
        }
        let mut found: Vec<PathBuf> = std::fs::read_dir(&path)
            .map_err(|error| format!("{shown}: {error}"))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|file| file.is_file() && file.extension().is_some_and(|ext| ext == "test"))
            .collect();
        if found.is_empty() {
            return Err(format!("no *.test files in {shown}"));
        }
        found.sort();
        files.append(&mut found);
    }
    Ok(files)
}

type Running = Arc<Mutex<Option<Child>>>;

/// End the shell and this process when standard input closes. A parent that is
/// killed cannot tell its children, but its pipes always close.
fn stop_on_eof(child: Running) {
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        if let Ok(mut running) = child.lock()
            && let Some(child) = running.as_mut()
        {
            let _ = child.kill();
        }
        std::process::exit(i32::from(NOT_RUN));
    });
}

struct Printed {
    stream: Stream,
    at: Instant,
    text: String,
}

/// Send each line of `pipe` on, whatever its encoding.
fn forward(pipe: impl Read + Send + 'static, stream: Stream, lines: mpsc::Sender<Printed>) {
    std::thread::spawn(move || {
        let mut pipe = BufReader::new(pipe);
        let mut line = Vec::new();
        while pipe.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
            let text = String::from_utf8_lossy(&line);
            let text = text.strip_suffix('\n').unwrap_or(&text);
            let text = text.strip_suffix('\r').unwrap_or(text).to_owned();
            if lines
                .send(Printed {
                    stream,
                    at: Instant::now(),
                    text,
                })
                .is_err()
            {
                return;
            }
            line.clear();
        }
    });
}

struct FileRun<'r> {
    options: &'r Options,
    shell: &'r Shell,
    driver: &'r Path,
    path: &'r Path,
    child: &'r Running,
}

impl FileRun<'_> {
    /// Run the file; the counts, and whether the shell reached its end.
    fn report(&self, writer: &mut Writer<'_>) -> Result<(Counts, bool), String> {
        let file = self.path.display().to_string();
        writer.write(&Event::File { file: file.clone() })?;
        let mut child = self
            .command()
            .spawn()
            .map_err(|error| format!("cannot run {}: {error}", self.shell.path.display()))?;
        let (sender, lines) = mpsc::channel();
        if let Some(pipe) = child.stdout.take() {
            forward(pipe, Stream::Stdout, sender.clone());
        }
        if let Some(pipe) = child.stderr.take() {
            forward(pipe, Stream::Stderr, sender);
        }
        if let Ok(mut running) = self.child.lock() {
            *running = Some(child);
        }
        let written = written_tests(self.path);
        let mut parser = Parser::new(&file, self.shell.kind, &written);
        let mut stderr = String::new();
        for Printed { stream, at, text } in lines {
            if stream == Stream::Stderr {
                stderr.push_str(&text);
                stderr.push('\n');
                writer.write(&parser.stderr_line(text))?;
                continue;
            }
            for event in parser.line(&text, at) {
                writer.write(&event)?;
            }
        }
        for event in parser.finish() {
            writer.write(&event)?;
        }
        let status = self.wait()?;
        let error = (!status.success()).then(|| match stderr.trim() {
            "" => format!("the shell ended with {status}"),
            text => text.to_owned(),
        });
        let counts = parser.counts();
        let whole = error.is_none();
        writer.write(&Event::FileEnd {
            file,
            counts,
            error,
        })?;
        Ok((counts, whole))
    }

    fn command(&self) -> Command {
        let options = self.options;
        let mut command = Command::new(&self.shell.path);
        command
            .arg(self.driver)
            .arg(self.path)
            .args(["-verbose", &verbose_words(&self.shell.tcltest)])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = &options.cwd {
            command.current_dir(dir);
        }
        let named = options.names.iter().map(|name| exact_pattern(name));
        for (option, patterns) in [
            (
                "-match",
                options.matching.iter().cloned().chain(named).collect(),
            ),
            ("-skip", options.skip.clone()),
        ] {
            let patterns: Vec<String> = patterns;
            if !patterns.is_empty() {
                let words: Vec<String> = patterns
                    .iter()
                    .map(|pattern| tcl_syntax::list::list_element(pattern))
                    .collect();
                command.args([option, &words.join(" ")]);
            }
        }
        command.args(&options.tcltest);
        command
    }

    /// Wait without holding the lock, so that a stop can still reach the shell.
    fn wait(&self) -> Result<std::process::ExitStatus, String> {
        loop {
            {
                let mut running = self.child.lock().map_err(|error| error.to_string())?;
                let child = running.as_mut().ok_or("the shell is gone")?;
                if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                    *running = None;
                    return Ok(status);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// The `-verbose` words the parser needs; `line` came with tcltest 2.3. `msec`
/// is no use: with it, a test whose `-setup` fails ends the whole file, in
/// every tcltest that has it.
fn verbose_words(tcltest: &str) -> String {
    let mut parts = tcltest.split('.').map(|part| part.parse().unwrap_or(0));
    let version: (u32, u32) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    let mut words = "pass skip start error".to_owned();
    if version >= (2, 3) {
        words.push_str(" line");
    }
    words
}

/// A `-match` pattern that only `name` matches.
fn exact_pattern(name: &str) -> String {
    let mut pattern = String::new();
    for ch in name.chars() {
        if matches!(ch, '*' | '?' | '[' | ']' | '\\') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern
}

/// Where a file writes a test, and what it says of it.
#[derive(Debug, Clone, Default)]
struct Written {
    line: u32,
    description: Option<String>,
}

/// The tests `path` writes with a constant name.
fn written_tests(path: &Path) -> HashMap<String, Written> {
    let Ok(bytes) = std::fs::read(path) else {
        return HashMap::new();
    };
    let source = String::from_utf8_lossy(&bytes);
    let index = LineIndex::new(&source);
    let mut tests = HashMap::new();
    for symbol in Analyser::new()
        .analyse(&source, tcl_dialect::model::DEFAULT_ENVIRONMENT_ID)
        .all_defined_symbols
    {
        if symbol.kind == tcl_registry::DefinedSymbolKind::Test {
            tests.entry(symbol.name).or_insert_with(|| Written {
                line: index.line_at(symbol.full_span.start()) + 1,
                description: symbol.detail,
            });
        }
    }
    tests
}

#[cfg(test)]
mod tests {
    use super::{exact_pattern, verbose_words};

    #[test]
    fn older_packages_are_not_asked_for_words_they_lack() {
        assert_eq!(verbose_words("2.2.11"), "pass skip start error");
        assert_eq!(verbose_words("2.3.8"), "pass skip start error line");
        assert_eq!(verbose_words("2.5.11"), "pass skip start error line");
    }

    #[test]
    fn an_exact_name_matches_only_itself() {
        assert_eq!(exact_pattern("a[1]*"), "a\\[1\\]\\*");
    }
}
