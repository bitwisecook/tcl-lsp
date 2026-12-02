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

const GROUPS: &[(&str, &[Row])] = &[("sha1", SHA1_CMDS)];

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

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

// The `report` package's commands all carry dedicated specs (arg roles, hover
// snippets, the `report::report` object-method class, and the
// `report::defstyle` style-script scoped environment) that the flat `Row` table
// cannot express — see `report__report.rs`, `report__defstyle.rs`,
// `report__rmstyle.rs`, `report__stylearguments.rs`, `report__stylebody.rs`,
// and `report__styles.rs`.
/// The `sha1` package.

const SHA1_CMDS: &[Row] = &[
    (
        "sha1::hmac",
        Arity::exact(2),
        &["sha1::hmac key string"],
        "tcllib command.",
    ),
    (
        "sha1::SHA1Init",
        Arity::exact(0),
        &["sha1::SHA1Init"],
        "Begins a new SHA1 hash.",
    ),
    (
        "sha1::SHA1Update",
        Arity::exact(2),
        &["sha1::SHA1Update token data"],
        "Add data to the hash identified by token.",
    ),
    (
        "sha1::SHA1Final",
        Arity::exact(1),
        &["sha1::SHA1Final token"],
        "Returns the hash value and releases any resources held by this token.",
    ),
    (
        "sha1::HMACInit",
        Arity::exact(1),
        &["sha1::HMACInit key"],
        "This is equivalent to the ::sha1::SHA1Init command except that it requires the key that will be included in the H",
    ),
    (
        "sha1::HMACUpdate",
        Arity::exact(2),
        &["sha1::HMACUpdate token data"],
        "tcllib command.",
    ),
    (
        "sha1::HMACFinal",
        Arity::exact(1),
        &["sha1::HMACFinal token"],
        "These commands are identical to the SHA1 equivalent commands.",
    ),
];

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
