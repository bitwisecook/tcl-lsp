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

/// The `log` package.

const LOG_CMDS: &[Row] = &[
    (
        "log::levels",
        Arity::exact(0),
        &["log::levels"],
        "Returns the names of all known levels, in alphabetical order.",
    ),
    (
        "log::lv2longform",
        Arity::exact(1),
        &["log::lv2longform level"],
        "Converts any unique abbreviation of a level name to the full level name.",
    ),
    (
        "log::lv2color",
        Arity::exact(1),
        &["log::lv2color level"],
        "Converts any level name including unique abbreviations to the corresponding color.",
    ),
    (
        "log::lv2priority",
        Arity::exact(1),
        &["log::lv2priority level"],
        "Converts any level name including unique abbreviations to the corresponding priority.",
    ),
    (
        "log::lv2cmd",
        Arity::exact(1),
        &["log::lv2cmd level"],
        "Converts any level name including unique abbreviations to the command prefix used to write messages with that.",
    ),
    (
        "log::lv2channel",
        Arity::exact(1),
        &["log::lv2channel level"],
        "Converts any level name including unique abbreviations to the channel used by ::log::Puts to write messages with.",
    ),
    (
        "log::lvCompare",
        Arity::exact(2),
        &["log::lvCompare level1 level2"],
        "Compares two levels (including unique abbreviations) with respect to their priority.",
    ),
    (
        "log::lvSuppress",
        Arity::new(1, 2),
        &["log::lvSuppress level ?suppress?"],
        "(Un)suppresses the output of messages having the specified level.",
    ),
    (
        "log::lvSuppressLE",
        Arity::new(1, 2),
        &["log::lvSuppressLE level ?suppress?"],
        "(Un)suppresses the output of messages having the specified level or one of lesser priority.",
    ),
    (
        "log::lvIsSuppressed",
        Arity::exact(1),
        &["log::lvIsSuppressed level"],
        "Asks the package whether the specified level is currently suppressed.",
    ),
    (
        "log::lvCmd",
        Arity::exact(2),
        &["log::lvCmd level cmd"],
        "Defines for the specified level with which command to write the messages having this level.",
    ),
    (
        "log::lvCmdForall",
        Arity::exact(1),
        &["log::lvCmdForall cmd"],
        "Defines for all known levels with which command to write the messages having this level.",
    ),
    (
        "log::lvChannel",
        Arity::exact(2),
        &["log::lvChannel level chan"],
        "Defines for the specified level into which channel ::log::Puts (the standard command) shall write the messages.",
    ),
    (
        "log::lvChannelForall",
        Arity::exact(1),
        &["log::lvChannelForall chan"],
        "Defines for all known levels with which which channel ::log::Puts (the standard command) shall write the messages.",
    ),
    (
        "log::lvColor",
        Arity::exact(2),
        &["log::lvColor level color"],
        "Defines for the specified level the color to return for it in a call to ::log::lv2color.",
    ),
    (
        "log::lvColorForall",
        Arity::exact(1),
        &["log::lvColorForall color"],
        "Defines for all known levels the color to return for it in a call to ::log::lv2color.",
    ),
    (
        "log::log",
        Arity::exact(2),
        &["log::log level text"],
        "Log a message according to the specifications for commands, channels and suppression.",
    ),
    (
        "log::logarray",
        Arity::at_least(2),
        &["log::logarray level arrayvar"],
        "Like ::log::log, but logs the contents of the specified array variable arrayvar, possibly restricted to entries.",
    ),
    (
        "log::loghex",
        Arity::exact(3),
        &["log::loghex level text data"],
        "Like ::log::log, but assumes that data contains binary data.",
    ),
    (
        "log::logsubst",
        Arity::exact(2),
        &["log::logsubst level msg"],
        "Like ::log::log, but msg may contain substitutions and variable references, which are evaluated in the caller.",
    ),
    (
        "log::logMsg",
        Arity::exact(1),
        &["log::logMsg text"],
        "Convenience wrapper around ::log::log.",
    ),
    (
        "log::logError",
        Arity::exact(1),
        &["log::logError text"],
        "Convenience wrapper around ::log::log.",
    ),
    (
        "log::Puts",
        Arity::exact(2),
        &["log::Puts level text"],
        "The standard log command, it writes messages and their levels to user-specified channels.",
    ),
];

/// Command-prefix callback positions for commands in the flat [`Row`] tables

/// above (which cannot carry a `command_prefixes` field), applied by name in

/// [`specs`].  Index is relative to the args after the command name.

///

/// Ground truth: the `log` man page pins the message-writer command to

/// `cmd level text` (Exactly(2)); `uevent::bind`'s handler is triggered as

/// `command tag event ?details?` — details is optional, so AtLeast(2).

const PREFIX_OVERRIDES: &[(&str, &[(u8, AppendedArity)])] = &[
    ("log::lvCmd", &[(1, AppendedArity::Exactly(2))]),
    ("log::lvCmdForall", &[(0, AppendedArity::Exactly(2))]),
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
    specs.extend(rows("log", LOG_CMDS));
    for spec in &mut specs {
        if let Some(&(_, prefixes)) = PREFIX_OVERRIDES.iter().find(|&&(n, _)| n == spec.name) {
            spec.command_prefixes = prefixes;
        }
    }
    specs
}
