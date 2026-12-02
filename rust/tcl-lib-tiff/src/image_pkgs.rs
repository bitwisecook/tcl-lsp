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

/// The `tiff` package.

const TIFF_CMDS: &[Row] = &[
    (
        "tiff::isTIFF",
        Arity::exact(1),
        &["tiff::isTIFF file"],
        "Returns a boolean value indicating if file is a TIFF image.",
    ),
    (
        "tiff::byteOrder",
        Arity::exact(1),
        &["tiff::byteOrder file"],
        "Returns either big or little.",
    ),
    (
        "tiff::numImages",
        Arity::exact(1),
        &["tiff::numImages file"],
        "Returns the number of images in file.",
    ),
    (
        "tiff::dimensions",
        Arity::at_least(1),
        &["tiff::dimensions file image"],
        "Returns the dimensions of image number image in file as a list of the horizontal and vertical pixel count.",
    ),
    (
        "tiff::imageInfo",
        Arity::at_least(1),
        &["tiff::imageInfo file image"],
        "Returns a dictionary with keys ImageWidth, ImageLength, BitsPerSample, Compression, PhotometricInterpretation.",
    ),
    (
        "tiff::entries",
        Arity::at_least(1),
        &["tiff::entries file image"],
        "Returns a list of all entries in the given file and image in hexadecimal format.",
    ),
    (
        "tiff::getEntry",
        Arity::at_least(2),
        &["tiff::getEntry file entry image"],
        "Returns the value of entry from image image in the TIFF file.",
    ),
    (
        "tiff::addEntry",
        Arity::at_least(2),
        &["tiff::addEntry file entry image"],
        "Adds the specified entries to the image named by image (default 0), or optionally all.",
    ),
    (
        "tiff::deleteEntry",
        Arity::at_least(2),
        &["tiff::deleteEntry file entry image"],
        "Deletes the specified entries from the image named by image (default 0), or optionally all.",
    ),
    (
        "tiff::getImage",
        Arity::at_least(1),
        &["tiff::getImage file image"],
        "Returns the name of a Tk image containing the image at index image from file Throws an error if file is not a.",
    ),
    (
        "tiff::writeImage",
        Arity::at_least(2),
        &["tiff::writeImage image file entry"],
        "Writes the contents of the Tk image image to a tiff file file.",
    ),
    (
        "tiff::nametotag",
        Arity::exact(1),
        &["tiff::nametotag names"],
        "Returns a list with names translated from string to 4 digit format.",
    ),
    (
        "tiff::tagtoname",
        Arity::exact(1),
        &["tiff::tagtoname tags"],
        "Returns a list with tags translated from 4 digit to string format.",
    ),
    (
        "tiff::debug",
        Arity::exact(1),
        &["tiff::debug file"],
        "Prints everything we know about the given file in a nice format.",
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
    specs.extend(rows("tiff", TIFF_CMDS));
    specs
}
