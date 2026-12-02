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

/// The `profiler` package.

const PROFILER_CMDS: &[Row] = &[
    (
        "profiler::init",
        Arity::exact(0),
        &["profiler::init"],
        "Initiate profiling.",
    ),
    (
        "profiler::dump",
        Arity::exact(1),
        &["profiler::dump pattern"],
        "Dump profiling information for the all functions matching pattern.",
    ),
    (
        "profiler::print",
        Arity::at_least(0),
        &["profiler::print"],
        "Print profiling information for all functions matching pattern.",
    ),
    (
        "profiler::reset",
        Arity::at_least(0),
        &["profiler::reset"],
        "Reset profiling information for all functions matching pattern.",
    ),
    (
        "profiler::suspend",
        Arity::at_least(0),
        &["profiler::suspend"],
        "Suspend profiling for all functions matching pattern.",
    ),
    (
        "profiler::resume",
        Arity::at_least(0),
        &["profiler::resume"],
        "Resume profiling for all functions matching pattern.",
    ),
    (
        "profiler::sortFunctions",
        Arity::exact(1),
        &["profiler::sortFunctions key"],
        "Return a list of functions sorted by a particular profiling statistic.",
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
    specs.extend(rows("profiler", PROFILER_CMDS));
    specs
}
