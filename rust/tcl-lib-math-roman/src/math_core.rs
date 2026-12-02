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

/// The `math::roman` numeral commands.

const ROMAN_CMDS: &[Row] = &[
    (
        "math::roman::toroman",
        Arity::exact(1),
        &["math::roman::toroman i"],
        "Convert an integer to a Roman numeral string.",
    ),
    (
        "math::roman::tointeger",
        Arity::exact(1),
        &["math::roman::tointeger r"],
        "Convert a Roman numeral string to an integer.",
    ),
    (
        "math::roman::sort",
        Arity::exact(1),
        &["math::roman::sort list"],
        "Sort a list of Roman numerals into numeric order.",
    ),
    (
        "math::roman::expr",
        Arity::at_least(1),
        &["math::roman::expr args"],
        "Evaluate an expression whose operands are Roman numerals.",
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
    specs.extend(pure_rows("math::roman", ROMAN_CMDS));
    specs
}
