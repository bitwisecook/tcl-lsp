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

const GROUPS: &[(&str, &[Row])] = &[("math::complexnumbers", MATH__COMPLEXNUMBERS_CMDS)];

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

/// The `math::complexnumbers` package.

const MATH__COMPLEXNUMBERS_CMDS: &[Row] = &[
    (
        "math::complexnumbers::conj",
        Arity::exact(1),
        &["math::complexnumbers::conj z1"],
        "Return the conjugate of the given complex number Complex number in question.",
    ),
    (
        "math::complexnumbers::real",
        Arity::exact(1),
        &["math::complexnumbers::real z1"],
        "Return the real part of the given complex number Complex number in question.",
    ),
    (
        "math::complexnumbers::imag",
        Arity::exact(1),
        &["math::complexnumbers::imag z1"],
        "Return the imaginary part of the given complex number Complex number in question.",
    ),
    (
        "math::complexnumbers::mod",
        Arity::exact(1),
        &["math::complexnumbers::mod z1"],
        "Return the modulus of the given complex number Complex number in question.",
    ),
    (
        "math::complexnumbers::arg",
        Arity::exact(1),
        &["math::complexnumbers::arg z1"],
        "Return the argument (angle in radians) of the given complex number Complex number in question.",
    ),
    (
        "math::complexnumbers::complex",
        Arity::exact(2),
        &["math::complexnumbers::complex real imag"],
        "Construct the complex number real + imag*i and return it The real part of the new complex number The imaginary pa",
    ),
    (
        "math::complexnumbers::tostring",
        Arity::exact(1),
        &["math::complexnumbers::tostring z1"],
        "Convert the complex number to the form real + imag*i and return the string The complex number to be converted.",
    ),
    (
        "math::complexnumbers::exp",
        Arity::exact(1),
        &["math::complexnumbers::exp z1"],
        "Calculate the exponential for the given complex argument and return the result The complex argument for the funct",
    ),
    (
        "math::complexnumbers::sin",
        Arity::exact(1),
        &["math::complexnumbers::sin z1"],
        "Calculate the sine function for the given complex argument and return the result The complex argument for the fun",
    ),
    (
        "math::complexnumbers::cos",
        Arity::exact(1),
        &["math::complexnumbers::cos z1"],
        "Calculate the cosine function for the given complex argument and return the result The complex argument for the f",
    ),
    (
        "math::complexnumbers::tan",
        Arity::exact(1),
        &["math::complexnumbers::tan z1"],
        "Calculate the tangent function for the given complex argument and return the result The complex argument for the ",
    ),
    (
        "math::complexnumbers::log",
        Arity::exact(1),
        &["math::complexnumbers::log z1"],
        "Calculate the (principle value of the) logarithm for the given complex argument and return the result The complex",
    ),
    (
        "math::complexnumbers::sqrt",
        Arity::exact(1),
        &["math::complexnumbers::sqrt z1"],
        "Calculate the (principle value of the) square root for the given complex argument and return the result The compl",
    ),
    (
        "math::complexnumbers::pow",
        Arity::exact(2),
        &["math::complexnumbers::pow z1 z2"],
        "Calculate z1 to the power of z2 and return the result The complex number to be raised to a power The complex powe",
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
