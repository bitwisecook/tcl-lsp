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

/// The `ftp` package.

const FTP_CMDS: &[Row] = &[
    (
        "ftp::Open",
        Arity::at_least(3),
        &["ftp::Open server user passwd"],
        "This command is used to start a FTP session by establishing a control connection to the FTP server.",
    ),
    (
        "ftp::Close",
        Arity::exact(1),
        &["ftp::Close handle"],
        "This command terminates the specified ftp session.",
    ),
    (
        "ftp::Cd",
        Arity::exact(2),
        &["ftp::Cd handle directory"],
        "This command changes the current working directory on the ftp server to a specified target directory.",
    ),
    (
        "ftp::Pwd",
        Arity::exact(1),
        &["ftp::Pwd handle"],
        "This command returns the complete path of the current working directory on the ftp server, or an empty string in.",
    ),
    (
        "ftp::Type",
        Arity::at_least(1),
        &["ftp::Type handle"],
        "This command sets the ftp file transfer type to either ascii, binary, or tenex.",
    ),
    (
        "ftp::List",
        Arity::at_least(1),
        &["ftp::List handle"],
        "This command returns a human-readable list of files.",
    ),
    (
        "ftp::NList",
        Arity::at_least(1),
        &["ftp::NList handle"],
        "This command has the same behavior as the ::ftp::List command, except that it only retrieves an abbreviated.",
    ),
    (
        "ftp::FileSize",
        Arity::exact(2),
        &["ftp::FileSize handle file"],
        "This command returns the size of the specified file on the ftp server.",
    ),
    (
        "ftp::ModTime",
        Arity::exact(2),
        &["ftp::ModTime handle file"],
        "This command retrieves the time of the last modification of the file on the ftp server as a system dependent.",
    ),
    (
        "ftp::Delete",
        Arity::exact(2),
        &["ftp::Delete handle file"],
        "This command deletes the specified file on the ftp server.",
    ),
    (
        "ftp::Rename",
        Arity::exact(3),
        &["ftp::Rename handle from to"],
        "This command renames the file from in the current directory of the ftp server to the specified new file name to.",
    ),
    (
        "ftp::Put",
        Arity::at_least(4),
        &["ftp::Put handle (local | -data data | -channel chan)"],
        "This command transfers a local file local to a remote file remote on the ftp server.",
    ),
    (
        "ftp::Append",
        Arity::at_least(4),
        &["ftp::Append handle (local | -data data | -channel chan)"],
        "This command behaves like ::ftp::Puts, but appends the transfered information to the remote file.",
    ),
    (
        "ftp::Get",
        Arity::at_least(2),
        &["ftp::Get handle remote ("],
        "This command retrieves a remote file remote on the ftp server and stores its contents into the local file local.",
    ),
    (
        "ftp::Reget",
        Arity::at_least(2),
        &["ftp::Reget handle remote"],
        "This command behaves like ::ftp::Get, except that if local file local exists and is smaller than remote file.",
    ),
    (
        "ftp::Newer",
        Arity::at_least(2),
        &["ftp::Newer handle remote"],
        "This command behaves like ::ftp::Get, except that it retrieves the remote file only if the modification time of.",
    ),
    (
        "ftp::MkDir",
        Arity::exact(2),
        &["ftp::MkDir handle directory"],
        "This command creates the specified directory on the ftp server.",
    ),
    (
        "ftp::RmDir",
        Arity::exact(2),
        &["ftp::RmDir handle directory"],
        "This command removes the specified directory on the ftp server.",
    ),
    (
        "ftp::Quote",
        Arity::at_least(4),
        &["ftp::Quote handle arg1 arg2 ..."],
        "This command is used to send an arbitrary ftp command to the server.",
    ),
    (
        "ftp::DisplayMsg",
        Arity::at_least(2),
        &["ftp::DisplayMsg handle msg"],
        "This command is used by the package itself to show the different messages from the ftp sessions.",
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
    specs.extend(rows("ftp", FTP_CMDS));
    for spec in &mut specs {
        if let Some(&(_, prefixes)) = PREFIX_OVERRIDES.iter().find(|&&(n, _)| n == spec.name) {
            spec.command_prefixes = prefixes;
        }
    }
    specs
}
