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

/// Output formatters, each provided by its own package.

const BENCH__OUT_CMDS: &[Row] = &[];

/// (package, command-table) pairs.

const GROUPS: &[(&str, &[Row])] = &[("simulation::annealing", SIMULATION__ANNEALING_CMDS)];

/// Normalisers, each provided by its own package.

const PAGE__UTIL__NORM_CMDS: &[Row] = &[];

/// Reflected channel support packages, each named after its command.

const TCL__CHAN_CMDS: &[Row] = &[];

/// Build command specs for a package from its table.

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

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

/// The `simulation::annealing` package.

const SIMULATION__ANNEALING_CMDS: &[Row] = &[
    (
        "simulation::annealing::getOption",
        Arity::exact(1),
        &["simulation::annealing::getOption keyword"],
        "Get the value of an option given as part of the findMinimum command.",
    ),
    (
        "simulation::annealing::hasOption",
        Arity::exact(1),
        &["simulation::annealing::hasOption keyword"],
        "Returns 1 if the option is available, 0 if not.",
    ),
    (
        "simulation::annealing::setOption",
        Arity::exact(2),
        &["simulation::annealing::setOption keyword value"],
        "Set the value of the given option.",
    ),
    (
        "simulation::annealing::findMinimum",
        Arity::at_least(1),
        &["simulation::annealing::findMinimum args"],
        "Find the minimum of a function using simulated annealing.",
    ),
    (
        "simulation::annealing::findCombinatorialMinimum",
        Arity::at_least(1),
        &["simulation::annealing::findCombinatorialMinimum args"],
        "Find the minimum of a function of discrete variables using simulated annealing.",
    ),
];

pub fn specs() -> Vec<CommandSpec> {
    let specs: Vec<CommandSpec> = GROUPS
        .iter()
        .flat_map(|&(pkg, table)| rows(pkg, table))
        .chain(
            [BENCH__OUT_CMDS, PAGE__UTIL__NORM_CMDS, TCL__CHAN_CMDS]
                .into_iter()
                .flat_map(|table| table.iter())
                .flat_map(|row| rows(row.0, std::slice::from_ref(row))),
        )
        // The `html` package uses the richer [`HtmlRow`] table (per-command
        // return type, purity, and introducing release) rather than the shared
        // 4-tuple [`Row`], so it is appended separately.
        .collect();

    specs
}
