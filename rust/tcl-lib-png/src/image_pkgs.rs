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

/// The `png` package.

const PNG_CMDS: &[Row] = &[
    (
        "png::validate",
        Arity::exact(1),
        &["png::validate file"],
        "Returns a value indicating if file is a valid PNG file.",
    ),
    (
        "png::isPNG",
        Arity::exact(1),
        &["png::isPNG file"],
        "Returns a boolean value indicating if the file file starts with a PNG signature.",
    ),
    (
        "png::imageInfo",
        Arity::exact(1),
        &["png::imageInfo file"],
        "Returns a dictionary with keys width, height, depth, color, compression, filter, and interlace.",
    ),
    (
        "png::getTimestamp",
        Arity::exact(1),
        &["png::getTimestamp file"],
        "Returns the epoch time if a timestamp chunk is found in the PNG image contained in the file, otherwise returns.",
    ),
    (
        "png::setTimestamp",
        Arity::exact(2),
        &["png::setTimestamp file time"],
        "Writes a new timestamp to the file, either replacing the old timestamp, or adding one just before the data chunks.",
    ),
    (
        "png::getComments",
        Arity::exact(1),
        &["png::getComments file"],
        "Currently supports only uncompressed comments.",
    ),
    (
        "png::removeComments",
        Arity::exact(1),
        &["png::removeComments file"],
        "Removes all comments from the PNG image in file.",
    ),
    (
        "png::addComment",
        Arity::at_least(3),
        &["png::addComment file keyword text"],
        "Adds a plain text comment to the PNG image in file, just before the first data chunk.",
    ),
    (
        "png::getPixelDimension",
        Arity::exact(1),
        &["png::getPixelDimension file"],
        "Returns a dictionary with keys ppux, ppuy and unit if the information is present.",
    ),
    (
        "png::image",
        Arity::exact(1),
        &["png::image file"],
        "Given a PNG file returns the image in the list of scanlines format used by Tk_GetColor.",
    ),
    (
        "png::write",
        Arity::exact(2),
        &["png::write file data"],
        "Takes a list of scanlines in the Tk_GetColor format and writes the represented image to file.",
    ),
];

/// Build (non-pure) command specs for a package from its table.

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

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows("png", PNG_CMDS));
    specs
}
