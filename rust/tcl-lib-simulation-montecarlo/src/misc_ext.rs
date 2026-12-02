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

const GROUPS: &[(&str, &[Row])] = &[("simulation::montecarlo", SIMULATION__MONTECARLO_CMDS)];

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

/// The `simulation::montecarlo` package.

const SIMULATION__MONTECARLO_CMDS: &[Row] = &[
    (
        "simulation::montecarlo::getOption",
        Arity::exact(1),
        &["simulation::montecarlo::getOption keyword"],
        "Get the value of an option given as part of the singleExperiment command.",
    ),
    (
        "simulation::montecarlo::hasOption",
        Arity::exact(1),
        &["simulation::montecarlo::hasOption keyword"],
        "Returns 1 if the option is available, 0 if not.",
    ),
    (
        "simulation::montecarlo::setOption",
        Arity::exact(2),
        &["simulation::montecarlo::setOption keyword value"],
        "Set the value of the given option.",
    ),
    (
        "simulation::montecarlo::setTrialResult",
        Arity::exact(1),
        &["simulation::montecarlo::setTrialResult values"],
        "Store the results of the trial for later analysis List of values to be stored.",
    ),
    (
        "simulation::montecarlo::setExpResult",
        Arity::exact(1),
        &["simulation::montecarlo::setExpResult values"],
        "Set the results of the entire experiment (typically used in the final phase).",
    ),
    (
        "simulation::montecarlo::getTrialResults",
        Arity::exact(0),
        &["simulation::montecarlo::getTrialResults"],
        "Get the results of all individual trials for analysis (typically used in the final phase or after completion of t",
    ),
    (
        "simulation::montecarlo::getExpResult",
        Arity::exact(0),
        &["simulation::montecarlo::getExpResult"],
        "Get the results of the entire experiment (typically used in the final phase or even after completion of the singl",
    ),
    (
        "simulation::montecarlo::transposeData",
        Arity::exact(1),
        &["simulation::montecarlo::transposeData values"],
        "Interchange columns and rows of a list of lists and return the result.",
    ),
    (
        "simulation::montecarlo::integral2D",
        Arity::at_least(1),
        &["simulation::montecarlo::integral2D ..."],
        "Integrate a function over a two-dimensional region using a Monte Carlo approach.",
    ),
    (
        "simulation::montecarlo::singleExperiment",
        Arity::at_least(1),
        &["simulation::montecarlo::singleExperiment args"],
        "Iterate code over a number of trials and store the results.",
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
