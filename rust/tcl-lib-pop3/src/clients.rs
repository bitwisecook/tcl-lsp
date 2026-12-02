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

/// The `pop3` package.

const POP3_CMDS: &[Row] = &[
    (
        "pop3::open",
        Arity::at_least(1),
        &["pop3::open {host username password}"],
        "Open a socket connection to the server specified by host, transmit the username and password as login information.",
    ),
    (
        "pop3::config",
        Arity::exact(1),
        &["pop3::config chan"],
        "Returns the configuration of the pop3 connection identified by the channel handle chan as a serialized array.",
    ),
    (
        "pop3::status",
        Arity::exact(1),
        &["pop3::status chan"],
        "Query the server for the status of the mail spool.",
    ),
    (
        "pop3::last",
        Arity::exact(1),
        &["pop3::last chan"],
        "Query the server for the last email message read from the spool.",
    ),
    (
        "pop3::retrieve",
        Arity::at_least(1),
        &["pop3::retrieve {chan startIndex}"],
        "Retrieve a range of messages from the server.",
    ),
    (
        "pop3::delete",
        Arity::at_least(1),
        &["pop3::delete {chan startIndex}"],
        "Delete a range of messages from the server.",
    ),
    (
        "pop3::list",
        Arity::at_least(1),
        &["pop3::list chan"],
        "Returns the scan listing of the mailbox.",
    ),
    (
        "pop3::top",
        Arity::exact(3),
        &["pop3::top chan msg n"],
        "Optional POP3 command, not all servers may support this.",
    ),
    (
        "pop3::uidl",
        Arity::at_least(1),
        &["pop3::uidl chan"],
        "Optional POP3 command, not all servers may support this.",
    ),
    (
        "pop3::capa",
        Arity::exact(1),
        &["pop3::capa chan"],
        "Optional POP3 command, not all servers may support this.",
    ),
    (
        "pop3::close",
        Arity::exact(1),
        &["pop3::close chan"],
        "Gracefully close the connect after sending a POP3 QUIT command down the socket.",
    ),
];

/// Command-prefix callback positions for commands in the flat [`Row`] tables

/// above (which cannot carry a `command_prefixes` field), applied by name in

/// [`specs`].  Index is relative to the args after the command name.

///

/// Ground truth: the `log` man page pins the message-writer command to

/// `cmd level text` (Exactly(2)); `uevent::bind`'s handler is triggered as

/// `command tag event ?details?` — details is optional, so AtLeast(2).

const PREFIX_OVERRIDES: &[(&str, &[(u8, AppendedArity)])] = &[];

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
    specs.extend(rows("pop3", POP3_CMDS));
    for spec in &mut specs {
        if let Some(&(_, prefixes)) = PREFIX_OVERRIDES.iter().find(|&&(n, _)| n == spec.name) {
            spec.command_prefixes = prefixes;
        }
    }
    specs
}
