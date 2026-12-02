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

const GROUPS: &[(&str, &[Row])] = &[("nettool", NETTOOL_CMDS)];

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

/// The `nettool` package.

const NETTOOL_CMDS: &[Row] = &[
    (
        "cat",
        Arity::exact(1),
        &["cat filename"],
        "Dump the contents of a file as a result.",
    ),
    (
        "nettool::allocate_port",
        Arity::exact(1),
        &["nettool::allocate_port startingport"],
        "Attempt to allocate startingport, or, if busy, advance the port number sequentially until a free port is found, a",
    ),
    (
        "nettool::arp_table",
        Arity::exact(0),
        &["nettool::arp_table"],
        "Dump the contents of this computer's Address Resolution Protocol (ARP) table.",
    ),
    (
        "nettool::broadcast_list",
        Arity::exact(0),
        &["nettool::broadcast_list"],
        "Returns a list of broadcast addresses (suitable for UDP multicast) that this computer is associated with.",
    ),
    (
        "nettool::cpuinfo",
        Arity::at_least(1),
        &["nettool::cpuinfo args"],
        "If no arguments are given, return a key/value list describing the CPU of the present machine.",
    ),
    (
        "nettool::find_port",
        Arity::exact(1),
        &["nettool::find_port startingport"],
        "Return startingport if it is available, or the next free port after startingport.",
    ),
    (
        "nettool::network_list",
        Arity::exact(0),
        &["nettool::network_list"],
        "Return a list of networks associated with this computer.",
    ),
    (
        "nettool::status",
        Arity::exact(0),
        &["nettool::status"],
        "Return a key/value list describing the status of the computer.",
    ),
    (
        "nettool::user_data_root",
        Arity::exact(1),
        &["nettool::user_data_root appname"],
        "Return a fully qualified path to a folder where appname should store it's data.",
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
