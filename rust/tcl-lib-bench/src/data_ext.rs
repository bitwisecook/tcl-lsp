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

use tcl_registry::prelude::*;

/// The `bench` package.

const BENCH_CMDS: &[Row] = &[
    (
        "bench::locate",
        Arity::exact(2),
        &["bench::locate pattern paths"],
        "This command locates Tcl interpreters and returns a list containing their paths.",
    ),
    (
        "bench::run",
        Arity::at_least(2),
        &["bench::run interp_list file..."],
        "This command executes the benchmarks declared in the set of files, once per Tcl interpreter specified via the.",
    ),
    (
        "bench::versions",
        Arity::exact(1),
        &["bench::versions interp_list"],
        "This command takes a list of Tcl interpreters, identified by their path, and returns a dictionary mapping from.",
    ),
    (
        "bench::del",
        Arity::exact(2),
        &["bench::del bench_result column"],
        "This command removes a column, i.e.",
    ),
    (
        "bench::edit",
        Arity::exact(3),
        &["bench::edit bench_result column newvalue"],
        "This command renames a column in the specified benchmark result and returns the modified result.",
    ),
    (
        "bench::merge",
        Arity::at_least(1),
        &["bench::merge bench_result..."],
        "This commands takes one or more benchmark results, merges them into one big result, and returns that as its result.",
    ),
    (
        "bench::norm",
        Arity::exact(2),
        &["bench::norm bench_result column"],
        "This command normalizes the timing results in the specified benchmark result and returns the modified result.",
    ),
    (
        "bench::out::raw",
        Arity::exact(1),
        &["bench::out::raw bench_result"],
        "This command formats the specified benchmark result for output to a file, socket, etc.",
    ),
];

/// Build command specs for a flat package from its table.

fn rows(pkg: &'static str, table: &'static [Row]) -> Vec<CommandSpec> {
    table
        .iter()
        .map(|&(name, arity, synopsis, summary)| CommandSpec {
            name,
            arity,
            hover: Some(HoverSnippet::brief(summary, synopsis, "tcllib package")),
            tcllib_package: Some(pkg),
            required_package: Some(pkg),
            ..CommandSpec::DEFAULT
        })
        .collect()
}

/// A row in a flat package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows("bench", BENCH_CMDS));
    specs
}
