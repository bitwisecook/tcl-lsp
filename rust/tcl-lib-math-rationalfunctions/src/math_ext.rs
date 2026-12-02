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

const GROUPS: &[(&str, &[Row])] = &[("math::rationalfunctions", MATH__RATIONALFUNCTIONS_CMDS)];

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

/// The `math::rationalfunctions` package.

const MATH__RATIONALFUNCTIONS_CMDS: &[Row] = &[
    (
        "math::rationalfunctions::rationalFunction",
        Arity::exact(2),
        &["math::rationalfunctions::rationalFunction num den"],
        "Return an (encoded) list that defines the rational function.",
    ),
    (
        "math::rationalfunctions::ratioCmd",
        Arity::exact(2),
        &["math::rationalfunctions::ratioCmd num den"],
        "Create a new procedure that evaluates the rational function.",
    ),
    (
        "math::rationalfunctions::evalRatio",
        Arity::exact(2),
        &["math::rationalfunctions::evalRatio rational x"],
        "Evaluate the rational function at x.",
    ),
    (
        "math::rationalfunctions::addRatio",
        Arity::exact(2),
        &["math::rationalfunctions::addRatio ratio1 ratio2"],
        "Return a new rational function which is the sum of the two others.",
    ),
    (
        "math::rationalfunctions::subRatio",
        Arity::exact(2),
        &["math::rationalfunctions::subRatio ratio1 ratio2"],
        "Return a new rational function which is the difference of the two others.",
    ),
    (
        "math::rationalfunctions::multRatio",
        Arity::exact(2),
        &["math::rationalfunctions::multRatio ratio1 ratio2"],
        "Return a new rational function which is the product of the two others.",
    ),
    (
        "math::rationalfunctions::divRatio",
        Arity::exact(2),
        &["math::rationalfunctions::divRatio ratio1 ratio2"],
        "Divide the first rational function by the second rational function and return the result.",
    ),
    (
        "math::rationalfunctions::derivPolyn",
        Arity::exact(1),
        &["math::rationalfunctions::derivPolyn ratio"],
        "Differentiate the rational function and return the result.",
    ),
    (
        "math::rationalfunctions::coeffsNumerator",
        Arity::exact(1),
        &["math::rationalfunctions::coeffsNumerator ratio"],
        "Return the coefficients of the numerator of the rational function.",
    ),
    (
        "math::rationalfunctions::coeffsDenominator",
        Arity::exact(1),
        &["math::rationalfunctions::coeffsDenominator ratio"],
        "Return the coefficients of the denominator of the rational function.",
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
