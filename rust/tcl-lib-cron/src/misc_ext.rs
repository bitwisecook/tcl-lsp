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

const GROUPS: &[(&str, &[Row])] = &[("cron", CRON_CMDS)];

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

/// The `cron` package.

const CRON_CMDS: &[Row] = &[
    (
        "cron::at",
        Arity::new(2, 3),
        &["cron::at ?processname? timecode command"],
        "This command registers a command to be called at the time specified by timecode.",
    ),
    (
        "cron::cancel",
        Arity::exact(1),
        &["cron::cancel processname"],
        "This command unregisters the process processname and cancels any pending commands.",
    ),
    (
        "cron::every",
        Arity::exact(3),
        &["cron::every processname frequency command"],
        "This command registers a command to be called at the interval of frequency.",
    ),
    (
        "cron::in",
        Arity::new(2, 3),
        &["cron::in ?processname? timecode command"],
        "This command registers a command to be called after a delay of time specified by timecode.",
    ),
    (
        "cron::object_coroutine",
        Arity::new(2, 3),
        &["cron::object_coroutine object coroutine ?info?"],
        "This command registers a coroutine, associated with object to be called given the parameters of info.",
    ),
    (
        "cron::sleep",
        Arity::exact(1),
        &["cron::sleep milliseconds"],
        "When run within a coroutine, this command will register the coroutine for a callback at the appointed time, and i",
    ),
    (
        "cron::wake",
        Arity::new(0, 1),
        &["cron::wake ?who?"],
        "Wake up cron, and arrange for its event loop to be run during the next Idle cycle.",
    ),
    (
        "cron::clock_step",
        Arity::exact(1),
        &["cron::clock_step milliseconds"],
        "Return a clock time absolute to the epoch which falls on the next border between one second and the next for the ",
    ),
    (
        "cron::clock_delay",
        Arity::exact(1),
        &["cron::clock_delay milliseconds"],
        "Return a clock time absolute to the epoch which falls on the next border between one second and the next millisec",
    ),
    (
        "cron::clock_sleep",
        Arity::new(1, 2),
        &["cron::clock_sleep seconds ?offset?"],
        "Return a clock time absolute to the epoch which falls exactly seconds in the future.",
    ),
    (
        "cron::clock_set",
        Arity::exact(1),
        &["cron::clock_set newtime"],
        "Sets the internal clock for cron.",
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
