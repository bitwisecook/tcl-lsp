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
//! A Tcl program beside the unset reads its run finds and those W210 reports.

use crate::common::{RELEASES, run_tcl, run_tclsh_file, tclshs_from};

/// A program, the variables it fails to read, and those W210 reports.
pub struct Case {
    pub script: &'static str,
    pub unset: &'static [&'static str],
    pub reported: &'static [&'static str],
}

/// A program W210 reads as Tcl does.
pub const fn right(script: &'static str, unset: &'static [&'static str]) -> Case {
    Case {
        script,
        unset,
        reported: unset,
    }
}

/// A failing read W210 leaves out: a limit of the analysis, by design.
pub const fn missed(script: &'static str, unset: &'static [&'static str]) -> Case {
    Case {
        script,
        unset,
        reported: &[],
    }
}

/// The variables named between `before` and `after` in `text`, once each.
fn names(text: &str, before: &str, after: char) -> Vec<String> {
    let mut found: Vec<String> = text
        .split(before)
        .skip(1)
        .filter_map(|rest| rest.split(after).next())
        .map(|name| name.trim_start_matches("::").to_owned())
        .collect();
    found.sort();
    found.dedup();
    found
}

pub fn check(cases: &[Case]) {
    check_from("8.4", cases);
}

/// [`check`], with Tcl's own verdict from release `first` on.
pub fn check_from(first: &str, cases: &[Case]) {
    check_reports(&RELEASES, cases);
    check_runs(first, cases);
}

pub fn check_reports(releases: &[&str], cases: &[Case]) {
    for release in releases {
        let dialect = format!("tcl{release}");
        let mut args = vec!["diag", "--json", "--fail-on", "none", "--enable", "W210"];
        args.extend(["--dialect", &dialect]);
        for case in cases {
            args.extend(["--source", case.script]);
        }
        let reports: Vec<serde_json::Value> =
            serde_json::from_str(&run_tcl(&args)).expect("diag JSON");
        assert_eq!(reports.len(), cases.len(), "{dialect}");
        for (case, report) in cases.iter().zip(&reports) {
            let messages: String = report["diagnostics"]
                .as_array()
                .expect("diagnostics")
                .iter()
                .filter(|diagnostic| diagnostic["code"] == "W210")
                .filter_map(|diagnostic| diagnostic["message"].as_str())
                .collect();
            let found = names(&messages, "Variable '", '\'');
            assert_eq!(found, case.reported, "{dialect}: {}", case.script);
        }
    }
}

pub fn check_runs(first: &str, cases: &[Case]) {
    for (series, tclsh) in tclshs_from(first) {
        for case in cases {
            let run =
                run_tclsh_file(std::path::Path::new(&tclsh), case.script).expect("run the control");
            let printed = [&run.stdout[..], &run.stderr[..]].concat();
            let failed = names(&String::from_utf8_lossy(&printed), "can't read \"", '"');
            assert_eq!(failed, case.unset, "tclsh{series}: {}", case.script);
        }
    }
}
