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

const GROUPS: &[(&str, &[Row])] = &[("math::special", MATH__SPECIAL_CMDS)];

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

/// The `math::special` package.

const MATH__SPECIAL_CMDS: &[Row] = &[
    (
        "math::special::eulerNumber",
        Arity::exact(1),
        &["math::special::eulerNumber index"],
        "Return the index'th Euler number (note: these are integer values).",
    ),
    (
        "math::special::bernoulliNumber",
        Arity::exact(1),
        &["math::special::bernoulliNumber index"],
        "Return the index'th Bernoulli number.",
    ),
    (
        "math::special::Beta",
        Arity::exact(2),
        &["math::special::Beta x y"],
        "Compute the Beta function for arguments x and y First argument for the Beta function Second argument for the Beta",
    ),
    (
        "math::special::incBeta",
        Arity::exact(3),
        &["math::special::incBeta a b x"],
        "Compute the incomplete Beta function for argument x with parameters a and b First parameter for the incomplete Be",
    ),
    (
        "math::special::regIncBeta",
        Arity::exact(3),
        &["math::special::regIncBeta a b x"],
        "Compute the regularized incomplete Beta function for argument x with parameters a and b First parameter for the i",
    ),
    (
        "math::special::Gamma",
        Arity::exact(1),
        &["math::special::Gamma x"],
        "Compute the Gamma function for argument x Argument for the Gamma function.",
    ),
    (
        "math::special::digamma",
        Arity::exact(1),
        &["math::special::digamma x"],
        "Compute the digamma function (psi) for argument x Argument for the digamma function.",
    ),
    (
        "math::special::erf",
        Arity::exact(1),
        &["math::special::erf x"],
        "Compute the error function for argument x Argument for the error function.",
    ),
    (
        "math::special::erfc",
        Arity::exact(1),
        &["math::special::erfc x"],
        "Compute the complementary error function for argument x Argument for the complementary error function.",
    ),
    (
        "math::special::invnorm",
        Arity::exact(1),
        &["math::special::invnorm p"],
        "Compute the inverse of the normal distribution function for argument p Argument for the inverse normal distributi",
    ),
    (
        "math::special::J0",
        Arity::exact(1),
        &["math::special::J0 x"],
        "Compute the zeroth-order Bessel function of the first kind for the argument x Argument for the Bessel function.",
    ),
    (
        "math::special::J1",
        Arity::exact(1),
        &["math::special::J1 x"],
        "Compute the first-order Bessel function of the first kind for the argument x Argument for the Bessel function.",
    ),
    (
        "math::special::Jn",
        Arity::exact(2),
        &["math::special::Jn n x"],
        "Compute the nth-order Bessel function of the first kind for the argument x Order of the Bessel function Argument ",
    ),
    (
        "math::special::I_n",
        Arity::exact(1),
        &["math::special::I_n x"],
        "Compute the modified Bessel function of the first kind of order n for the argument x Positive integer order of th",
    ),
    (
        "math::special::cn",
        Arity::exact(2),
        &["math::special::cn u k"],
        "Compute the elliptic function cn for the argument u and parameter k.",
    ),
    (
        "math::special::dn",
        Arity::exact(2),
        &["math::special::dn u k"],
        "Compute the elliptic function dn for the argument u and parameter k.",
    ),
    (
        "math::special::sn",
        Arity::exact(2),
        &["math::special::sn u k"],
        "Compute the elliptic function sn for the argument u and parameter k.",
    ),
    (
        "math::special::elliptic_K",
        Arity::exact(1),
        &["math::special::elliptic_K k"],
        "Compute the complete elliptic integral of the first kind for the argument k Argument for the function.",
    ),
    (
        "math::special::elliptic_E",
        Arity::exact(1),
        &["math::special::elliptic_E k"],
        "Compute the complete elliptic integral of the second kind for the argument k Argument for the function.",
    ),
    (
        "math::special::exponential_Ei",
        Arity::exact(1),
        &["math::special::exponential_Ei x"],
        "Compute the exponential integral of the second kind for the argument x Argument for the function (x != 0).",
    ),
    (
        "math::special::exponential_En",
        Arity::exact(2),
        &["math::special::exponential_En n x"],
        "Compute the exponential integral of the first kind for the argument x and order n Order of the integral (n >= 0) ",
    ),
    (
        "math::special::exponential_li",
        Arity::exact(1),
        &["math::special::exponential_li x"],
        "Compute the logarithmic integral for the argument x Argument for the function (x > 0).",
    ),
    (
        "math::special::exponential_Ci",
        Arity::exact(1),
        &["math::special::exponential_Ci x"],
        "Compute the cosine integral for the argument x Argument for the function (x > 0).",
    ),
    (
        "math::special::exponential_Si",
        Arity::exact(1),
        &["math::special::exponential_Si x"],
        "Compute the sine integral for the argument x Argument for the function (x > 0).",
    ),
    (
        "math::special::exponential_Chi",
        Arity::exact(1),
        &["math::special::exponential_Chi x"],
        "Compute the hyperbolic cosine integral for the argument x Argument for the function (x > 0).",
    ),
    (
        "math::special::exponential_Shi",
        Arity::exact(1),
        &["math::special::exponential_Shi x"],
        "Compute the hyperbolic sine integral for the argument x Argument for the function (x > 0).",
    ),
    (
        "math::special::fresnel_C",
        Arity::exact(1),
        &["math::special::fresnel_C x"],
        "Compute the Fresnel cosine integral for real argument x Argument for the function.",
    ),
    (
        "math::special::fresnel_S",
        Arity::exact(1),
        &["math::special::fresnel_S x"],
        "Compute the Fresnel sine integral for real argument x Argument for the function.",
    ),
    (
        "math::special::sinc",
        Arity::exact(1),
        &["math::special::sinc x"],
        "Compute the sinc function for real argument x Argument for the function.",
    ),
    (
        "math::special::legendre",
        Arity::exact(1),
        &["math::special::legendre n"],
        "Return the Legendre polynomial of degree n (see ) Degree of the polynomial.",
    ),
    (
        "math::special::chebyshev",
        Arity::exact(1),
        &["math::special::chebyshev n"],
        "Return the Chebyshev polynomial of degree n (of the first kind) Degree of the polynomial.",
    ),
    (
        "math::special::laguerre",
        Arity::exact(2),
        &["math::special::laguerre alpha n"],
        "Return the Laguerre polynomial of degree n with parameter alpha Parameter of the Laguerre polynomial Degree of th",
    ),
    (
        "math::special::hermite",
        Arity::exact(1),
        &["math::special::hermite n"],
        "Return the Hermite polynomial of degree n Degree of the polynomial.",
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
