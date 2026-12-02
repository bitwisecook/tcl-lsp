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

const GROUPS: &[(&str, &[Row])] = &[("math::trig", MATH__TRIG_CMDS)];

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

/// The `math::trig` package.

const MATH__TRIG_CMDS: &[Row] = &[
    (
        "math::trig::radian_reduced",
        Arity::exact(1),
        &["math::trig::radian_reduced angle"],
        "Return the equivalent angle in the interval [0, 2pi).",
    ),
    (
        "math::trig::degree_reduced",
        Arity::exact(1),
        &["math::trig::degree_reduced angle"],
        "Return the equivalent angle in the interval [0, 360).",
    ),
    (
        "math::trig::cosec",
        Arity::exact(1),
        &["math::trig::cosec angle"],
        "Calculate the cosecant of the angle (1/cos(angle)) Angle (in radians).",
    ),
    (
        "math::trig::sec",
        Arity::exact(1),
        &["math::trig::sec angle"],
        "Calculate the secant of the angle (1/sin(angle)) Angle (in radians).",
    ),
    (
        "math::trig::cotan",
        Arity::exact(1),
        &["math::trig::cotan angle"],
        "Calculate the cotangent of the angle (1/tan(angle)) Angle (in radians).",
    ),
    (
        "math::trig::acosec",
        Arity::exact(1),
        &["math::trig::acosec value"],
        "Calculate the arc cosecant of the value Value of the argument.",
    ),
    (
        "math::trig::asec",
        Arity::exact(1),
        &["math::trig::asec value"],
        "Calculate the arc secant of the value Value of the argument.",
    ),
    (
        "math::trig::acotan",
        Arity::exact(1),
        &["math::trig::acotan value"],
        "Calculate the arc cotangent of the value Value of the argument.",
    ),
    (
        "math::trig::cosech",
        Arity::exact(1),
        &["math::trig::cosech value"],
        "Calculate the hyperbolic cosecant of the value (1/sinh(value)) Value of the argument.",
    ),
    (
        "math::trig::sech",
        Arity::exact(1),
        &["math::trig::sech value"],
        "Calculate the hyperbolic secant of the value (1/cosh(value)) Value of the argument.",
    ),
    (
        "math::trig::cotanh",
        Arity::exact(1),
        &["math::trig::cotanh value"],
        "Calculate the hyperbolic cotangent of the value (1/tanh(value)) Value of the argument.",
    ),
    (
        "math::trig::asinh",
        Arity::exact(1),
        &["math::trig::asinh value"],
        "Calculate the arc hyperbolic sine of the value Value of the argument.",
    ),
    (
        "math::trig::acosh",
        Arity::exact(1),
        &["math::trig::acosh value"],
        "Calculate the arc hyperbolic cosine of the value Value of the argument.",
    ),
    (
        "math::trig::atanh",
        Arity::exact(1),
        &["math::trig::atanh value"],
        "Calculate the arc hyperbolic tangent of the value Value of the argument.",
    ),
    (
        "math::trig::acosech",
        Arity::exact(1),
        &["math::trig::acosech value"],
        "Calculate the arc hyperbolic cosecant of the value Value of the argument.",
    ),
    (
        "math::trig::asech",
        Arity::exact(1),
        &["math::trig::asech value"],
        "Calculate the arc hyperbolic secant of the value Value of the argument.",
    ),
    (
        "math::trig::acotanh",
        Arity::exact(1),
        &["math::trig::acotanh value"],
        "Calculate the arc hyperbolic cotangent of the value Value of the argument.",
    ),
    (
        "math::trig::sind",
        Arity::exact(1),
        &["math::trig::sind angle"],
        "Calculate the sine of the angle (in degrees) Angle (in degrees).",
    ),
    (
        "math::trig::cosd",
        Arity::exact(1),
        &["math::trig::cosd angle"],
        "Calculate the cosine of the angle (in degrees) Angle (in radians).",
    ),
    (
        "math::trig::tand",
        Arity::exact(1),
        &["math::trig::tand angle"],
        "Calculate the cotangent of the angle (in degrees) Angle (in degrees).",
    ),
    (
        "math::trig::cosecd",
        Arity::exact(1),
        &["math::trig::cosecd angle"],
        "Calculate the cosecant of the angle (in degrees) Angle (in degrees).",
    ),
    (
        "math::trig::secd",
        Arity::exact(1),
        &["math::trig::secd angle"],
        "Calculate the secant of the angle (in degrees) Angle (in degrees).",
    ),
    (
        "math::trig::cotand",
        Arity::exact(1),
        &["math::trig::cotand angle"],
        "Calculate the cotangent of the angle (in degrees) Angle (in degrees).",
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
