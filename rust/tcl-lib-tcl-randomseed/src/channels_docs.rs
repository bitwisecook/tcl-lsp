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

const RANDOMSEED_CMDS: &[Row] = &[(
    "tcl::combine",
    Arity::exact(2),
    &["tcl::combine seed1 seed2"],
    "This command takes to seed lists and combines them into a single list by XORing them elementwise, modulo 256.",
)];

/// The reflected-channel creators (each is its own `tcl::chan::*` package).

const VIRTCHAN_CMDS: &[Row] = &[(
    "tcl::randomseed",
    Arity::exact(0),
    &["tcl::randomseed"],
    "This command creates returns a list of seed integers suitable as seed argument for random channels.",
)];

/// Build command specs whose package is a single shared name.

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

/// Build channel-creator specs where each command *is* its own package.

fn self_pkg_rows(table: &'static [Row]) -> Vec<CommandSpec> {
    table
        .iter()
        .map(|&(name, arity, synopsis, summary)| CommandSpec {
            name,
            arity,
            hover: Some(HoverSnippet::brief(
                summary,
                synopsis,
                "tcllib virtchannel package",
            )),
            tcllib_package: Some(name),
            required_package: Some(name),
            ..CommandSpec::DEFAULT
        })
        .collect()
}

/// A row in a flat package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(self_pkg_rows(VIRTCHAN_CMDS));
    specs.extend(rows("tcl::randomseed", RANDOMSEED_CMDS));
    specs
}
