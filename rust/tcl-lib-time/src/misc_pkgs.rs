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

/// The `time` package.

const TIME_CMDS: &[Row] = &[
    (
        "time::gettime",
        Arity::at_least(1),
        &["time::gettime timeserver"],
        "Get the time from timeserver.",
    ),
    (
        "time::getsntp",
        Arity::at_least(1),
        &["time::getsntp timeserver"],
        "Get the time from an SNTP server.",
    ),
    (
        "time::configure",
        Arity::at_least(0),
        &["time::configure"],
        "Called with no arguments this command returns all the current configuration options and values.",
    ),
    (
        "time::cget",
        Arity::exact(1),
        &["time::cget name"],
        "Get the current value for the named configuration option.",
    ),
    (
        "time::unixtime",
        Arity::exact(1),
        &["time::unixtime token"],
        "Format the returned time for the unix epoch.",
    ),
    (
        "time::status",
        Arity::exact(1),
        &["time::status token"],
        "Returns the status flag.",
    ),
    (
        "time::error",
        Arity::exact(1),
        &["time::error token"],
        "Returns the error message provided for requests whose status is error.",
    ),
    (
        "time::reset",
        Arity::at_least(2),
        &["time::reset token"],
        "Reset or cancel the query optionally specfying the reason to record for the error command.",
    ),
    (
        "time::wait",
        Arity::exact(1),
        &["time::wait token"],
        "Wait for a query to complete and return the status upon completion.",
    ),
    (
        "time::cleanup",
        Arity::exact(1),
        &["time::cleanup token"],
        "Remove all state variables associated with the request.",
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
    specs.extend(rows("time", TIME_CMDS));
    specs
}
