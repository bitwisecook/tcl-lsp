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

/// The `nmea` package.

const NMEA_CMDS: &[Row] = &[
    (
        "nmea::input",
        Arity::exact(1),
        &["nmea::input sentence"],
        "Processes and dispatches the supplied sentence.",
    ),
    (
        "nmea::open_port",
        Arity::at_least(1),
        &["nmea::open_port port speed"],
        "Open the specified COM port and read NMEA sentences when available.",
    ),
    (
        "nmea::close_port",
        Arity::exact(0),
        &["nmea::close_port"],
        "Close the com port connection if one is open.",
    ),
    (
        "nmea::configure_port",
        Arity::exact(1),
        &["nmea::configure_port settings"],
        "Changes the current port settings.",
    ),
    (
        "nmea::open_file",
        Arity::at_least(1),
        &["nmea::open_file file rate"],
        "Open file file and read NMEA sentences, one per line, at the rate specified by rate in milliseconds.",
    ),
    (
        "nmea::close_file",
        Arity::exact(0),
        &["nmea::close_file"],
        "Close the open file if one exists.",
    ),
    (
        "nmea::do_line",
        Arity::exact(0),
        &["nmea::do_line"],
        "If there is a currently open file, this command will read and process a single line from it.",
    ),
    (
        "nmea::rate",
        Arity::exact(0),
        &["nmea::rate"],
        "Sets the rate at which lines are processed from the open file, in milliseconds.",
    ),
    (
        "nmea::log",
        Arity::at_least(0),
        &["nmea::log file"],
        "Starts or stops input logging.",
    ),
    (
        "nmea::checksum",
        Arity::exact(1),
        &["nmea::checksum data"],
        "Returns the checksum of the supplied data.",
    ),
    (
        "nmea::write",
        Arity::exact(2),
        &["nmea::write sentence data"],
        "If there is a currently open port, this command will write the specified sentence and data to the port in proper.",
    ),
    (
        "nmea::event",
        Arity::at_least(1),
        &["nmea::event setence command"],
        "Registers a handler proc for a given NMEA sentence.",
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
    specs.extend(rows("nmea", NMEA_CMDS));
    specs
}
