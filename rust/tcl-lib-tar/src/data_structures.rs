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

/// The `tar` package.

const TAR_CMDS: &[Row] = &[
    (
        "tar::contents",
        Arity::at_least(1),
        &["tar::contents tarball"],
        "Returns a list of the files contained in tarball.",
    ),
    (
        "tar::stat",
        Arity::at_least(1),
        &["tar::stat tarball file"],
        "Returns a nested dict containing information on the named file in tarball, or all files if none is specified.",
    ),
    (
        "tar::untar",
        Arity::at_least(2),
        &["tar::untar tarball args"],
        "Extracts tarball.",
    ),
    (
        "tar::get",
        Arity::at_least(2),
        &["tar::get tarball fileName"],
        "Returns the contents of fileName from the tarball.",
    ),
    (
        "tar::create",
        Arity::at_least(3),
        &["tar::create tarball files args"],
        "Creates a new tar file containing the files.",
    ),
    (
        "tar::add",
        Arity::at_least(3),
        &["tar::add tarball files args"],
        "Appends files to the end of the existing tarball.",
    ),
    (
        "tar::remove",
        Arity::exact(2),
        &["tar::remove tarball files"],
        "Removes files from the tarball.",
    ),
];

/// Build command specs for a flat package from its table.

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

/// A row in a flat package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let specs = rows("tar", TAR_CMDS);
    specs
}
