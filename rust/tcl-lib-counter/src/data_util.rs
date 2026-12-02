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

/// The `counter::*` commands.

const COUNTER_CMDS: &[Row] = &[
    (
        "counter::init",
        Arity::at_least(1),
        &["counter::init tag args"],
        "Initialise a counter with the given options.",
        true,
    ),
    (
        "counter::count",
        Arity::new(1, 3),
        &["counter::count tag ?delta? ?instance?"],
        "Increment a counter by a delta (default 1).",
        true,
    ),
    (
        "counter::start",
        Arity::exact(2),
        &["counter::start tag instance"],
        "Start a timing interval for a counter instance.",
        true,
    ),
    (
        "counter::stop",
        Arity::exact(2),
        &["counter::stop tag instance"],
        "Stop a timing interval and record the elapsed time.",
        true,
    ),
    (
        "counter::get",
        Arity::at_least(1),
        &["counter::get tag args"],
        "Return a value or statistic held by a counter.",
        false,
    ),
    (
        "counter::exists",
        Arity::exact(1),
        &["counter::exists tag"],
        "Test whether a counter exists.",
        false,
    ),
    (
        "counter::names",
        Arity::exact(0),
        &["counter::names"],
        "List the names of all defined counters.",
        false,
    ),
    (
        "counter::histHtmlDisplay",
        Arity::at_least(1),
        &["counter::histHtmlDisplay tag args"],
        "Render a counter's histogram as HTML.",
        false,
    ),
    (
        "counter::reset",
        Arity::at_least(1),
        &["counter::reset tag args"],
        "Reset a counter to its initial state.",
        true,
    ),
];

/// Build specs for a package from its command table, its pure commands

/// declaring pure.

fn rows(pkg: &'static str, table: &'static [Row], pure: SemanticsDeclaration) -> Vec<CommandSpec> {
    table
        .iter()
        .map(|&(name, arity, synopsis, summary, stateful)| {
            cmd(name, pkg, arity, synopsis, summary, stateful, pure)
        })
        .collect()
}

/// A row in a package's command table: name, arity, synopsis, summary, and

/// whether the command mutates state.

type Row = (
    &'static str,
    Arity,
    &'static [&'static str],
    &'static str,
    bool,
);

/// One command in a flat tcllib package.  `stateful` marks a state-mutating

/// command (file / counter side effects); otherwise the command is pure, and

/// declares pure: why no route evaluates it.

fn cmd(
    name: &'static str,
    pkg: &'static str,
    arity: Arity,
    synopsis: &'static [&'static str],
    summary: &'static str,
    stateful: bool,
    pure: SemanticsDeclaration,
) -> CommandSpec {
    CommandSpec {
        name,
        arity,
        hover: Some(HoverSnippet::brief(summary, synopsis, "tcllib package")),
        side_effects: tcl_registry::knowledge::Knowledge::declared(if stateful {
            STATEFUL
        } else {
            &[]
        }),
        tcllib_package: Some(pkg),
        required_package: Some(pkg),
        semantics: if stateful {
            SemanticsDeclaration::Inherited
        } else {
            pure
        },
        ..CommandSpec::DEFAULT
    }
}

/// Commands that touch persistent state (file handles, counters).

const STATEFUL: &[SideEffect] = &[SideEffect {
    reads: true,
    writes: true,
    ..SideEffect::DEFAULT
}];

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows(
        "counter",
        COUNTER_CMDS,
        SemanticsDeclaration::Declared(&tcl_registry::value_transfer::builtins::STATE_DECIDED),
    ));
    specs
}
