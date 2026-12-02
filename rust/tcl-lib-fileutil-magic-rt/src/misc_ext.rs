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

const GROUPS: &[(&str, &[Row])] = &[("fileutil::magic::rt", FILEUTIL__MAGIC__RT_CMDS)];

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

/// The `fileutil::magic::rt` package.

const FILEUTIL__MAGIC__RT_CMDS: &[Row] = &[
    (
        "fileutil::magic::rt::new",
        Arity::exact(3),
        &["fileutil::magic::rt::new chan named analyze"],
        "Create a new command which returns one description of the file each time it is called, and a code of break when t",
    ),
    (
        "fileutil::magic::rt::file_start",
        Arity::exact(1),
        &["fileutil::magic::rt::file_start name"],
        "This command marks the start of a magic file when debugging.",
    ),
    (
        "fileutil::magic::rt::emit",
        Arity::exact(1),
        &["fileutil::magic::rt::emit msg"],
        "This command adds the text msg to the result buffer.",
    ),
    (
        "fileutil::magic::rt::O",
        Arity::exact(1),
        &["fileutil::magic::rt::O where"],
        "Produce an offset from where, relative to the cursor one level up.",
    ),
    (
        "fileutil::magic::rt::Nv",
        Arity::exact(4),
        &["fileutil::magic::rt::Nv type offset [ arg compinvert] comp expected"],
        "A limited form of ::fileutile::magic::rt::N that only checks for equality and can't be told to invert the test.",
    ),
    (
        "fileutil::magic::rt::N",
        Arity::exact(7),
        &["fileutil::magic::rt::N type offset testinvert [ arg compinvert] mod mand comp expected"],
        "Fetch the numeric value with type from the absolute location offset, compare it with expected using comp as the c",
    ),
    (
        "fileutil::magic::rt::S",
        Arity::exact(6),
        &["fileutil::magic::rt::S type offset testinvert [ arg mod] mand comp val"],
        "Like ::fileutil::magic::rt::N except that it fetches and compares string types , not numeric data.",
    ),
    (
        "fileutil::magic::rt::L",
        Arity::exact(1),
        &["fileutil::magic::rt::L newlevel"],
        "Sets the current level in the calling context to newlevel.",
    ),
    (
        "fileutil::magic::rt::I",
        Arity::exact(5),
        &["fileutil::magic::rt::I offset it ioi ioo [ arg iir] io"],
        "Calculates an offset based on an initial offset and the provided modifiers.",
    ),
    (
        "fileutil::magic::rt::R",
        Arity::exact(1),
        &["fileutil::magic::rt::R offset"],
        "Given an initial offset, calculates an offset relative to the cursor at the next level up.",
    ),
    (
        "fileutil::magic::rt::U",
        Arity::exact(2),
        &["fileutil::magic::rt::U fileindex name"],
        "Add a level and use a named test script.",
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
