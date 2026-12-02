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

const GROUPS: &[(&str, &[Row])] = &[("math::combinatorics", MATH__COMBINATORICS_CMDS)];

/// Command-prefix callback positions for the numerical packages.  The flat

/// [`Row`] tables above cannot carry a `command_prefixes` field, so these are

/// applied by name in [`specs`].  Index is relative to the args after the

/// command name (these are full command names, not sub-commands).

///

/// Ground truth: the `math::calculus`, `math::optimize`, and `math::probopt`

/// man pages, each of which pins the `func` argument's signature (a procedure

/// taking a fixed number of arguments) — so these are `Exactly(n)`, unlike the

/// variadic/ambiguous callbacks elsewhere that stay `Unknown`.

const PREFIX_OVERRIDES: &[(&str, &[(u8, AppendedArity)])] = &[];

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

/// The `math::combinatorics` package.

const MATH__COMBINATORICS_CMDS: &[Row] = &[
    (
        "math::combinatorics::permutations",
        Arity::exact(1),
        &["math::combinatorics::permutations n"],
        "Return the number of permutations of n items.",
    ),
    (
        "math::combinatorics::variations",
        Arity::exact(2),
        &["math::combinatorics::variations n k"],
        "Return the number of variations k items selected from the total of n items.",
    ),
    (
        "math::combinatorics::combinations",
        Arity::exact(2),
        &["math::combinatorics::combinations n k"],
        "Return the number of combinations of k items selected from the total of n items.",
    ),
    (
        "math::combinatorics::derangements",
        Arity::exact(1),
        &["math::combinatorics::derangements n"],
        "Return the number of derangements of n items.",
    ),
    (
        "math::combinatorics::catalan",
        Arity::exact(1),
        &["math::combinatorics::catalan n"],
        "Return the n'th Catalan number.",
    ),
    (
        "math::combinatorics::firstStirling",
        Arity::exact(2),
        &["math::combinatorics::firstStirling n m"],
        "Calculate a Stirling number of the first kind (signed version, m cycles in a permutation of n items) Number of it",
    ),
    (
        "math::combinatorics::secondStirling",
        Arity::exact(2),
        &["math::combinatorics::secondStirling n m"],
        "Calculate a Stirling number of the second kind (m non-empty subsets from n items) Number of items Number of subse",
    ),
    (
        "math::combinatorics::partitionP",
        Arity::exact(1),
        &["math::combinatorics::partitionP n"],
        "Calculate the number of ways an integer n can be written as the sum of positive integers.",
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
