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

/// The `SASL` package.

const SASL_CMDS: &[Row] = &[
    (
        "SASL::new",
        Arity::at_least(1),
        &["SASL::new option value"],
        "Contruct a new SASL context.",
    ),
    (
        "SASL::configure",
        Arity::at_least(1),
        &["SASL::configure option value"],
        "Modify and inspect the SASL context option.",
    ),
    (
        "SASL::step",
        Arity::at_least(2),
        &["SASL::step context challenge"],
        "This is the core procedure for using the SASL framework.",
    ),
    (
        "SASL::response",
        Arity::exact(1),
        &["SASL::response context"],
        "Returns the next response string that should be sent to the server.",
    ),
    (
        "SASL::reset",
        Arity::exact(1),
        &["SASL::reset context"],
        "Re-initialize the SASL context.",
    ),
    (
        "SASL::cleanup",
        Arity::exact(1),
        &["SASL::cleanup context"],
        "Release all resources associated with the SASL context.",
    ),
    (
        "SASL::mechanisms",
        Arity::at_least(0),
        &["SASL::mechanisms"],
        "Returns a list of all the available SASL mechanisms.",
    ),
    (
        "SASL::register",
        Arity::at_least(3),
        &["SASL::register mechanism preference clientproc"],
        "New mechanisms can be added to the package by registering the mechanism name and the implementing procedures.",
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
    specs.extend(rows("SASL", SASL_CMDS));
    specs
}
