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

const GROUPS: &[(&str, &[Row])] = &[("grammar::me::cpu::gasm", GRAMMAR__ME__CPU__GASM_CMDS)];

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

/// The `grammar::me::cpu::gasm` package.

const GRAMMAR__ME__CPU__GASM_CMDS: &[Row] = &[
    (
        "grammar::me::cpu::gasm::done",
        Arity::exact(1),
        &["grammar::me::cpu::gasm::done --> t"],
        "This command finalizes the creation of an instruction sequence and then clears the state of the assembler.",
    ),
    (
        "grammar::me::cpu::gasm::state",
        Arity::exact(0),
        &["grammar::me::cpu::gasm::state"],
        "This command returns the current state of the assembler.",
    ),
    (
        "grammar::me::cpu::gasm::lift",
        Arity::exact(3),
        &["grammar::me::cpu::gasm::lift t dst = src"],
        "This command operates on the tree t.",
    ),
    (
        "grammar::me::cpu::gasm::Inline",
        Arity::exact(3),
        &["grammar::me::cpu::gasm::Inline t node label"],
        "This command links an instruction sequence created by an earlier begin/done pair into the current instruction seq",
    ),
    (
        "grammar::me::cpu::gasm::Bra",
        Arity::exact(0),
        &["grammar::me::cpu::gasm::Bra"],
        "This is a convenience command to create a .BRA pseudo-instruction.",
    ),
    (
        "grammar::me::cpu::gasm::Nop",
        Arity::exact(1),
        &["grammar::me::cpu::gasm::Nop text"],
        "This is a convenience command to create a .NOP pseudo-instruction.",
    ),
    (
        "grammar::me::cpu::gasm::Note",
        Arity::exact(1),
        &["grammar::me::cpu::gasm::Note text"],
        "This is a convenience command to create a .C pseudo-instruction, i.e.",
    ),
    (
        "grammar::me::cpu::gasm::Jmp",
        Arity::exact(1),
        &["grammar::me::cpu::gasm::Jmp label"],
        "This command creates an arc from the anchor to the instruction labeled with label, and tags with the the current ",
    ),
    (
        "grammar::me::cpu::gasm::Exit",
        Arity::exact(0),
        &["grammar::me::cpu::gasm::Exit"],
        "This command creates an arc from the anchor to one of the exit instructions, based on the operation mode (see ::g",
    ),
    (
        "grammar::me::cpu::gasm::Who",
        Arity::exact(1),
        &["grammar::me::cpu::gasm::Who label"],
        "This command returns a reference to the instruction labeled with label.",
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
