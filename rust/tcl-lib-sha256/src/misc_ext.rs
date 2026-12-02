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

const GROUPS: &[(&str, &[Row])] = &[("sha256", SHA2_CMDS)];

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

/// The `sha2` package.

const SHA2_CMDS: &[Row] = &[
    (
        "sha2::hmac",
        Arity::exact(2),
        &["sha2::hmac key string"],
        "tcllib command.",
    ),
    (
        "sha2::SHA256Init",
        Arity::exact(0),
        &["sha2::SHA256Init"],
        "tcllib command.",
    ),
    (
        "sha2::SHA224Init",
        Arity::exact(0),
        &["sha2::SHA224Init"],
        "Begins a new SHA256/SHA224 hash.",
    ),
    (
        "sha2::SHA256Update",
        Arity::exact(2),
        &["sha2::SHA256Update token data"],
        "Add data to the hash identified by token.",
    ),
    (
        "sha2::SHA256Final",
        Arity::exact(1),
        &["sha2::SHA256Final token"],
        "tcllib command.",
    ),
    (
        "sha2::SHA224Final",
        Arity::exact(1),
        &["sha2::SHA224Final token"],
        "Returns the hash value and releases any resources held by this token.",
    ),
    (
        "sha2::HMACInit",
        Arity::exact(1),
        &["sha2::HMACInit key"],
        "This is equivalent to the ::sha2::SHA256Init command except that it requires the key that will be included in the",
    ),
    (
        "sha2::HMACUpdate",
        Arity::exact(2),
        &["sha2::HMACUpdate token data"],
        "tcllib command.",
    ),
    (
        "sha2::HMACFinal",
        Arity::exact(1),
        &["sha2::HMACFinal token"],
        "These commands are identical to the SHA256 equivalent commands.",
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
