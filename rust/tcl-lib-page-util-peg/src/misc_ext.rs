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

const GROUPS: &[(&str, &[Row])] = &[("page::util::peg", PAGE__UTIL__PEG_CMDS)];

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

/// The `page::util::peg` package.

const PAGE__UTIL__PEG_CMDS: &[Row] = &[
    (
        "page::util::peg::symbolNodeOf",
        Arity::exact(2),
        &["page::util::peg::symbolNodeOf tree node"],
        "Given an arbitrary expression node in the AST tree it determines the node (itself or an ancestor) containing the ",
    ),
    (
        "page::util::peg::symbolOf",
        Arity::exact(2),
        &["page::util::peg::symbolOf tree node"],
        "As ::page::util::peg::symbolNodeOf, but returns the symbol name instead of the node.",
    ),
    (
        "page::util::peg::updateUndefinedDueRemoval",
        Arity::exact(1),
        &["page::util::peg::updateUndefinedDueRemoval tree"],
        "The removal of nodes in the AST tree can cause symbols to lose one or more users.",
    ),
    (
        "page::util::peg::flatten",
        Arity::exact(2),
        &["page::util::peg::flatten treequery tree"],
        "This commands flattens nested sequence and choice operators in the AST tree, re-using the treeql object treequery",
    ),
    (
        "page::util::peg::getWarnings",
        Arity::exact(1),
        &["page::util::peg::getWarnings tree"],
        "This command looks at the attributes of the AST tree for problems with the grammar and issues warnings.",
    ),
    (
        "page::util::peg::printWarnings",
        Arity::exact(1),
        &["page::util::peg::printWarnings msg"],
        "The argument of the command is a dictionary mapping nonterminal names to their associated warnings, as generated ",
    ),
    (
        "page::util::peg::peOf",
        Arity::exact(2),
        &["page::util::peg::peOf tree eroot"],
        "This command converts the parsing expression starting at the node eroot in the AST tree into a nested list.",
    ),
    (
        "page::util::peg::printTclExpr",
        Arity::exact(1),
        &["page::util::peg::printTclExpr pe"],
        "This command converts the parsing expression contained in the nested list pe into a Tcl string which can be place",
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
