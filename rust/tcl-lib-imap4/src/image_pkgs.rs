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

/// The `imap4` package.

const IMAP4_CMDS: &[Row] = &[
    (
        "imap4::open",
        Arity::at_least(1),
        &["imap4::open hostname"],
        "Open a new IMAP connection and initalize the handler, the imap communication channel (handler) is returned.",
    ),
    (
        "imap4::starttls",
        Arity::exact(1),
        &["imap4::starttls chan"],
        "Use this when tasked with connecting to an unsecure port which must be changed to a secure port prior to user.",
    ),
    (
        "imap4::login",
        Arity::exact(3),
        &["imap4::login chan user pass"],
        "Login using the IMAP LOGIN command, 0 is returned on successful login.",
    ),
    (
        "imap4::folders",
        Arity::at_least(1),
        &["imap4::folders chan"],
        "Get list of matching folders, 0 is returned on success.",
    ),
    (
        "imap4::select",
        Arity::at_least(1),
        &["imap4::select chan"],
        "Select a mailbox, 0 is returned on success.",
    ),
    (
        "imap4::examine",
        Arity::at_least(1),
        &["imap4::examine chan"],
        "Examines a mailbox, read-only equivalent of ::imap4::select.",
    ),
    (
        "imap4::fetch",
        Arity::at_least(2),
        &["imap4::fetch chan range"],
        "Fetch attributes from messages.",
    ),
    (
        "imap4::noop",
        Arity::exact(1),
        &["imap4::noop chan"],
        "Send NOOP command to server.",
    ),
    (
        "imap4::check",
        Arity::exact(1),
        &["imap4::check chan"],
        "Send CHECK command to server.",
    ),
    (
        "imap4::folderinfo",
        Arity::at_least(1),
        &["imap4::folderinfo chan"],
        "Get information on the recently selected folderlist.",
    ),
    (
        "imap4::msginfo",
        Arity::at_least(2),
        &["imap4::msginfo chan msgid"],
        "Get information (from previously collected using fetch) from a given msgid.",
    ),
    (
        "imap4::mboxinfo",
        Arity::at_least(1),
        &["imap4::mboxinfo chan"],
        "Get information on the currently selected mailbox.",
    ),
    (
        "imap4::isableto",
        Arity::at_least(1),
        &["imap4::isableto chan"],
        "Test for capability.",
    ),
    (
        "imap4::create",
        Arity::exact(2),
        &["imap4::create chan mailbox"],
        "Create a new mailbox.",
    ),
    (
        "imap4::delete",
        Arity::exact(2),
        &["imap4::delete chan mailbox"],
        "Delete a new mailbox.",
    ),
    (
        "imap4::rename",
        Arity::exact(3),
        &["imap4::rename chan oldname newname"],
        "Rename a new mailbox.",
    ),
    (
        "imap4::subscribe",
        Arity::exact(2),
        &["imap4::subscribe chan mailbox"],
        "Subscribe a new mailbox.",
    ),
    (
        "imap4::unsubscribe",
        Arity::exact(2),
        &["imap4::unsubscribe chan mailbox"],
        "Unsubscribe a new mailbox.",
    ),
    (
        "imap4::search",
        Arity::at_least(2),
        &["imap4::search chan expr"],
        "Search for mails matching search criterions, 0 is returned on success.",
    ),
    (
        "imap4::close",
        Arity::exact(1),
        &["imap4::close chan"],
        "Close the mailbox.",
    ),
    (
        "imap4::cleanup",
        Arity::exact(1),
        &["imap4::cleanup chan"],
        "Destroy an IMAP connection and free the used space.",
    ),
    (
        "imap4::debugmode",
        Arity::at_least(1),
        &["imap4::debugmode chan"],
        "Switch client into command line debug mode.",
    ),
    (
        "imap4::store",
        Arity::exact(4),
        &["imap4::store chan range data flaglist"],
        "Alters data associated with a message in the selected mailbox.",
    ),
    (
        "imap4::expunge",
        Arity::exact(1),
        &["imap4::expunge chan"],
        "Permanently removes all messages that have the Deleted flag set from the currently selected mailbox, without the.",
    ),
    (
        "imap4::copy",
        Arity::exact(3),
        &["imap4::copy chan msgid mailbox"],
        "Copies the specified message (identified by its message number) to the named mailbox, i.e.",
    ),
    (
        "imap4::logout",
        Arity::exact(1),
        &["imap4::logout chan"],
        "Informs the server that the client is done with the connection and closes the network connection.",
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
    specs.extend(rows("imap4", IMAP4_CMDS));
    specs
}
