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

/// The `units::*` commands.

const UNITS_CMDS: &[Row] = &[
    (
        "units::convert",
        Arity::exact(2),
        &["units::convert value targetUnits"],
        "Convert a value string into a number scaled to the target units.",
        false,
    ),
    (
        "units::reduce",
        Arity::exact(1),
        &["units::reduce unitString"],
        "Reduce a unit string to a scale factor and its base units.",
        false,
    ),
    (
        "units::new",
        Arity::exact(2),
        &["units::new name baseUnits"],
        "Define a new named unit in terms of existing units.",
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
        "units",
        UNITS_CMDS,
        SemanticsDeclaration::Declared(&tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED),
    ));
    specs
}
