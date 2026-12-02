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

/// The pure numeric commands of the core `math` package (everything but the

/// non-deterministic `math::random`).

const MATH_CMDS: &[Row] = &[
    (
        "math::cov",
        Arity::at_least(2),
        &["math::cov value value ?{value ...}?"],
        "Compute the coefficient of variation of a set of values.",
    ),
    (
        "math::integrate",
        Arity::exact(1),
        &["math::integrate {list of xy value pairs}"],
        "Integrate a tabulated function given as x/y value pairs.",
    ),
    (
        "math::fibonacci",
        Arity::exact(1),
        &["math::fibonacci n"],
        "Return the n-th Fibonacci number.",
    ),
    (
        "math::max",
        Arity::at_least(1),
        &["math::max value ?{value ...}?"],
        "Return the maximum of a set of values.",
    ),
    (
        "math::mean",
        Arity::at_least(1),
        &["math::mean value ?{value ...}?"],
        "Return the arithmetic mean of a set of values.",
    ),
    (
        "math::min",
        Arity::at_least(1),
        &["math::min value ?{value ...}?"],
        "Return the minimum of a set of values.",
    ),
    (
        "math::product",
        Arity::at_least(1),
        &["math::product value ?{value ...}?"],
        "Return the product of a set of values.",
    ),
    (
        "math::sigma",
        Arity::at_least(2),
        &["math::sigma value value ?{value ...}?"],
        "Return the standard deviation of a set of values.",
    ),
    (
        "math::stats",
        Arity::at_least(2),
        &["math::stats value value ?{value ...}?"],
        "Return mean, standard deviation, and range of a set of values.",
    ),
    (
        "math::sum",
        Arity::at_least(1),
        &["math::sum value ?{value ...}?"],
        "Return the sum of a set of values.",
    ),
];

/// Build pure command specs for a package from its table.

fn pure_rows(pkg: &'static str, table: &'static [Row]) -> Vec<CommandSpec> {
    table
        .iter()
        .map(|&(name, arity, synopsis, summary)| CommandSpec {
            name,
            arity,
            hover: Some(HoverSnippet::brief(
                summary,
                synopsis,
                "tcllib math package",
            )),
            tcllib_package: Some(pkg),
            required_package: Some(pkg),
            semantics: SemanticsDeclaration::Declared(
                &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
            ),
            ..CommandSpec::DEFAULT
        })
        .collect()
}

/// A row in a math package's command table: name, arity, synopsis, summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = pure_rows("math", MATH_CMDS);
    specs.push(CommandSpec {
        name: "math::random",
        traits: Traits::empty(),
        arity: Arity::new(0, 2),
        hover: Some(HoverSnippet {
            summary: "Return a pseudo-random number, optionally within a range.",
            synopsis: &["math::random ?value1? ?value2?"],
            snippet: "",
            source: "tcllib math package",
            examples: "",
            return_value: "A pseudo-random number in [0,1), [0,value1), or [value1,value2).",
        }),
        tcllib_package: Some("math"),
        required_package: Some("math"),
        ..CommandSpec::DEFAULT
    });
    specs
}
