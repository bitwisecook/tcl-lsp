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

//! Scripts read, compiled and reported as each `tclsh` does (#2474).
//!
//! The vectors are tclvm's (`rust/tcl-vm/tests/data/tclsh_parity`): each
//! script runs as the script file `tclsh` is given
//! (`Interp::eval_script_file_completion`, its uncaught error reported by its
//! `errorInfo`) and on its stdin (`Interp::eval_compiled_completion`, a failed one
//! reported by its result after the output, as `tclsh` writes it to
//! stderr), and the output is compared with what tclsh 8.4.20, 8.5.19,
//! 8.6.18, 9.0.4 and 9.1.0 print for it (`<name>.expect`, which tclvm's
//! test compares with each `tclsh` live). The scripts need `expr` and the
//! control commands, so the suite needs the numeric tower.
#![cfg(have_tommath)]

use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::RwLock;

use tcl_dialect::TclVersion;
use tcl_host_native::NativeHost;
use tcl_platform::{Capabilities, Clock, Env, Filesystem, Host, Process, StdIo};
use tcl_runtime::interp::Interp;
use tcl_runtime::CompletionCode;

/// The native host, its stdout captured.
struct CaptureHost {
    native: NativeHost,
    stdout: RefCell<Vec<u8>>,
}

impl StdIo for CaptureHost {
    fn write_stdout(&self, bytes: &[u8]) {
        self.stdout.borrow_mut().extend_from_slice(bytes);
    }

    fn write_stderr(&self, _bytes: &[u8]) {}
}

impl Host for CaptureHost {
    fn capabilities(&self) -> Capabilities {
        self.native.capabilities()
    }

    fn clock(&self) -> &dyn Clock {
        self.native.clock()
    }

    fn stdio(&self) -> &dyn StdIo {
        self
    }

    fn env(&self) -> &dyn Env {
        self.native.env()
    }

    /// The vectors are UTF-8, whatever locale the test runs in.
    fn system_encoding(&self) -> tcl_platform::SystemEncoding {
        tcl_platform::SystemEncoding::Utf8
    }

    fn numeric_environment(&self) -> Option<&dyn tcl_platform::NumericEnvironment> {
        self.native.numeric_environment()
    }

    fn native_list_sorting_environment(
        &self,
    ) -> Option<&dyn tcl_platform::NativeListSortingEnvironment> {
        self.native.native_list_sorting_environment()
    }

    fn filesystem(&self) -> Option<&dyn Filesystem> {
        self.native.filesystem()
    }

    fn process(&self) -> Option<&dyn Process> {
        self.native.process()
    }
}

/// The stack of a worker thread, which recursive vectors need.
const WORKER_STACK: usize = 32 << 20;

const RELEASES: [TclVersion; 5] = [
    TclVersion::V8_4,
    TclVersion::V8_5,
    TclVersion::V8_6,
    TclVersion::V9_0,
    TclVersion::V9_1,
];

#[derive(Clone, Copy, Debug)]
enum Entry {
    File,
    Stdin,
}

impl Entry {
    const fn name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Stdin => "stdin",
        }
    }
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rust/tcl-vm/tests/data/tclsh_parity")
}

/// The section of `<name>.expect` for `release` and `entry`.
fn expected(name: &str, release: TclVersion, entry: Entry) -> String {
    let text = std::fs::read_to_string(data_dir().join(format!("{name}.expect")))
        .expect("expectation file");
    let header = format!("==== {} {} ====\n", release.version_string(), entry.name());
    let start = text.find(&header).expect("section") + header.len();
    // An empty section is followed at once by the next header.
    let end = text[start - 1..]
        .find("\n==== ")
        .map_or(text.len(), |at| start + at);
    text[start..end].to_owned()
}

/// Every script in the data directory.
fn vectors() -> Vec<(String, String)> {
    let mut names: Vec<String> = std::fs::read_dir(data_dir())
        .expect("data directory")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".tcl").map(str::to_owned)
        })
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let script =
                std::fs::read_to_string(data_dir().join(format!("{name}.tcl"))).expect("script");
            (name, script)
        })
        .collect()
}

/// The `-errorinfo` of a completion's options.
fn error_info(options: &[u8]) -> String {
    let options = String::from_utf8_lossy(options);
    let pairs = tcl_syntax::list::split_list(&options).expect("options list");
    pairs
        .chunks(2)
        .find(|pair| pair[0] == "-errorinfo")
        .map(|pair| pair[1].to_string())
        .unwrap_or_default()
}

/// What the runtime prints for `script` handed over as `entry`.
fn runtime_output(script: &str, release: TclVersion, entry: Entry) -> String {
    let host = Rc::new(CaptureHost {
        native: NativeHost::new(),
        stdout: RefCell::new(Vec::new()),
    });
    let profile =
        tcl_registry::model::resolve_environment(release.dialect_profile_name()).unit_profile();
    let mut interp = Interp::with_native_core(
        host.clone(),
        profile,
        tcl_registry::special_vars::NativeBootstrapInputs::default(),
    )
    .expect("native core");
    let tail = match entry {
        Entry::File => match interp.eval_script_file_completion(script.as_bytes(), b"parity.tcl") {
            Ok(completion)
                if completion.code == CompletionCode::Ok || interp.take_exit().is_some() =>
            {
                String::new()
            }
            Ok(completion) => format!("{}\n", error_info(&completion.options)),
            Err(refusal) => format!("--- host refusal\n{refusal:?}\n"),
        },
        Entry::Stdin => {
            let mut reported = String::new();
            let ran = interp.eval_stdin(script.as_bytes(), |_, message| {
                reported.push_str(&String::from_utf8_lossy(message));
                reported.push('\n');
            });
            if let Err(refusal) = ran {
                writeln!(reported, "--- host refusal\n{refusal:?}").expect("write to a string");
            }
            if reported.is_empty() {
                reported
            } else {
                format!("--- stderr\n{reported}")
            }
        }
    };
    drop(interp);
    let stdout = host.stdout.borrow().clone();
    format!("{}{tail}", String::from_utf8(stdout).expect("utf-8"))
}

/// Every vector, release and entry is compared, on every processor; the
/// failure lists each mismatch. `runtime.skip` lists what the runtime does not
/// answer as C does: a vector by name, or by name, release and entry when only
/// that run differs.
/// Held by each running script. One that changes the working directory, which
/// the whole process shares, runs alone.
static WORKING_DIRECTORY: RwLock<()> = RwLock::new(());

fn in_working_directory<T>(script: &str, run: impl FnOnce() -> T) -> T {
    if script
        .lines()
        .any(|line| line.trim_start().starts_with("cd "))
    {
        let _alone = WORKING_DIRECTORY.write().expect("working directory");
        run()
    } else {
        let _shared = WORKING_DIRECTORY.read().expect("working directory");
        run()
    }
}

#[test]
fn the_runtime_reads_each_script_as_each_tclsh_does() {
    let skip = std::fs::read_to_string(data_dir().join("runtime.skip")).expect("skip list");
    let vectors = vectors();
    let next = AtomicUsize::new(0);
    let compare = || {
        let mut found = Vec::new();
        while let Some((name, script)) = vectors.get(next.fetch_add(1, Ordering::Relaxed)) {
            for release in RELEASES {
                for entry in [Entry::File, Entry::Stdin] {
                    let run = format!("{name} {} {}", release.version_string(), entry.name());
                    if skip.lines().any(|line| line == name || line == run) {
                        continue;
                    }
                    // A thread of its own per script, as a script may set
                    // `tcl_precision`, which C keeps per thread.
                    let actual = in_working_directory(script, || {
                        std::thread::scope(|scope| {
                            std::thread::Builder::new()
                                .stack_size(WORKER_STACK)
                                .spawn_scoped(scope, || runtime_output(script, release, entry))
                                .expect("script thread")
                                .join()
                                .unwrap_or_else(|_| "panicked\n".to_owned())
                        })
                    });
                    let expected = expected(name, release, entry);
                    if actual != expected {
                        eprintln!(
                            "MISMATCH {run}\n--- expected\n{expected}--- actual\n{actual}--- end"
                        );
                        found.push(run);
                    }
                }
            }
        }
        found
    };
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let found: Vec<String> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..workers)
            .map(|_| {
                std::thread::Builder::new()
                    .stack_size(WORKER_STACK)
                    .spawn_scoped(scope, compare)
                    .expect("worker")
            })
            .collect();
        running
            .into_iter()
            .flat_map(|worker| worker.join().expect("comparison"))
            .collect()
    });
    assert!(found.is_empty(), "mismatches: {found:#?}");
}

#[test]
fn procedure_variadic_usage_matches_each_tclsh() {
    for release in RELEASES {
        let observed = expected("proc_wrong_args", release, Entry::File);
        let message = observed
            .lines()
            .find(|line| line.contains("\"top "))
            .and_then(|line| line.strip_prefix("1 <"))
            .and_then(|line| line.strip_suffix('>'))
            .expect("top's measured wrong-argument result");
        let mut interp = Interp::new();
        interp.set_runtime_version(release);
        let completion = interp
            .eval_compiled_completion(b"proc top {x {y 1} args} {}; top")
            .expect("procedure wrong-argument completion");
        assert_eq!(completion.code, CompletionCode::Error, "{release:?}");
        assert_eq!(completion.result, message.as_bytes(), "{release:?}");
    }
}
