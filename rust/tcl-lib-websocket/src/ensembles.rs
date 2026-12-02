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

/// The flat `websocket` package.

const WEBSOCKET_CMDS: &[Row] = &[
    (
        "websocket::open",
        Arity::at_least(2),
        &["websocket::open url handler"],
        "This command is used in clients to open a WebSocket to a remote websocket-enabled HTTP server.",
    ),
    (
        "websocket::send",
        Arity::at_least(2),
        &["websocket::send sock type"],
        "This command will send a fragment or a control message to the remote end of the WebSocket identified by sock.",
    ),
    (
        "websocket::server",
        Arity::exact(1),
        &["websocket::server sock"],
        "This command registers the (accept) socket sock as the identifier fo an HTTP server that is capable of doing.",
    ),
    (
        "websocket::live",
        Arity::at_least(3),
        &["websocket::live sock path cb"],
        "This procedure registers callbacks that will be performed on a WebSocket compliant server registered with.",
    ),
    (
        "websocket::test",
        Arity::at_least(3),
        &["websocket::test srvSock cliSock path"],
        "This procedure will test if the connection from an incoming client on socket cliSock and on the path path is the.",
    ),
    (
        "websocket::upgrade",
        Arity::exact(1),
        &["websocket::upgrade sock"],
        "Upgrade the socket sock that had been deemed by ::websocket::test to be a WebSocket connection request to a true.",
    ),
    (
        "websocket::takeover",
        Arity::at_least(2),
        &["websocket::takeover sock handler"],
        "Take over the existing opened socket sock to implement sending and receiving WebSocket framing on top of the.",
    ),
    (
        "websocket::conninfo",
        Arity::exact(2),
        &["websocket::conninfo sock what"],
        "Provides callers with some introspection facilities in order to get some semi-internal information about an.",
    ),
    (
        "websocket::find",
        Arity::at_least(0),
        &["websocket::find"],
        "Look among existing websocket connections for the ones that match the hostname and port number filters passed as.",
    ),
    (
        "websocket::configure",
        Arity::at_least(2),
        &["websocket::configure sock args"],
        "This command takes a number of dash-led options (and their values) to configure the behaviour of an existing.",
    ),
    (
        "websocket::loglevel",
        Arity::at_least(0),
        &["websocket::loglevel"],
        "Set or query the log level of the library, which defaults to error.",
    ),
    (
        "websocket::close",
        Arity::at_least(1),
        &["websocket::close sock"],
        "Gracefully close a websocket that was directly or indirectly passed to ::websocket::takeover.",
    ),
];

/// A row in the flat `websocket` table: name, arity, synopsis, summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(
        WEBSOCKET_CMDS
            .iter()
            .map(|&(name, arity, synopsis, summary)| CommandSpec {
                name,
                arity,
                hover: Some(HoverSnippet::brief(
                    summary,
                    synopsis,
                    "tcllib websocket package",
                )),
                tcllib_package: Some("websocket"),
                required_package: Some("websocket"),
                ..CommandSpec::DEFAULT
            }),
    );
    specs
}
