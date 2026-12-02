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

const GROUPS: &[(&str, &[Row])] = &[("math::decimal", MATH__DECIMAL_CMDS)];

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

/// The `math::decimal` package.

const MATH__DECIMAL_CMDS: &[Row] = &[
    (
        "math::decimal::fromstr",
        Arity::exact(1),
        &["math::decimal::fromstr string"],
        "Convert string into a decimal.",
    ),
    (
        "math::decimal::tostr",
        Arity::exact(1),
        &["math::decimal::tostr decimal"],
        "Convert decimal into a string representing the number in base 10.",
    ),
    (
        "math::decimal::setVariable",
        Arity::exact(2),
        &["math::decimal::setVariable variable setting"],
        "Sets the variable to setting.",
    ),
    (
        "math::decimal::add",
        Arity::exact(2),
        &["math::decimal::add a b"],
        "tcllib command.",
    ),
    (
        "math::decimal::subtract",
        Arity::exact(2),
        &["math::decimal::subtract a b"],
        "tcllib command.",
    ),
    (
        "math::decimal::multiply",
        Arity::exact(2),
        &["math::decimal::multiply a b"],
        "tcllib command.",
    ),
    (
        "math::decimal::divide",
        Arity::exact(2),
        &["math::decimal::divide a b"],
        "tcllib command.",
    ),
    (
        "math::decimal::divideint",
        Arity::exact(2),
        &["math::decimal::divideint a b"],
        "Return a the integer portion of the quotient of the division between decimals a and b.",
    ),
    (
        "math::decimal::remainder",
        Arity::exact(2),
        &["math::decimal::remainder a b"],
        "Return the remainder of the division between the two decimals a and b.",
    ),
    (
        "math::decimal::abs",
        Arity::exact(1),
        &["math::decimal::abs decimal"],
        "Return the absolute value of the decimal.",
    ),
    (
        "math::decimal::compare",
        Arity::exact(2),
        &["math::decimal::compare a b"],
        "Compare the two decimals a and b, returning 0 if a == b, 1 if a > b, and -1 if a < b.",
    ),
    (
        "math::decimal::max",
        Arity::exact(2),
        &["math::decimal::max a b"],
        "Compare the two decimals a and b, and return a if a >= b, and b if a < b.",
    ),
    (
        "math::decimal::maxmag",
        Arity::exact(2),
        &["math::decimal::maxmag a b"],
        "Compare the two decimals a and b while ignoring their signs, and return a if abs(a) >= abs(b), and b if abs(a) < ",
    ),
    (
        "math::decimal::min",
        Arity::exact(2),
        &["math::decimal::min a b"],
        "Compare the two decimals a and b, and return a if a <= b, and b if a > b.",
    ),
    (
        "math::decimal::minmag",
        Arity::exact(2),
        &["math::decimal::minmag a b"],
        "Compare the two decimals a and b while ignoring their signs, and return a if abs(a) <= abs(b), and b if abs(a) > ",
    ),
    (
        "math::decimal::plus",
        Arity::exact(1),
        &["math::decimal::plus a"],
        "Return the result from ::math::decimal::+ 0 $a.",
    ),
    (
        "math::decimal::minus",
        Arity::exact(1),
        &["math::decimal::minus a"],
        "Return the result from ::math::decimal::- 0 $a.",
    ),
    (
        "math::decimal::copynegate",
        Arity::exact(1),
        &["math::decimal::copynegate a"],
        "Returns a with the sign flipped.",
    ),
    (
        "math::decimal::copysign",
        Arity::exact(2),
        &["math::decimal::copysign a b"],
        "Returns a with the sign set to the sign of the b.",
    ),
    (
        "math::decimal::fma",
        Arity::exact(3),
        &["math::decimal::fma a b c"],
        "Return the result from first multiplying a by b and then adding c.",
    ),
    (
        "math::decimal::round_half_even",
        Arity::exact(2),
        &["math::decimal::round_half_even decimal digits"],
        "Rounds decimal to digits number of decimal points with the following rules: Round to the nearest.",
    ),
    (
        "math::decimal::round_half_up",
        Arity::exact(2),
        &["math::decimal::round_half_up decimal digits"],
        "Rounds decimal to digits number of decimal points with the following rules: Round to the nearest.",
    ),
    (
        "math::decimal::round_half_down",
        Arity::exact(2),
        &["math::decimal::round_half_down decimal digits"],
        "Rounds decimal to digits number of decimal points with the following rules: Round to the nearest.",
    ),
    (
        "math::decimal::round_down",
        Arity::exact(2),
        &["math::decimal::round_down decimal digits"],
        "Rounds decimal to digits number of decimal points with the following rules: Round toward 0.",
    ),
    (
        "math::decimal::round_up",
        Arity::exact(2),
        &["math::decimal::round_up decimal digits"],
        "Rounds decimal to digits number of decimal points with the following rules: Round away from 0.",
    ),
    (
        "math::decimal::round_floor",
        Arity::exact(2),
        &["math::decimal::round_floor decimal digits"],
        "Rounds decimal to digits number of decimal points with the following rules: Round toward -Infinity.",
    ),
    (
        "math::decimal::round_ceiling",
        Arity::exact(2),
        &["math::decimal::round_ceiling decimal digits"],
        "Rounds decimal to digits number of decimal points with the following rules: Round toward Infinity.",
    ),
    (
        "math::decimal::round_05up",
        Arity::exact(2),
        &["math::decimal::round_05up decimal digits"],
        "Rounds decimal to digits number of decimal points with the following rules: Round zero or five away from 0.",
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
