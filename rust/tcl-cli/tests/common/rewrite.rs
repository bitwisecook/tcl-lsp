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

//! `tcl opt` rewrite readers, for the `value_transfers_cli_*` binaries that
//! check rewrites.

use crate::common::run_tcl;
use crate::reports::run_tclsh;

/// `tcl opt --profile full` over `source` under `series`' dialect: the
/// rewritten program, with the report the verb appends as comments.
pub fn opt_under(source: &str, series: &str) -> String {
    opt_under_profile(source, series, "full")
}

/// [`opt_under`] under the named `--profile`.
pub fn opt_under_profile(source: &str, series: &str, profile: &str) -> String {
    run_tcl(&[
        "opt",
        "--source",
        source,
        "--profile",
        profile,
        "--dialect",
        &format!("tcl{series}"),
    ])
}

/// `opt`'s program without its trailing report.
pub fn statements_of(optimised: &str) -> String {
    optimised
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `source` and its `opt` rewrite under `tclsh`: both exit alike and print
/// alike — a fold never turns the program's error into a value.
pub fn rewrite_behaves_alike(source: &str, series: &str, tclsh: &str) -> String {
    rewrite_behaves_alike_under(source, series, tclsh, "full")
}

/// [`rewrite_behaves_alike`] under the named `--profile`.
pub fn rewrite_behaves_alike_under(
    source: &str,
    series: &str,
    tclsh: &str,
    profile: &str,
) -> String {
    let optimised = statements_of(&opt_under_profile(source, series, profile));
    assert_eq!(
        run_tclsh(tclsh, source),
        run_tclsh(tclsh, &optimised),
        "tclsh{series}:\n{source}\n---\n{optimised}"
    );
    optimised
}
