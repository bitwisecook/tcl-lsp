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

/// (package, command-table) pairs.

const GROUPS: &[(&str, &[Row])] = &[("math::probopt", MATH__PROBOPT_CMDS)];

/// Command-prefix callback positions for the numerical packages.  The flat

/// [`Row`] tables above cannot carry a `command_prefixes` field, so these are

/// applied by name in [`specs`].  Index is relative to the args after the

/// command name (these are full command names, not sub-commands).

///

/// Ground truth: the `math::calculus`, `math::optimize`, and `math::probopt`

/// man pages, each of which pins the `func` argument's signature (a procedure

/// taking a fixed number of arguments) — so these are `Exactly(n)`, unlike the

/// variadic/ambiguous callbacks elsewhere that stay `Unknown`.

const PREFIX_OVERRIDES: &[(&str, &[(u8, AppendedArity)])] = &[
    ("math::probopt::pso", &[(0, AppendedArity::Exactly(1))]),
    ("math::probopt::sce", &[(0, AppendedArity::Exactly(1))]),
    ("math::probopt::diffev", &[(0, AppendedArity::Exactly(1))]),
    ("math::probopt::lipoMax", &[(0, AppendedArity::Exactly(1))]),
    (
        "math::probopt::adaLipoMax",
        &[(0, AppendedArity::Exactly(1))],
    ),
];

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

/// The `math::probopt` package.

const MATH__PROBOPT_CMDS: &[Row] = &[
    (
        "math::probopt::pso",
        Arity::at_least(3),
        &["math::probopt::pso function bounds args"],
        "The particle swarm optimisation algorithm uses the idea that the candidate optimum points should swarm around the",
    ),
    (
        "math::probopt::sce",
        Arity::at_least(3),
        &["math::probopt::sce function bounds args"],
        "The shuffled complex evolution algorithm is an extension of the Nelder-Mead algorithm that uses multiple complexe",
    ),
    (
        "math::probopt::diffev",
        Arity::at_least(3),
        &["math::probopt::diffev function bounds args"],
        "The differential evolution algorithm uses a number of initial points that are then updated using randomly selecte",
    ),
    (
        "math::probopt::lipoMax",
        Arity::at_least(3),
        &["math::probopt::lipoMax function bounds args"],
        "The Lipschitz optimisation algorithm uses the Lipschitz property of the given function to find a maximum in the g",
    ),
    (
        "math::probopt::adaLipoMax",
        Arity::at_least(3),
        &["math::probopt::adaLipoMax function bounds args"],
        "The adaptive Lipschitz optimisation algorithm uses the Lipschitz property of the given function to find a maximum",
    ),
];

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut out: Vec<CommandSpec> = GROUPS
        .iter()
        .flat_map(|&(pkg, table)| rows(pkg, table))
        .collect();
    for spec in &mut out {
        if let Some(&(_, prefixes)) = PREFIX_OVERRIDES.iter().find(|&&(n, _)| n == spec.name) {
            spec.command_prefixes = prefixes;
        }
    }
    out
}
