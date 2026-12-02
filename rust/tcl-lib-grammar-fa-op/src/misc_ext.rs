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

/// Output formatters, each provided by its own package.

const BENCH__OUT_CMDS: &[Row] = &[];

/// (package, command-table) pairs.

const GROUPS: &[(&str, &[Row])] = &[("grammar::fa::op", GRAMMAR__FA__OP_CMDS)];

/// Normalisers, each provided by its own package.

const PAGE__UTIL__NORM_CMDS: &[Row] = &[];

/// Reflected channel support packages, each named after its command.

const TCL__CHAN_CMDS: &[Row] = &[];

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

/// The `grammar::fa::op` package.

const GRAMMAR__FA__OP_CMDS: &[Row] = &[
    (
        "grammar::fa::op::constructor",
        Arity::exact(1),
        &["grammar::fa::op::constructor cmd"],
        "This command has to be called by the user of the package before any other operations is performed, to establish a",
    ),
    (
        "grammar::fa::op::reverse",
        Arity::exact(1),
        &["grammar::fa::op::reverse fa"],
        "Reverses the fa.",
    ),
    (
        "grammar::fa::op::remove_eps",
        Arity::exact(1),
        &["grammar::fa::op::remove_eps fa"],
        "Removes all epsilon-transitions from the fa in such a manner the the language of fa is unchanged.",
    ),
    (
        "grammar::fa::op::complement",
        Arity::exact(1),
        &["grammar::fa::op::complement fa"],
        "Complements fa.",
    ),
    (
        "grammar::fa::op::kleene",
        Arity::exact(1),
        &["grammar::fa::op::kleene fa"],
        "Applies Kleene's closure to fa.",
    ),
    (
        "grammar::fa::op::optional",
        Arity::exact(1),
        &["grammar::fa::op::optional fa"],
        "Makes the fa optional.",
    ),
    (
        "grammar::fa::op::toRegexp",
        Arity::exact(1),
        &["grammar::fa::op::toRegexp fa"],
        "This command generates and returns a regular expression which accepts the same language as the finite automaton f",
    ),
    (
        "grammar::fa::op::toRegexp2",
        Arity::exact(1),
        &["grammar::fa::op::toRegexp2 fa"],
        "This command has the same functionality as ::grammar::fa::op::toRegexp, but uses a different algorithm to simplif",
    ),
    (
        "grammar::fa::op::toTclRegexp",
        Arity::exact(2),
        &["grammar::fa::op::toTclRegexp regexp symdict"],
        "This command generates and returns a regular expression in Tcl syntax for the regular expression regexp, if that ",
    ),
    (
        "grammar::fa::op::simplifyRegexp",
        Arity::exact(1),
        &["grammar::fa::op::simplifyRegexp regexp"],
        "This command simplifies a regular expression by applying the following algorithm first to the main expression and",
    ),
];

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let specs: Vec<CommandSpec> = GROUPS
        .iter()
        .flat_map(|&(pkg, table)| rows(pkg, table))
        .chain(
            [BENCH__OUT_CMDS, PAGE__UTIL__NORM_CMDS, TCL__CHAN_CMDS]
                .into_iter()
                .flat_map(|table| table.iter())
                .flat_map(|row| rows(row.0, std::slice::from_ref(row))),
        )
        // The `html` package uses the richer [`HtmlRow`] table (per-command
        // return type, purity, and introducing release) rather than the shared
        // 4-tuple [`Row`], so it is appended separately.
        .collect();

    specs
}
