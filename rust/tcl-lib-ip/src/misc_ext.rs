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

const GROUPS: &[(&str, &[Row])] = &[("ip", IP_CMDS)];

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

/// The `ip` package.

const IP_CMDS: &[Row] = &[
    (
        "ip::distance",
        Arity::exact(2),
        &["ip::distance ipaddr1 ipaddr2"],
        "This command computes the (integer) distance from IPv4 address ipaddr1 to IPv4 address ipaddr2, i.e.",
    ),
    (
        "ip::prefixToNative",
        Arity::exact(1),
        &["ip::prefixToNative prefix"],
        "This command converts the string prefix from dotted form (<ipaddr>/<mask> format) to native (hex) form.",
    ),
    (
        "ip::toInteger",
        Arity::exact(1),
        &["ip::toInteger ipaddr"],
        "This command converts a dotted form ip into an integer number.",
    ),
    (
        "ip::toHex",
        Arity::exact(1),
        &["ip::toHex ipaddr"],
        "This command converts dotted form ip into a hexadecimal number.",
    ),
    (
        "ip::maskToInt",
        Arity::exact(1),
        &["ip::maskToInt ipmask"],
        "This command convert an ipmask in either dotted (255.255.255.0) form or mask length form (24) into an integer num",
    ),
    (
        "ip::ipToLayer2Multicast",
        Arity::exact(1),
        &["ip::ipToLayer2Multicast ipaddr"],
        "This command an converts ipv4 address in dotted form into a layer 2 multicast address, also in dotted form.",
    ),
    (
        "ip::reduceToAggregates",
        Arity::exact(1),
        &["ip::reduceToAggregates prefixlist"],
        "This command finds nets that overlap and filters out the more specific nets.",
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
