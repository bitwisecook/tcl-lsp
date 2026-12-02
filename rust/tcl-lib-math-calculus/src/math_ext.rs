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

const GROUPS: &[(&str, &[Row])] = &[("math::calculus", MATH__CALCULUS_CMDS)];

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
    (
        "math::calculus::integral",
        &[(3, AppendedArity::Exactly(1))],
    ),
    (
        "math::calculus::integral2D",
        &[(2, AppendedArity::Exactly(2))],
    ),
    (
        "math::calculus::integral2D_accurate",
        &[(2, AppendedArity::Exactly(2))],
    ),
    (
        "math::calculus::integral3D",
        &[(3, AppendedArity::Exactly(3))],
    ),
    (
        "math::calculus::integral3D_accurate",
        &[(3, AppendedArity::Exactly(3))],
    ),
    ("math::calculus::qk15", &[(2, AppendedArity::Exactly(1))]),
    (
        "math::calculus::qk15_detailed",
        &[(2, AppendedArity::Exactly(1))],
    ),
    (
        "math::calculus::eulerStep",
        &[(3, AppendedArity::Exactly(2))],
    ),
    (
        "math::calculus::heunStep",
        &[(3, AppendedArity::Exactly(2))],
    ),
    (
        "math::calculus::rungeKuttaStep",
        &[(3, AppendedArity::Exactly(2))],
    ),
    (
        "math::calculus::boundaryValueSecondOrder",
        &[
            (0, AppendedArity::Exactly(1)),
            (1, AppendedArity::Exactly(1)),
        ],
    ),
    (
        "math::calculus::newtonRaphson",
        &[
            (0, AppendedArity::Exactly(1)),
            (1, AppendedArity::Exactly(1)),
        ],
    ),
    (
        "math::calculus::regula_falsi",
        &[(0, AppendedArity::Exactly(1))],
    ),
    (
        "math::calculus::root_bisection",
        &[(0, AppendedArity::Exactly(1))],
    ),
    (
        "math::calculus::root_secant",
        &[(0, AppendedArity::Exactly(1))],
    ),
    (
        "math::calculus::root_brent",
        &[(0, AppendedArity::Exactly(1))],
    ),
    (
        "math::calculus::root_chandrupatla",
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

/// The `math::calculus` package.

const MATH__CALCULUS_CMDS: &[Row] = &[
    (
        "math::calculus::integral",
        Arity::exact(4),
        &["math::calculus::integral begin end nosteps func"],
        "Determine the integral of the given function using the Simpson rule.",
    ),
    (
        "math::calculus::integralExpr",
        Arity::exact(4),
        &["math::calculus::integralExpr begin end nosteps expression"],
        "Similar to the previous proc, this one determines the integral of the given expression using the Simpson rule.",
    ),
    (
        "math::calculus::integral2D",
        Arity::exact(3),
        &["math::calculus::integral2D xinterval yinterval func"],
        "tcllib command.",
    ),
    (
        "math::calculus::integral2D_accurate",
        Arity::exact(3),
        &["math::calculus::integral2D_accurate xinterval yinterval func"],
        "The commands integral2D and integral2D_accurate calculate the integral of a function of two variables over the re",
    ),
    (
        "math::calculus::integral3D",
        Arity::exact(4),
        &["math::calculus::integral3D xinterval yinterval zinterval func"],
        "tcllib command.",
    ),
    (
        "math::calculus::integral3D_accurate",
        Arity::exact(4),
        &["math::calculus::integral3D_accurate xinterval yinterval zinterval func"],
        "The commands integral3D and integral3D_accurate are the three-dimensional equivalent of integral2D and integral3D",
    ),
    (
        "math::calculus::qk15",
        Arity::exact(4),
        &["math::calculus::qk15 xstart xend func nosteps"],
        "Determine the integral of the given function using the Gauss-Kronrod 15 points quadrature rule.",
    ),
    (
        "math::calculus::qk15_detailed",
        Arity::exact(4),
        &["math::calculus::qk15_detailed xstart xend func nosteps"],
        "Determine the integral of the given function using the Gauss-Kronrod 15 points quadrature rule.",
    ),
    (
        "math::calculus::eulerStep",
        Arity::exact(4),
        &["math::calculus::eulerStep t tstep xvec func"],
        "Set a single step in the numerical integration of a system of differential equations.",
    ),
    (
        "math::calculus::heunStep",
        Arity::exact(4),
        &["math::calculus::heunStep t tstep xvec func"],
        "Set a single step in the numerical integration of a system of differential equations.",
    ),
    (
        "math::calculus::rungeKuttaStep",
        Arity::exact(4),
        &["math::calculus::rungeKuttaStep t tstep xvec func"],
        "Set a single step in the numerical integration of a system of differential equations.",
    ),
    (
        "math::calculus::boundaryValueSecondOrder",
        Arity::exact(5),
        &["math::calculus::boundaryValueSecondOrder coeff_func force_func leftbnd rightbnd nostep"],
        "Solve a second order linear differential equation with boundary values at two sides.",
    ),
    (
        "math::calculus::solveTriDiagonal",
        Arity::exact(4),
        &["math::calculus::solveTriDiagonal acoeff bcoeff ccoeff dvalue"],
        "Solve a system of linear equations Ax = b with A a tridiagonal matrix.",
    ),
    (
        "math::calculus::newtonRaphson",
        Arity::exact(3),
        &["math::calculus::newtonRaphson func deriv initval"],
        "Determine the root of an equation given by func(x) = 0 using the method of Newton-Raphson.",
    ),
    (
        "math::calculus::newtonRaphsonParameters",
        Arity::exact(2),
        &["math::calculus::newtonRaphsonParameters maxiter tolerance"],
        "Set the numerical parameters for the Newton-Raphson method: Maximum number of iteration steps (defaults to 20) Re",
    ),
    (
        "math::calculus::regula_falsi",
        Arity::exact(4),
        &["math::calculus::regula_falsi f xb xe eps"],
        "Return an estimate of the zero or one of the zeros of the function contained in the interval .",
    ),
    (
        "math::calculus::root_bisection",
        Arity::exact(4),
        &["math::calculus::root_bisection f xb xe eps"],
        "Return an estimate of the zero or one of the zeros of the function contained in the interval .",
    ),
    (
        "math::calculus::root_secant",
        Arity::exact(4),
        &["math::calculus::root_secant f xb xe eps"],
        "Return an estimate of the zero or one of the zeros of the function contained in the interval .",
    ),
    (
        "math::calculus::root_brent",
        Arity::exact(4),
        &["math::calculus::root_brent f xb xe eps"],
        "Return an estimate of the zero or one of the zeros of the function contained in the interval .",
    ),
    (
        "math::calculus::root_chandrupatla",
        Arity::exact(4),
        &["math::calculus::root_chandrupatla f xb xe eps"],
        "Return an estimate of the zero or one of the zeros of the function contained in the interval .",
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
