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

const GROUPS: &[(&str, &[Row])] = &[("grammar::me::tcl", GRAMMAR__ME__TCL_CMDS)];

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

/// The `grammar::me::tcl` package.

const GRAMMAR__ME__TCL_CMDS: &[Row] = &[
    (
        "grammar::me::tcl::ict_advance",
        Arity::exact(1),
        &["grammar::me::tcl::ict_advance message"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::ict_match_token",
        Arity::exact(2),
        &["grammar::me::tcl::ict_match_token tok message"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::ict_match_tokrange",
        Arity::exact(3),
        &["grammar::me::tcl::ict_match_tokrange tokbegin tokend message"],
        "If, and only if a token map was specified during initialization then the arguments are the numeric representation",
    ),
    (
        "grammar::me::tcl::ict_match_tokclass",
        Arity::exact(2),
        &["grammar::me::tcl::ict_match_tokclass code message"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::inc_restore",
        Arity::exact(1),
        &["grammar::me::tcl::inc_restore nt"],
        "Instead of taking a branchlabel the command returns a boolean value.",
    ),
    (
        "grammar::me::tcl::inc_save",
        Arity::exact(2),
        &["grammar::me::tcl::inc_save nt startlocation"],
        "The command takes the start location as additional argument, as it is managed on the Tcl stack, and not in the ma",
    ),
    (
        "grammar::me::tcl::iok_ok",
        Arity::exact(0),
        &["grammar::me::tcl::iok_ok"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::iok_fail",
        Arity::exact(0),
        &["grammar::me::tcl::iok_fail"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::iok_negate",
        Arity::exact(0),
        &["grammar::me::tcl::iok_negate"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::icl_get",
        Arity::exact(0),
        &["grammar::me::tcl::icl_get"],
        "This command returns the current location CL in the input.",
    ),
    (
        "grammar::me::tcl::icl_rewind",
        Arity::exact(1),
        &["grammar::me::tcl::icl_rewind oldlocation"],
        "The command takes the location as argument as it comes from the Tcl stack, not the machine state.",
    ),
    (
        "grammar::me::tcl::ier_get",
        Arity::exact(0),
        &["grammar::me::tcl::ier_get"],
        "This command returns the current error state ER.",
    ),
    (
        "grammar::me::tcl::ier_clear",
        Arity::exact(0),
        &["grammar::me::tcl::ier_clear"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::ier_nonterminal",
        Arity::exact(2),
        &["grammar::me::tcl::ier_nonterminal message location"],
        "The command takes the location as argument as it comes from the Tcl stack, not the machine state.",
    ),
    (
        "grammar::me::tcl::ier_merge",
        Arity::exact(1),
        &["grammar::me::tcl::ier_merge olderror"],
        "The command takes the second error state to merge as argument as it comes from the Tcl stack, not the machine sta",
    ),
    (
        "grammar::me::tcl::isv_clear",
        Arity::exact(0),
        &["grammar::me::tcl::isv_clear"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::isv_terminal",
        Arity::exact(0),
        &["grammar::me::tcl::isv_terminal"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::isv_nonterminal_leaf",
        Arity::exact(2),
        &["grammar::me::tcl::isv_nonterminal_leaf nt startlocation"],
        "The command takes the start location as argument as it comes from the Tcl stack, not the machine state.",
    ),
    (
        "grammar::me::tcl::isv_nonterminal_range",
        Arity::exact(2),
        &["grammar::me::tcl::isv_nonterminal_range nt startlocation"],
        "The command takes the start location as argument as it comes from the Tcl stack, not the machine state.",
    ),
    (
        "grammar::me::tcl::ias_push",
        Arity::exact(0),
        &["grammar::me::tcl::ias_push"],
        "No changes.",
    ),
    (
        "grammar::me::tcl::ias_mark",
        Arity::exact(0),
        &["grammar::me::tcl::ias_mark"],
        "This command returns a marker for the current state of the AST stack AS.",
    ),
    (
        "grammar::me::tcl::ias_pop2mark",
        Arity::exact(1),
        &["grammar::me::tcl::ias_pop2mark marker"],
        "The command takes the marker as argument as it comes from the Tcl stack, not the machine state.",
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
