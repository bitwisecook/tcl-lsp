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

//! Tcl's own test files under `tclvm`, with the totals their release's
//! `tclsh` reports (#2188, #2189, #2998).

use std::path::Path;
use std::process::Command;

use tcl_dialect::TclVersion;
use tcl_test_support::locate_source_tree;

/// Run `suite` from `release`'s sources and return its closing totals line.
fn totals(release: TclVersion, name: &str, suite: &str) -> Option<String> {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tree = locate_source_tree(&repo_root, release, None).expect("source tree lookup");
    let Some(tree) = tree else {
        eprintln!("skipping {name}: no Tcl {name} source tree available");
        return None;
    };
    let dir = std::env::temp_dir().join(format!(
        "tclvm-upstream-{}-{name}-{suite}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("creates the scratch directory");
    let library = tree.library_dir();
    let output = Command::new(env!("CARGO_BIN_EXE_tclvm"))
        .current_dir(&dir)
        .env("TCL_LIBRARY", &library)
        .env("LC_ALL", "C.UTF-8")
        .args(["--tcl-version", name])
        .arg(library.join("../tests").join(suite))
        .output()
        .expect("run tclvm");
    let _ = std::fs::remove_dir_all(&dir);
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let line = text.lines().rfind(|line| line.contains("Total\t"));
    let line = line.unwrap_or_else(|| {
        panic!(
            "{name} {suite} did not finish:\n{text}{}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    Some(line.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn check(suite: &str, expected: &[(TclVersion, &str, &str)]) {
    for &(release, name, line) in expected {
        if let Some(found) = totals(release, name, suite) {
            assert_eq!(found, format!("{suite}: {line}"), "{name}");
        }
    }
}

use TclVersion::{V8_4, V8_5, V8_6, V9_0, V9_1};

#[test]
fn package_test_reports_what_tclsh_reports() {
    check(
        "package.test",
        &[
            (V8_4, "8.4", "Total 16 Passed 16 Skipped 0 Failed 0"),
            (V8_5, "8.5", "Total 16 Passed 16 Skipped 0 Failed 0"),
            (V8_6, "8.6", "Total 402 Passed 402 Skipped 0 Failed 0"),
            (V9_0, "9.0", "Total 403 Passed 395 Skipped 8 Failed 0"),
            (V9_1, "9.1", "Total 403 Passed 395 Skipped 8 Failed 0"),
        ],
    );
}

#[test]
fn init_test_reports_what_tclsh_reports() {
    check(
        "init.test",
        &[
            (V8_4, "8.4", "Total 8 Passed 8 Skipped 0 Failed 0"),
            (V8_5, "8.5", "Total 33 Passed 33 Skipped 0 Failed 0"),
            (V8_6, "8.6", "Total 36 Passed 36 Skipped 0 Failed 0"),
            (V9_0, "9.0", "Total 36 Passed 36 Skipped 0 Failed 0"),
            (V9_1, "9.1", "Total 37 Passed 37 Skipped 0 Failed 0"),
        ],
    );
}

#[test]
fn string_test_reports_what_tclsh_reports() {
    check(
        "string.test",
        &[
            (V8_4, "8.4", "Total 408 Passed 406 Skipped 2 Failed 0"),
            (V8_5, "8.5", "Total 474 Passed 473 Skipped 1 Failed 0"),
            (V8_6, "8.6", "Total 634 Passed 624 Skipped 10 Failed 0"),
            (V9_0, "9.0", "Total 706 Passed 694 Skipped 12 Failed 0"),
            (V9_1, "9.1", "Total 705 Passed 693 Skipped 12 Failed 0"),
        ],
    );
}

/// 8.5.19's own `tclsh` fails three of these too.
#[test]
fn binary_test_reports_what_tclsh_reports() {
    check(
        "binary.test",
        &[
            (V8_4, "8.4", "Total 388 Passed 327 Skipped 61 Failed 0"),
            (V8_5, "8.5", "Total 593 Passed 514 Skipped 76 Failed 3"),
            (V8_6, "8.6", "Total 717 Passed 638 Skipped 79 Failed 0"),
            (V9_0, "9.0", "Total 753 Passed 661 Skipped 92 Failed 0"),
            (V9_1, "9.1", "Total 751 Passed 661 Skipped 90 Failed 0"),
        ],
    );
}
