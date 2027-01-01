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

//! Whether `tcl diag` still reads the tests of the test files of Tcl and Tcllib.
//!
//! A file whose tests are taken for plain words has no reports, so it looks
//! clean. Each file therefore gets one more test with an error in its body, in
//! front of its last one, and that error has to be reported.
//! `unread_tests.tsv` lists the files where it is not.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::bytes::Regex;
use tcl_dialect::TclVersion;

use super::real_tcl::{ScratchDirectory, diag, in_parallel, rows};
use super::suite_reports::Suite;

const TABLE: &str = include_str!("../fixtures/tcltest/unread_tests.tsv");

/// `source` with the added test, and the line it is on. `None` for a file
/// that writes no test in the common form. An indented call can be the text of
/// a file that the test writes, so it's taken only when there is no other.
fn with_a_faulty_test(source: &[u8]) -> Option<(Vec<u8>, usize)> {
    static CALL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?m)^[ \t]*((?:(?:::)?tcltest::)?test)[ \t]+[^\s{}]+[ \t]+[{"]"#).unwrap()
    });
    let calls = || CALL.captures_iter(source);
    let call = calls()
        .filter(|call| call.get(0).map(|all| all.start()) == call.get(1).map(|head| head.start()))
        .last()
        .or_else(|| calls().last())?;
    let (before, after) = source.split_at(call.get(0)?.start());
    let line = before.split(|byte| *byte == b'\n').count();
    let added = [before, &call[1], b" zz-1 {zz} {set; llength} {}\n", after].concat();
    Some((added, line))
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.is_dir() {
            copy_tree(&from, &to);
        } else if from.is_file() {
            std::fs::copy(from, to).unwrap();
        }
    }
}

/// The files of `suite` where the added error is not reported.
fn unread(suite: &Suite) -> Vec<String> {
    let directory = ScratchDirectory::new();
    let root = directory.0.canonicalize().unwrap().join("suite");
    copy_tree(&suite.root, &root);
    in_parallel(&suite.files(), |file| {
        let source = std::fs::read(suite.root.join(file)).unwrap();
        let Some((source, line)) = with_a_faulty_test(&source) else {
            return Vec::new();
        };
        let path = root.join(file);
        std::fs::write(&path, source).unwrap();
        let read = diag(suite.version.version_string(), &[path])
            .iter()
            .any(|report| report.line == line && report.code == "E002");
        (!read).then(|| file.clone()).into_iter().collect()
    })
}

#[test]
#[ignore = "analyses the test files of five Tcl releases and Tcllib; run explicitly with --ignored"]
fn the_tests_of_every_file_are_read() {
    let releases = [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ];
    let mut differences = Vec::new();
    for suite in releases
        .into_iter()
        .map(Suite::tcl)
        .chain([Suite::tcllib()])
        .flatten()
    {
        let found: BTreeSet<String> = unread(&suite).into_iter().collect();
        let recorded: BTreeSet<String> = rows(TABLE)
            .filter(|row| row[0] == suite.name)
            .map(|row| row[1].to_owned())
            .collect();
        let name = &suite.name;
        differences.extend(
            found
                .difference(&recorded)
                .map(|file| format!("{name} {file}: its tests are no longer read")),
        );
        differences.extend(
            recorded
                .difference(&found)
                .map(|file| format!("{name} {file}: its tests are read now, so remove the row")),
        );
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
