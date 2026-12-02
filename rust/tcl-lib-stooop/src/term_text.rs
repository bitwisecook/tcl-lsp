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

/// The `stooop` package.

//
// `stooop::class` is not here — it carries a structural definition body
// (member `proc` definitions), so it has a dedicated spec in
// `stooop__class.rs` (the flat `Row` table can't express arg roles).
const STOOOP_CMDS: &[Row] = &[
    (
        "stooop::new",
        Arity::at_least(1),
        &["stooop::new class"],
        "This command is used to create an object.",
    ),
    (
        "stooop::delete",
        Arity::at_least(1),
        &["stooop::delete object"],
        "This command is used to delete one or several objects.",
    ),
    (
        "stooop::virtual",
        Arity::at_least(1),
        &["stooop::virtual proc name {this }"],
        "The virtual specifier may be used on member procedures to achieve dynamic binding.",
    ),
    (
        "stooop::classof",
        Arity::exact(1),
        &["stooop::classof object"],
        "This command returns the class of the existing object passed as single parameter.",
    ),
    (
        "stooop::printObjects",
        Arity::at_least(0),
        &["stooop::printObjects"],
        "Prints an ordered list of existing objects, in creation order, oldest first.",
    ),
    (
        "stooop::record",
        Arity::exact(0),
        &["stooop::record"],
        "When invoked, a snapshot of all existing stooop objects is taken.",
    ),
    (
        "stooop::report",
        Arity::at_least(0),
        &["stooop::report"],
        "Prints the created and deleted objects since the ::stooop::record procedure was invoked last.",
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
    specs.extend(rows("stooop", STOOOP_CMDS));
    specs
}
