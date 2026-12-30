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

//! `tcl diag` on tcltest code, held to what real Tcl does with it: small
//! programs for each rule of tcltest, and the test files of Tcl and Tcllib.
//! Both keep today's faults in a table that a fix has to shorten.

#[path = "../common/real_tcl.rs"]
mod real_tcl;
mod suite_reports;
mod unread_tests;

use std::path::Path;

use real_tcl::Programs;

fn programs() -> Programs {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tcltest/programs");
    let texts = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect();
    Programs {
        texts,
        outcomes: include_str!("../fixtures/tcltest/outcomes.tsv"),
        reports: include_str!("../fixtures/tcltest/reports.tsv"),
        arguments: &["-verbose", "ps"],
        ignored: &[],
    }
}

#[test]
fn every_program_has_one_outcome_per_release() {
    programs().check_tables(&["8.4", "8.5", "8.6", "9.0", "9.1"]);
}

#[test]
fn real_tcl_gives_the_recorded_outcomes() {
    programs().check_outcomes(&["8.4", "8.5", "8.6", "9.0", "9.1"]);
}

#[test]
fn the_reports_are_the_recorded_ones() {
    programs().check_reports(&["8.4", "8.6", "9.0"], 15);
}

#[test]
#[ignore = "analyses each program alone for each release; run explicitly with --ignored"]
fn each_program_alone_gets_the_recorded_reports() {
    programs().check_reports(&["8.4", "8.5", "8.6", "9.0", "9.1"], 1);
}
