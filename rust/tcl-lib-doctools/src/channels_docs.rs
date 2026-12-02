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

/// The `doctools` package-level commands.

const DOCTOOLS_CMDS: &[Row] = &[
    (
        "doctools::new",
        Arity::at_least(1),
        &["doctools::new objectName"],
        "This command creates a new doctools object with an associated Tcl command whose name is objectName.",
    ),
    (
        "doctools::help",
        Arity::exact(0),
        &["doctools::help"],
        "This is a convenience command for applications wishing to provide their user with a short description of the.",
    ),
    (
        "doctools::search",
        Arity::exact(1),
        &["doctools::search path"],
        "Whenever an object created by this the package has to map the name of a format to the file containing the code.",
    ),
];

/// Build command specs whose package is a single shared name.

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
    let specs = rows("doctools", DOCTOOLS_CMDS);
    specs
}
