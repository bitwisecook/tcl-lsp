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

//! What a run reported: whether `tclsh` succeeded and what it printed, and the
//! diagnostics of `tcl diag`.

use crate::common::{output_of, run_tclsh_file, tcl};
use std::path::Path;

/// Run `script` from a file under `tclsh`: whether it exited cleanly and
/// what it printed.
pub fn run_tclsh(tclsh: &str, script: &str) -> Option<(bool, String)> {
    let output = run_tclsh_file(Path::new(tclsh), script)?;
    Some((
        output.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    ))
}

/// `(line, column, code)` of every diagnostic `tcl diag` reports for
/// `source` under `dialect`, with `enable` turned on.
pub fn diagnostics_at(source: &str, dialect: &str, enable: &[&str]) -> Vec<(u64, u64, String)> {
    let mut args = vec!["diag", "--json", "--source", source, "--dialect", dialect];
    for code in enable {
        args.extend(["--enable", code]);
    }
    let output = output_of(tcl().args(&args));
    // `tcl diag` exits 1 when it reports a warning or an error, 0 otherwise.
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "tcl {args:?} exited {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("diag JSON");
    report
        .as_array()
        .expect("a report per input")
        .iter()
        .flat_map(|file| file["diagnostics"].as_array().expect("diagnostics").iter())
        .map(|diagnostic| {
            (
                diagnostic["line"].as_u64().expect("a line"),
                diagnostic["column"].as_u64().expect("a column"),
                diagnostic["code"].as_str().expect("a code").to_owned(),
            )
        })
        .collect()
}

pub fn assert_tclsh_output(tclsh: &str, program: &str, expected: &str, context: &str) {
    let output = run_tclsh_file(Path::new(tclsh), program).expect("run pinned Tcl");
    assert_eq!(output.exit_code, Some(0), "{context}: {program}");
    assert!(output.stderr.is_empty(), "{context}: {:?}", output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "{context}: {program}"
    );
}
