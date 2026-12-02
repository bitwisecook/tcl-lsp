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

const GROUPS: &[(&str, &[Row])] = &[("math::polynomials", MATH__POLYNOMIALS_CMDS)];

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

/// The `math::polynomials` package.

const MATH__POLYNOMIALS_CMDS: &[Row] = &[
    (
        "math::polynomials::polynomial",
        Arity::exact(1),
        &["math::polynomials::polynomial coeffs"],
        "Return an (encoded) list that defines the polynomial.",
    ),
    (
        "math::polynomials::polynCmd",
        Arity::exact(1),
        &["math::polynomials::polynCmd coeffs"],
        "Create a new procedure that evaluates the polynomial.",
    ),
    (
        "math::polynomials::evalPolyn",
        Arity::exact(2),
        &["math::polynomials::evalPolyn polynomial x"],
        "Evaluate the polynomial at x.",
    ),
    (
        "math::polynomials::addPolyn",
        Arity::exact(2),
        &["math::polynomials::addPolyn polyn1 polyn2"],
        "Return a new polynomial which is the sum of the two others.",
    ),
    (
        "math::polynomials::subPolyn",
        Arity::exact(2),
        &["math::polynomials::subPolyn polyn1 polyn2"],
        "Return a new polynomial which is the difference of the two others.",
    ),
    (
        "math::polynomials::multPolyn",
        Arity::exact(2),
        &["math::polynomials::multPolyn polyn1 polyn2"],
        "Return a new polynomial which is the product of the two others.",
    ),
    (
        "math::polynomials::divPolyn",
        Arity::exact(2),
        &["math::polynomials::divPolyn polyn1 polyn2"],
        "Divide the first polynomial by the second polynomial and return the result.",
    ),
    (
        "math::polynomials::remainderPolyn",
        Arity::exact(2),
        &["math::polynomials::remainderPolyn polyn1 polyn2"],
        "Divide the first polynomial by the second polynomial and return the remainder.",
    ),
    (
        "math::polynomials::derivPolyn",
        Arity::exact(1),
        &["math::polynomials::derivPolyn polyn"],
        "Differentiate the polynomial and return the result.",
    ),
    (
        "math::polynomials::primitivePolyn",
        Arity::exact(1),
        &["math::polynomials::primitivePolyn polyn"],
        "Integrate the polynomial and return the result.",
    ),
    (
        "math::polynomials::degreePolyn",
        Arity::exact(1),
        &["math::polynomials::degreePolyn polyn"],
        "Return the degree of the polynomial.",
    ),
    (
        "math::polynomials::coeffPolyn",
        Arity::exact(2),
        &["math::polynomials::coeffPolyn polyn index"],
        "Return the coefficient of the term of the index'th degree of the polynomial.",
    ),
    (
        "math::polynomials::allCoeffsPolyn",
        Arity::exact(1),
        &["math::polynomials::allCoeffsPolyn polyn"],
        "Return the coefficients of the polynomial (in ascending order).",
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
