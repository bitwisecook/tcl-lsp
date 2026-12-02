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

const GROUPS: &[(&str, &[Row])] = &[("math::bignum", MATH__BIGNUM_CMDS)];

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

/// The `math::bignum` package.

const MATH__BIGNUM_CMDS: &[Row] = &[
    (
        "math::bignum::sign",
        Arity::exact(1),
        &["math::bignum::sign bignum"],
        "Return the sign of the bignum.",
    ),
    (
        "math::bignum::abs",
        Arity::exact(1),
        &["math::bignum::abs bignum"],
        "Return the absolute value of the bignum.",
    ),
    (
        "math::bignum::cmp",
        Arity::exact(2),
        &["math::bignum::cmp a b"],
        "Compare the two bignums a and b, returning 0 if a == b, 1 if a > b, and -1 if a < b.",
    ),
    (
        "math::bignum::iszero",
        Arity::exact(1),
        &["math::bignum::iszero bignum"],
        "Return true if bignum value is zero, otherwise false is returned.",
    ),
    (
        "math::bignum::lt",
        Arity::exact(2),
        &["math::bignum::lt a b"],
        "Return true if a < b, otherwise false is returned.",
    ),
    (
        "math::bignum::le",
        Arity::exact(2),
        &["math::bignum::le a b"],
        "Return true if a <= b, otherwise false is returned.",
    ),
    (
        "math::bignum::gt",
        Arity::exact(2),
        &["math::bignum::gt a b"],
        "Return true if a > b, otherwise false is returned.",
    ),
    (
        "math::bignum::ge",
        Arity::exact(2),
        &["math::bignum::ge a b"],
        "Return true if a >= b, otherwise false is returned.",
    ),
    (
        "math::bignum::eq",
        Arity::exact(2),
        &["math::bignum::eq a b"],
        "Return true if a == b, otherwise false is returned.",
    ),
    (
        "math::bignum::ne",
        Arity::exact(2),
        &["math::bignum::ne a b"],
        "Return true if a != b, otherwise false is returned.",
    ),
    (
        "math::bignum::isodd",
        Arity::exact(1),
        &["math::bignum::isodd bignum"],
        "Return true if bignum is odd.",
    ),
    (
        "math::bignum::iseven",
        Arity::exact(1),
        &["math::bignum::iseven bignum"],
        "Return true if bignum is even.",
    ),
    (
        "math::bignum::add",
        Arity::exact(2),
        &["math::bignum::add a b"],
        "Return the sum of the two bignums a and b.",
    ),
    (
        "math::bignum::sub",
        Arity::exact(2),
        &["math::bignum::sub a b"],
        "Return the difference of the two bignums a and b.",
    ),
    (
        "math::bignum::mul",
        Arity::exact(2),
        &["math::bignum::mul a b"],
        "Return the product of the two bignums a and b.",
    ),
    (
        "math::bignum::divqr",
        Arity::exact(2),
        &["math::bignum::divqr a b"],
        "Return a two-elements list containing as first element the quotient of the division between the two bignums a and",
    ),
    (
        "math::bignum::div",
        Arity::exact(2),
        &["math::bignum::div a b"],
        "Return the quotient of the division between the two bignums a and b.",
    ),
    (
        "math::bignum::rem",
        Arity::exact(2),
        &["math::bignum::rem a b"],
        "Return the remainder of the division between the two bignums a and b.",
    ),
    (
        "math::bignum::mod",
        Arity::exact(2),
        &["math::bignum::mod n m"],
        "Return n modulo m.",
    ),
    (
        "math::bignum::pow",
        Arity::exact(2),
        &["math::bignum::pow base exp"],
        "Return base raised to the exponent exp.",
    ),
    (
        "math::bignum::powm",
        Arity::exact(3),
        &["math::bignum::powm base exp m"],
        "Return base raised to the exponent exp, modulo m.",
    ),
    (
        "math::bignum::sqrt",
        Arity::exact(1),
        &["math::bignum::sqrt bignum"],
        "Return the integer part of the square root of bignum.",
    ),
    (
        "math::bignum::rand",
        Arity::exact(1),
        &["math::bignum::rand bits"],
        "Return a random number of at most bits bits.",
    ),
    (
        "math::bignum::lshift",
        Arity::exact(2),
        &["math::bignum::lshift bignum bits"],
        "Return the result of left shifting bignum's binary representation of bits positions on the left.",
    ),
    (
        "math::bignum::rshift",
        Arity::exact(2),
        &["math::bignum::rshift bignum bits"],
        "Return the result of right shifting bignum's binary representation of bits positions on the right.",
    ),
    (
        "math::bignum::bitand",
        Arity::exact(2),
        &["math::bignum::bitand a b"],
        "Return the result of doing a bitwise AND operation on a and b.",
    ),
    (
        "math::bignum::bitor",
        Arity::exact(2),
        &["math::bignum::bitor a b"],
        "Return the result of doing a bitwise OR operation on a and b.",
    ),
    (
        "math::bignum::bitxor",
        Arity::exact(2),
        &["math::bignum::bitxor a b"],
        "Return the result of doing a bitwise XOR operation on a and b.",
    ),
    (
        "math::bignum::setbit",
        Arity::exact(2),
        &["math::bignum::setbit bignumVar bit"],
        "Set the bit at bit position to 1 in the bignum stored in the variable bignumVar.",
    ),
    (
        "math::bignum::clearbit",
        Arity::exact(2),
        &["math::bignum::clearbit bignumVar bit"],
        "Set the bit at bit position to 0 in the bignum stored in the variable bignumVar.",
    ),
    (
        "math::bignum::testbit",
        Arity::exact(2),
        &["math::bignum::testbit bignum bit"],
        "Return true if the bit at the bit position of bignum is on, otherwise false is returned.",
    ),
    (
        "math::bignum::bits",
        Arity::exact(1),
        &["math::bignum::bits bignum"],
        "Return the number of bits needed to represent bignum in radix 2.",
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
