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

/// The `jpeg` package.

const JPEG_CMDS: &[Row] = &[
    (
        "jpeg::isJPEG",
        Arity::exact(1),
        &["jpeg::isJPEG file"],
        "Returns a boolean value indicating if file is a JPEG image.",
    ),
    (
        "jpeg::imageInfo",
        Arity::exact(1),
        &["jpeg::imageInfo file"],
        "Returns a dictionary with keys version, units, xdensity, ydensity, xthumb, and ythumb.",
    ),
    (
        "jpeg::dimensions",
        Arity::exact(1),
        &["jpeg::dimensions file"],
        "Returns the dimensions of the JPEG file as a list of the horizontal and vertical pixel count.",
    ),
    (
        "jpeg::getThumbnail",
        Arity::exact(1),
        &["jpeg::getThumbnail file"],
        "This procedure will return the binary thumbnail image data, if a JPEG thumbnail is included in file, and the.",
    ),
    (
        "jpeg::getExif",
        Arity::at_least(1),
        &["jpeg::getExif file"],
        "Section must be one of main or thumbnail.",
    ),
    (
        "jpeg::getExifFromChannel",
        Arity::at_least(1),
        &["jpeg::getExifFromChannel channel"],
        "This command is as per ::jpeg::getExif except that it uses a previously opened channel.",
    ),
    (
        "jpeg::formatExif",
        Arity::exact(1),
        &["jpeg::formatExif keys"],
        "Takes a list of key-value pairs as returned by getExif and formats many of the values into a more human readable.",
    ),
    (
        "jpeg::exifKeys",
        Arity::exact(0),
        &["jpeg::exifKeys"],
        "Returns a list of the EXIF keys which are currently understood.",
    ),
    (
        "jpeg::removeExif",
        Arity::exact(1),
        &["jpeg::removeExif file"],
        "Removes the Exif data segment from the specified file and replaces it with a standard JFIF segment.",
    ),
    (
        "jpeg::stripJPEG",
        Arity::exact(1),
        &["jpeg::stripJPEG file"],
        "Removes all metadata from the JPEG file leaving only the image.",
    ),
    (
        "jpeg::getComments",
        Arity::exact(1),
        &["jpeg::getComments file"],
        "Returns a list containing all the JPEG comments found in the file.",
    ),
    (
        "jpeg::addComment",
        Arity::at_least(2),
        &["jpeg::addComment file text..."],
        "Adds one or more plain text comments to the JPEG image in file.",
    ),
    (
        "jpeg::removeComments",
        Arity::exact(1),
        &["jpeg::removeComments file"],
        "Removes all comments from the file specified.",
    ),
    (
        "jpeg::replaceComment",
        Arity::exact(2),
        &["jpeg::replaceComment file text"],
        "Replaces the first comment in the file with the new text.",
    ),
    (
        "jpeg::debug",
        Arity::exact(1),
        &["jpeg::debug file"],
        "Prints everything we know about the given file in a nice format.",
    ),
    (
        "jpeg::markers",
        Arity::exact(1),
        &["jpeg::markers channel"],
        "This is an internal helper command, we document it for use by advanced users of the package.",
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
    specs.extend(rows("jpeg", JPEG_CMDS));
    specs
}
