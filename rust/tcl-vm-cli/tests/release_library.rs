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

//! Each release initialises from its own library: `TCL_LIBRARY` when it is
//! that release's, the release's pinned library when it is unset or another
//! release's. Either way `clock format`, `scan` and `add` answer as tclsh does.

use std::path::{Path, PathBuf};
use std::process::Command;

use tcl_dialect::TclVersion;

const SCRIPT: &str = "\
puts a; puts [catch {clock format 0 -gmt 1} m]<$m>; puts b
puts [clock format 0 -gmt 1]
puts [clock format 1700000000 -format {%Y-%m-%d %H:%M:%S %Z %j %a %b} -gmt 1]
puts [clock format 86400 -format {%Y-%m-%d %H:%M %Z} -timezone :America/New_York]
puts [clock format 1234567890 -format {%A %d %B %Y %I:%M %p} -timezone :Europe/London]
puts [clock scan {2024-03-01 12:00:00} -format {%Y-%m-%d %H:%M:%S} -gmt 1]
puts [clock scan {01/03/2024 07:30} -format {%d/%m/%Y %H:%M} -timezone :Europe/Paris]
puts [clock scan 12:30 -format %H:%M -base 86400 -gmt 1]
puts [clock add 0 1 month 3 days -gmt 1]
puts [clock add 1700000000 -2 weeks -timezone :Asia/Tokyo]
puts [clock add 951782400 1 year -gmt 1]
puts [clock add 86400 36 hours 15 minutes 10 seconds -gmt 1]
puts [catch {clock format 0 -gmt 1 -timezone :UTC} m]<$m>
puts [catch {clock add 0 1 fortnight} m]<$m>
puts [clock format 0]
";

/// Measured on tclsh 8.6.18, 9.0.4 and 9.1.0 with `TZ=UTC`.
fn expected(version: TclVersion) -> String {
    let unit = if version == TclVersion::V8_6 {
        "unknown unit \"fortnight\", must be  years, months, weeks, days, hours, minutes or seconds"
    } else {
        "bad unit \"fortnight\": must be years, months, week, weeks, days, weekdays, hours, minutes, or seconds"
    };
    format!(
        "a\n0<Thu Jan 01 00:00:00 GMT 1970>\nb\n\
         Thu Jan 01 00:00:00 GMT 1970\n\
         2023-11-14 22:13:20 GMT 318 Tue Nov\n\
         1970-01-01 19:00 EST\n\
         Friday 13 February 2009 11:31 PM\n\
         1709294400\n1709274600\n131400\n\
         2937600\n1698790400\n983318400\n216910\n\
         1<cannot use -gmt and -timezone in same call>\n\
         1<{unit}>\n\
         Thu Jan 01 00:00:00 UTC 1970\n"
    )
}

const RELEASES: [TclVersion; 3] = [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1];

fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tclvm-release-library-{}-{test}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("creates the scratch directory");
    dir
}

/// A release's pinned library as vendored in the tree.
fn vendored(version: TclVersion) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tcl-platform/vendor/tcl_library")
        .join(format!("tcl{}", version.patchlevel()))
}

struct Run {
    stdout: String,
    stderr: String,
    status: i32,
}

fn tclvm(version: TclVersion, library: Option<&Path>, cache: &Path, script: &str) -> Run {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tclvm"));
    command
        .env_remove("TCL_LIBRARY")
        .env("XDG_CACHE_HOME", cache)
        .env("TZ", "UTC")
        .env("LC_ALL", "C.UTF-8")
        .args(["--tcl-version", version.version_string(), "-c", script]);
    if let Some(library) = library {
        command.env("TCL_LIBRARY", library);
    }
    let output = command.output().expect("run tclvm");
    Run {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        status: output.status.code().unwrap_or(-1),
    }
}

#[test]
fn clock_answers_as_tclsh_with_no_library_set() {
    let cache = scratch("unset");
    for version in RELEASES {
        let run = tclvm(version, None, &cache, SCRIPT);
        let release = version.version_string();
        assert_eq!(
            (run.stdout.as_str(), run.stderr.as_str(), run.status),
            (expected(version).as_str(), "", 0),
            "tclvm {release}"
        );
        if let Some(oracle) = tcl_test_support::witness_tclsh(version) {
            let output = Command::new(&oracle.path)
                .arg("-")
                .env("TZ", "UTC")
                .env("LC_ALL", "C.UTF-8")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .and_then(|mut child| {
                    use std::io::Write as _;
                    child
                        .stdin
                        .take()
                        .expect("stdin")
                        .write_all(SCRIPT.as_bytes())?;
                    child.wait_with_output()
                })
                .expect("run tclsh");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                expected(version),
                "tclsh{release}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn another_releases_library_gives_way_to_the_pinned_one() {
    let cache = scratch("other");
    for version in RELEASES {
        for other in TclVersion::ALL
            .into_iter()
            .filter(|other| *other != version)
        {
            let run = tclvm(version, Some(&vendored(other)), &cache, SCRIPT);
            let context = format!(
                "tclvm {} with Tcl {}'s library",
                version.version_string(),
                other.version_string()
            );
            assert_eq!(run.stdout, expected(version), "{context}");
            assert_eq!(
                run.stderr,
                format!(
                    "tclvm: TCL_LIBRARY is Tcl {}'s library; Tcl {} uses its own\n",
                    if other == TclVersion::V8_4 {
                        "8.4"
                    } else {
                        other.patchlevel()
                    },
                    version.patchlevel()
                ),
                "{context}"
            );
            assert_eq!(run.status, 0, "{context}");
        }
    }
    let _ = std::fs::remove_dir_all(&cache);
}

/// The pinned library is written once per revision, under the cache, and is
/// the library the interpreter reports.
#[test]
fn the_pinned_library_is_the_releases_own() {
    let cache = scratch("pinned");
    let probe = "puts [info library]; puts [package present Tcl]; puts [llength [info procs ::tcl::clock::*]]";
    for version in RELEASES {
        let library = tcl_platform::bootstrap::library::for_release(version.version_string())
            .expect("a pinned library");
        let directory = cache
            .join("tcl-lsp/tcl-library")
            .join(library.revision())
            .join(format!("lib/tcl{}", version.version_string()));
        for _ in 0..2 {
            let run = tclvm(version, None, &cache, probe);
            assert_eq!(
                (run.stdout, run.stderr, run.status),
                (
                    format!(
                        "{}\n{}\n{}\n",
                        directory.display(),
                        version.patchlevel(),
                        // 8.6's init.tcl leaves autoloading stubs for the library clock.
                        if version.version_string() == "8.6" {
                            3
                        } else {
                            0
                        }
                    ),
                    String::new(),
                    0
                ),
                "tclvm {}",
                version.version_string()
            );
        }
        assert!(directory.join("init.tcl").is_file());
    }
    let _ = std::fs::remove_dir_all(&cache);
}

/// `TCL_LIBRARY` naming the selected release is the one initialised, with
/// the release's own `clock` setup in its `init.tcl`.
#[test]
fn the_releases_own_library_is_honoured() {
    let cache = scratch("own");
    for version in RELEASES {
        let library = vendored(version);
        let run = tclvm(
            version,
            Some(&library),
            &cache,
            &format!("puts [info library]\n{SCRIPT}"),
        );
        assert_eq!(
            (run.stdout, run.stderr, run.status),
            (
                format!("{}\n{}", library.display(), expected(version)),
                String::new(),
                0
            ),
            "tclvm {}",
            version.version_string()
        );
    }
    assert!(
        !cache.join("tcl-lsp").exists(),
        "an honoured library writes nothing"
    );
    let _ = std::fs::remove_dir_all(&cache);
}
