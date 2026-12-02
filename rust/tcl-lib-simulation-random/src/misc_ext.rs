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

const GROUPS: &[(&str, &[Row])] = &[("simulation::random", SIMULATION__RANDOM_CMDS)];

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

/// The `simulation::random` package.

const SIMULATION__RANDOM_CMDS: &[Row] = &[
    (
        "simulation::random::prng_Bernoulli",
        Arity::exact(1),
        &["simulation::random::prng_Bernoulli p"],
        "Create a command (PRNG) that generates numbers with a Bernoulli distribution: the value is either 1 or 0, with a ",
    ),
    (
        "simulation::random::prng_Discrete",
        Arity::exact(1),
        &["simulation::random::prng_Discrete n"],
        "Create a command (PRNG) that generates numbers 0 to n-1 with equal probability.",
    ),
    (
        "simulation::random::prng_Poisson",
        Arity::exact(1),
        &["simulation::random::prng_Poisson lambda"],
        "Create a command (PRNG) that generates numbers according to the Poisson distribution.",
    ),
    (
        "simulation::random::prng_Uniform",
        Arity::exact(2),
        &["simulation::random::prng_Uniform min max"],
        "Create a command (PRNG) that generates uniformly distributed numbers between min and max.",
    ),
    (
        "simulation::random::prng_Triangular",
        Arity::exact(2),
        &["simulation::random::prng_Triangular min max"],
        "Create a command (PRNG) that generates triangularly distributed numbers between min and max.",
    ),
    (
        "simulation::random::prng_SymmTriangular",
        Arity::exact(2),
        &["simulation::random::prng_SymmTriangular min max"],
        "Create a command (PRNG) that generates numbers distributed according to a symmetric triangle around the mean of m",
    ),
    (
        "simulation::random::prng_Exponential",
        Arity::exact(2),
        &["simulation::random::prng_Exponential min mean"],
        "Create a command (PRNG) that generates exponentially distributed numbers with a given minimum value and a given m",
    ),
    (
        "simulation::random::prng_Normal",
        Arity::exact(2),
        &["simulation::random::prng_Normal mean stdev"],
        "Create a command (PRNG) that generates normally distributed numbers with a given mean value and a given standard ",
    ),
    (
        "simulation::random::prng_Pareto",
        Arity::exact(2),
        &["simulation::random::prng_Pareto min steep"],
        "Create a command (PRNG) that generates numbers distributed according to Pareto with a given minimum value and a g",
    ),
    (
        "simulation::random::prng_Gumbel",
        Arity::exact(2),
        &["simulation::random::prng_Gumbel min f"],
        "Create a command (PRNG) that generates numbers distributed according to Gumbel with a given minimum value and a g",
    ),
    (
        "simulation::random::prng_chiSquared",
        Arity::exact(1),
        &["simulation::random::prng_chiSquared df"],
        "Create a command (PRNG) that generates numbers distributed according to the chi-squared distribution with df degr",
    ),
    (
        "simulation::random::prng_Disk",
        Arity::exact(1),
        &["simulation::random::prng_Disk rad"],
        "Create a command (PRNG) that generates (x,y)-coordinates for points uniformly spread over a disk of given radius.",
    ),
    (
        "simulation::random::prng_Sphere",
        Arity::exact(1),
        &["simulation::random::prng_Sphere rad"],
        "Create a command (PRNG) that generates (x,y,z)-coordinates for points uniformly spread over the surface of a sphe",
    ),
    (
        "simulation::random::prng_Ball",
        Arity::exact(1),
        &["simulation::random::prng_Ball rad"],
        "Create a command (PRNG) that generates (x,y,z)-coordinates for points uniformly spread within a ball of given rad",
    ),
    (
        "simulation::random::prng_Rectangle",
        Arity::exact(2),
        &["simulation::random::prng_Rectangle length width"],
        "Create a command (PRNG) that generates (x,y)-coordinates for points uniformly spread over a rectangle.",
    ),
    (
        "simulation::random::prng_Block",
        Arity::exact(3),
        &["simulation::random::prng_Block length width depth"],
        "Create a command (PRNG) that generates (x,y,z)-coordinates for points uniformly spread over a block Length of the",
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
