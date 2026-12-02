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

/// The `textutil::wcswidth` package.

const TU_WCS_CMDS: &[Row] = &[
    (
        "textutil::wcswidth",
        Arity::exact(1),
        &["textutil::wcswidth string"],
        "Returns the number of character cells taken by the string when printed to the terminal.",
    ),
    (
        "textutil::wcswidth_char",
        Arity::exact(1),
        &["textutil::wcswidth_char char"],
        "Returns the number of character cells taken by the character when printed to the terminal.",
    ),
    (
        "textutil::wcswidth_type",
        Arity::exact(1),
        &["textutil::wcswidth_type char"],
        "Returns the character type of the specified character.",
    ),
];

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

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows("textutil::wcswidth", TU_WCS_CMDS));
    specs
}
