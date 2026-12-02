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

const GROUPS: &[(&str, &[Row])] = &[("term::ansi::code::ctrl", TERM__ANSI__CODE__CTRL_CMDS)];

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

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

/// The `term::ansi::code::ctrl` package.

const TERM__ANSI__CODE__CTRL_CMDS: &[Row] = &[
    (
        "term::ansi::code::ctrl::names",
        Arity::exact(0),
        &["term::ansi::code::ctrl::names"],
        "This command is for introspection.",
    ),
    (
        "term::ansi::code::ctrl::skd",
        Arity::exact(2),
        &["term::ansi::code::ctrl::skd code str"],
        "Set Key Definition.",
    ),
    (
        "term::ansi::code::ctrl::title",
        Arity::exact(1),
        &["term::ansi::code::ctrl::title str"],
        "Set the terminal title.",
    ),
    (
        "term::ansi::code::ctrl::gron",
        Arity::exact(0),
        &["term::ansi::code::ctrl::gron"],
        "Switch to character/box graphics.",
    ),
    (
        "term::ansi::code::ctrl::groff",
        Arity::exact(0),
        &["term::ansi::code::ctrl::groff"],
        "Switch to regular characters.",
    ),
    (
        "term::ansi::code::ctrl::groptim",
        Arity::exact(1),
        &["term::ansi::code::ctrl::groptim str"],
        "Optimize character graphics.",
    ),
    (
        "term::ansi::code::ctrl::clear",
        Arity::exact(0),
        &["term::ansi::code::ctrl::clear"],
        "Clear screen.",
    ),
    (
        "term::ansi::code::ctrl::init",
        Arity::exact(0),
        &["term::ansi::code::ctrl::init"],
        "Initialize default and alternate fonts to ASCII and box graphics.",
    ),
    (
        "term::ansi::code::ctrl::showat",
        Arity::exact(3),
        &["term::ansi::code::ctrl::showat row col text"],
        "Format the block of text for display at the specified location.",
    ),
];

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
