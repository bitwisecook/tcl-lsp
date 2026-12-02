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

/// The `term::ansi::code` package.

const ANSI_CODE_CMDS: &[Row] = &[
    (
        "term::ansi::code::esc",
        Arity::exact(1),
        &["term::ansi::code::esc str"],
        "This command returns the argument string, prefixed with the ANSI escape character, 033.",
    ),
    (
        "term::ansi::code::escb",
        Arity::exact(1),
        &["term::ansi::code::escb str"],
        "This command returns the argument string, prefixed with a common ANSI escape sequence, 033[.",
    ),
    (
        "term::ansi::code::define",
        Arity::exact(3),
        &["term::ansi::code::define name escape code"],
        "This command defines a procedure name which returns the control sequence code, beginning with the specified.",
    ),
    (
        "term::ansi::code::const",
        Arity::exact(2),
        &["term::ansi::code::const name code"],
        "This command defines a procedure name which returns the control sequence code.",
    ),
];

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

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows("term::ansi::code", ANSI_CODE_CMDS));
    specs
}
