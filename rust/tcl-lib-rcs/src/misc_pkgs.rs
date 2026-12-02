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

/// The `rcs` package.

const RCS_CMDS: &[Row] = &[
    (
        "rcs::text2dict",
        Arity::exact(1),
        &["rcs::text2dict text"],
        "Converts the argument text into a dictionary containing and representing the same text in an indexed form and.",
    ),
    (
        "rcs::dict2text",
        Arity::exact(1),
        &["rcs::dict2text dict"],
        "This command provides the complementary operation to ::rcs::text2dict.",
    ),
    (
        "rcs::file2dict",
        Arity::exact(1),
        &["rcs::file2dict filename"],
        "This command is identical to ::rcs::text2dict, except that it reads the text to convert from the file with path.",
    ),
    (
        "rcs::dict2file",
        Arity::exact(2),
        &["rcs::dict2file filename dict"],
        "This command is identical to ::rcs::2dict2text, except that it stores the resulting text in the file with path.",
    ),
    (
        "rcs::decodeRcsPatch",
        Arity::exact(1),
        &["rcs::decodeRcsPatch text"],
        "Converts the text argument into a patch command list (PCL) as specified in the section {RCS PATCH COMMAND LIST}.",
    ),
    (
        "rcs::encodeRcsPatch",
        Arity::exact(1),
        &["rcs::encodeRcsPatch pcmds"],
        "This command provides the complementary operation to ::rcs::decodeRcsPatch.",
    ),
    (
        "rcs::applyRcsPatch",
        Arity::exact(2),
        &["rcs::applyRcsPatch text pcmds"],
        "This operation applies a patch in the form of a PCL to a text given in the form of a dictionary and returns the.",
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
    specs.extend(rows("rcs", RCS_CMDS));
    specs
}
