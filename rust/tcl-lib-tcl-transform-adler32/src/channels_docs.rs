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

/// The reflected-channel creators (each is its own `tcl::chan::*` package).

const VIRTCHAN_CMDS: &[Row] = &[(
    "tcl::transform::adler32",
    Arity::at_least(2),
    &["tcl::transform::adler32 chan -option value..."],
    "This command creates an adler32 checksumming transformation on top of the channel chan and returns its handle.",
)];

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
    specs
}
