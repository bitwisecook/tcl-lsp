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

/// The `math::fuzzy` tolerant floating-point comparison commands.

const FUZZY_CMDS: &[Row] = &[
    (
        "math::fuzzy::teq",
        Arity::exact(2),
        &["math::fuzzy::teq value1 value2"],
        "Tolerant floating-point equality test.",
    ),
    (
        "math::fuzzy::tne",
        Arity::exact(2),
        &["math::fuzzy::tne value1 value2"],
        "Tolerant floating-point inequality test.",
    ),
    (
        "math::fuzzy::tge",
        Arity::exact(2),
        &["math::fuzzy::tge value1 value2"],
        "Tolerant floating-point greater-or-equal test.",
    ),
    (
        "math::fuzzy::tle",
        Arity::exact(2),
        &["math::fuzzy::tle value1 value2"],
        "Tolerant floating-point less-or-equal test.",
    ),
    (
        "math::fuzzy::tlt",
        Arity::exact(2),
        &["math::fuzzy::tlt value1 value2"],
        "Tolerant floating-point strictly-less test.",
    ),
    (
        "math::fuzzy::tgt",
        Arity::exact(2),
        &["math::fuzzy::tgt value1 value2"],
        "Tolerant floating-point strictly-greater test.",
    ),
    (
        "math::fuzzy::tfloor",
        Arity::exact(1),
        &["math::fuzzy::tfloor value"],
        "Tolerant floor of a floating-point value.",
    ),
    (
        "math::fuzzy::tceil",
        Arity::exact(1),
        &["math::fuzzy::tceil value"],
        "Tolerant ceiling of a floating-point value.",
    ),
    (
        "math::fuzzy::tround",
        Arity::exact(1),
        &["math::fuzzy::tround value"],
        "Tolerant rounding of a floating-point value.",
    ),
    (
        "math::fuzzy::troundn",
        Arity::exact(2),
        &["math::fuzzy::troundn value ndigits"],
        "Tolerant rounding of a value to ndigits decimals.",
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
    let mut specs = Vec::new();
    specs.extend(pure_rows("math::fuzzy", FUZZY_CMDS));
    specs
}
