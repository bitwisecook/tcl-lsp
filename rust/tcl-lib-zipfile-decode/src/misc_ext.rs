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

const GROUPS: &[(&str, &[Row])] = &[("zipfile::decode", ZIPFILE__DECODE_CMDS)];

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

/// The `zipfile::decode` package.

const ZIPFILE__DECODE_CMDS: &[Row] = &[
    (
        "zipfile::decode::archive",
        Arity::exact(0),
        &["zipfile::decode::archive"],
        "This command decodes the last opened (and not yet closed) zip archive file.",
    ),
    (
        "zipfile::decode::close",
        Arity::exact(0),
        &["zipfile::decode::close"],
        "This command releases all state associated with the last call of ::zipfile::decode::open.",
    ),
    (
        "zipfile::decode::comment",
        Arity::exact(1),
        &["zipfile::decode::comment adict"],
        "This command takes a dictionary describing the currently open zip archive file, as returned by ::zipfile::decode:",
    ),
    (
        "zipfile::decode::content",
        Arity::exact(1),
        &["zipfile::decode::content archive"],
        "This is a convenience command which decodes the specified zip archive file and returns the list of paths found in",
    ),
    (
        "zipfile::decode::copyfile",
        Arity::exact(3),
        &["zipfile::decode::copyfile adict path dst"],
        "This command takes a dictionary describing the currently open zip archive file, as returned by ::zipfile::decode:",
    ),
    (
        "zipfile::decode::files",
        Arity::exact(1),
        &["zipfile::decode::files adict"],
        "This command takes a dictionary describing the currently open zip archive file, as returned by ::zipfile::decode:",
    ),
    (
        "zipfile::decode::getfile",
        Arity::exact(2),
        &["zipfile::decode::getfile zdict path"],
        "This command takes a dictionary describing the currently open zip archive file, as returned by ::zipfile::decode:",
    ),
    (
        "zipfile::decode::hasfile",
        Arity::exact(2),
        &["zipfile::decode::hasfile adict path"],
        "This command takes a dictionary describing the currently open zip archive file, as returned by ::zipfile::decode:",
    ),
    (
        "zipfile::decode::filesize",
        Arity::exact(2),
        &["zipfile::decode::filesize zdict path"],
        "This command takes a dictionary describing the currently open zip archive file, as returned by ::zipfile::decode:",
    ),
    (
        "zipfile::decode::filecomment",
        Arity::exact(2),
        &["zipfile::decode::filecomment zdict path"],
        "This command takes a dictionary describing the currently open zip archive file, as returned by ::zipfile::decode:",
    ),
    (
        "zipfile::decode::iszip",
        Arity::exact(1),
        &["zipfile::decode::iszip archive"],
        "This command takes the path of a presumed zip archive file and returns a boolean flag as the result of the comman",
    ),
    (
        "zipfile::decode::open",
        Arity::exact(1),
        &["zipfile::decode::open archive"],
        "This command takes the path of a zip archive file and prepares it for decoding.",
    ),
    (
        "zipfile::decode::unzip",
        Arity::exact(2),
        &["zipfile::decode::unzip adict dstdir"],
        "This command takes a dictionary describing the currently open zip archive file, as returned by ::zipfile::decode:",
    ),
    (
        "zipfile::decode::unzipfile",
        Arity::exact(2),
        &["zipfile::decode::unzipfile archive dstdir"],
        "This is a convenience command which unpacks the specified zip archive file in the given destination directory dst",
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
