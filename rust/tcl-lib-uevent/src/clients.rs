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

/// Command-prefix callback positions for commands in the flat [`Row`] tables

/// above (which cannot carry a `command_prefixes` field), applied by name in

/// [`specs`].  Index is relative to the args after the command name.

///

/// Ground truth: the `log` man page pins the message-writer command to

/// `cmd level text` (Exactly(2)); `uevent::bind`'s handler is triggered as

/// `command tag event ?details?` — details is optional, so AtLeast(2).

const PREFIX_OVERRIDES: &[(&str, &[(u8, AppendedArity)])] =
    &[("uevent::bind", &[(2, AppendedArity::AtLeast(2))])];

/// The `uevent` package.

const UEVENT_CMDS: &[Row] = &[
    (
        "uevent::bind",
        Arity::exact(3),
        &["uevent::bind tag event command"],
        "Using this command registers the command prefix to be triggered when the event occurs for the tag.",
    ),
    (
        "uevent::unbind",
        Arity::exact(1),
        &["uevent::unbind token"],
        "This command releases the event binding represented by the token.",
    ),
    (
        "uevent::generate",
        Arity::at_least(2),
        &["uevent::generate tag event"],
        "This command generates an event for the tag, triggering all commands bound to that combination.",
    ),
    (
        "uevent::list",
        Arity::at_least(0),
        &["uevent::list"],
        "In this form the command returns a list containing the names of all tags which have events with commands bound to.",
    ),
    (
        "uevent::watch::tag::add",
        Arity::exact(2),
        &["uevent::watch::tag::add pattern command"],
        "This command sets up a sort of reverse events.",
    ),
    (
        "uevent::watch::tag::remove",
        Arity::exact(1),
        &["uevent::watch::tag::remove token"],
        "This command removes a watcher for (un)bind events on tags.",
    ),
    (
        "uevent::watch::event::add",
        Arity::exact(3),
        &["uevent::watch::event::add tag_pattern event_pattern command"],
        "This command sets up a sort of reverse events.",
    ),
    (
        "uevent::watch::event::remove",
        Arity::exact(1),
        &["uevent::watch::event::remove token"],
        "This command removes a watcher for (un)bind events on tag/event combinations.",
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
    specs.extend(rows("uevent", UEVENT_CMDS));
    for spec in &mut specs {
        if let Some(&(_, prefixes)) = PREFIX_OVERRIDES.iter().find(|&&(n, _)| n == spec.name) {
            spec.command_prefixes = prefixes;
        }
    }
    specs
}
