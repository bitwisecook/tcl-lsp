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

const GROUPS: &[(&str, &[Row])] = &[("page::pluginmgr", PAGE__PLUGINMGR_CMDS)];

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

/// The `page::pluginmgr` package.

const PAGE__PLUGINMGR_CMDS: &[Row] = &[
    (
        "page::pluginmgr::reportvia",
        Arity::exact(1),
        &["page::pluginmgr::reportvia cmd"],
        "This command defines the callback command used by ::page::pluginmgr::report (see below) to report input errors an",
    ),
    (
        "page::pluginmgr::log",
        Arity::exact(1),
        &["page::pluginmgr::log cmd"],
        "This command defines a log callback command to be used by loaded plugins for the reporting of internal errors, wa",
    ),
    (
        "page::pluginmgr::configuration",
        Arity::exact(1),
        &["page::pluginmgr::configuration name"],
        "This command loads the named configuration plugin, retrieves the options encoded in it, and then immediately unlo",
    ),
    (
        "page::pluginmgr::reader",
        Arity::exact(1),
        &["page::pluginmgr::reader name"],
        "This command loads the named reader plugin and initializes it.",
    ),
    (
        "page::pluginmgr::rconfigure",
        Arity::exact(1),
        &["page::pluginmgr::rconfigure dict"],
        "This commands configures the loaded reader plugin.",
    ),
    (
        "page::pluginmgr::rtimeable",
        Arity::exact(0),
        &["page::pluginmgr::rtimeable"],
        "This commands checks if the loaded reader plugin is able to collect timing statistics.",
    ),
    (
        "page::pluginmgr::rtime",
        Arity::exact(0),
        &["page::pluginmgr::rtime"],
        "This command activates the collection of timing statistics in the loaded reader plugin.",
    ),
    (
        "page::pluginmgr::rgettime",
        Arity::exact(0),
        &["page::pluginmgr::rgettime"],
        "This command retrieves the collected timing statistics of the loaded reader plugin after it was executed.",
    ),
    (
        "page::pluginmgr::rhelp",
        Arity::exact(0),
        &["page::pluginmgr::rhelp"],
        "This command retrieves the help string of the loaded reader plugin.",
    ),
    (
        "page::pluginmgr::rlabel",
        Arity::exact(0),
        &["page::pluginmgr::rlabel"],
        "This command retrieves the human-readable name of the loaded reader plugin.",
    ),
    (
        "page::pluginmgr::writer",
        Arity::exact(1),
        &["page::pluginmgr::writer name"],
        "This command loads the named writer plugin and initializes it.",
    ),
    (
        "page::pluginmgr::wconfigure",
        Arity::exact(1),
        &["page::pluginmgr::wconfigure dict"],
        "This commands configures the loaded writer plugin.",
    ),
    (
        "page::pluginmgr::wtimeable",
        Arity::exact(0),
        &["page::pluginmgr::wtimeable"],
        "This commands checks if the loaded writer plugin is able to measure execution times.",
    ),
    (
        "page::pluginmgr::wtime",
        Arity::exact(0),
        &["page::pluginmgr::wtime"],
        "This command activates the collection of timing statistics in the loaded writer plugin.",
    ),
    (
        "page::pluginmgr::wgettime",
        Arity::exact(0),
        &["page::pluginmgr::wgettime"],
        "This command retrieves the collected timing statistics of the loaded writer plugin after it was executed.",
    ),
    (
        "page::pluginmgr::whelp",
        Arity::exact(0),
        &["page::pluginmgr::whelp"],
        "This command retrieves the help string of the loaded writer plugin.",
    ),
    (
        "page::pluginmgr::wlabel",
        Arity::exact(0),
        &["page::pluginmgr::wlabel"],
        "This command retrieves the human-readable name of the loaded writer plugin.",
    ),
    (
        "page::pluginmgr::write",
        Arity::exact(2),
        &["page::pluginmgr::write chan data"],
        "The loaded writer plugin is invoked to generate the output.",
    ),
    (
        "page::pluginmgr::transform",
        Arity::exact(1),
        &["page::pluginmgr::transform name"],
        "This command loads the named transformation plugin and initializes it.",
    ),
    (
        "page::pluginmgr::tconfigure",
        Arity::exact(2),
        &["page::pluginmgr::tconfigure id dict"],
        "This commands configures the identified transformation plugin.",
    ),
    (
        "page::pluginmgr::ttimeable",
        Arity::exact(1),
        &["page::pluginmgr::ttimeable id"],
        "This commands checks if the identified transformation plugin is able to collect timing statistics.",
    ),
    (
        "page::pluginmgr::ttime",
        Arity::exact(1),
        &["page::pluginmgr::ttime id"],
        "This command activates the collection of timing statistics in the identified transformation plugin.",
    ),
    (
        "page::pluginmgr::tgettime",
        Arity::exact(1),
        &["page::pluginmgr::tgettime id"],
        "This command retrieves the collected timing statistics of the identified transformation plugin after it was execu",
    ),
    (
        "page::pluginmgr::thelp",
        Arity::exact(1),
        &["page::pluginmgr::thelp id"],
        "This command retrieves the help string of the identified transformation plugin.",
    ),
    (
        "page::pluginmgr::tlabel",
        Arity::exact(1),
        &["page::pluginmgr::tlabel id"],
        "This command retrieves the human-readable name of the identified transformation plugin.",
    ),
    (
        "page::pluginmgr::transform_do",
        Arity::exact(2),
        &["page::pluginmgr::transform_do id data"],
        "The identified transformation plugin is invoked to process the specified data.",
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
