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

const GROUPS: &[(&str, &[Row])] = &[("bee", BEE_CMDS)];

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

/// The `bee` package.

const BEE_CMDS: &[Row] = &[
    (
        "bee::encodeString",
        Arity::exact(1),
        &["bee::encodeString string"],
        "Returns the bee-encoding of the string.",
    ),
    (
        "bee::encodeNumber",
        Arity::exact(1),
        &["bee::encodeNumber integer"],
        "Returns the bee-encoding of the integer number.",
    ),
    (
        "bee::encodeList",
        Arity::exact(1),
        &["bee::encodeList list"],
        "Takes a list of bee-encoded values and returns the bee-encoding of the list.",
    ),
    (
        "bee::encodeDict",
        Arity::exact(1),
        &["bee::encodeDict dict"],
        "Takes a dictionary list of string keys and bee-encoded values and returns the bee-encoding of the list.",
    ),
    (
        "bee::decodeCancel",
        Arity::exact(1),
        &["bee::decodeCancel token"],
        "This command cancels the decoder set up by ::bee::decodeChannel and represented by the handle token.",
    ),
    (
        "bee::decodePush",
        Arity::exact(2),
        &["bee::decodePush token string"],
        "This command appends the string to the internal decoder buffer.",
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
