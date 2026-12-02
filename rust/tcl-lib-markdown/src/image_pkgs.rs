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

/// The `Markdown` package.

const MARKDOWN_CMDS: &[Row] = &[
    (
        "Markdown::convert",
        Arity::exact(1),
        &["Markdown::convert markdown"],
        "This command takes in a block of Markdown text, and returns a block of HTML.",
    ),
    (
        "Markdown::register",
        Arity::exact(2),
        &["Markdown::register langspec converter"],
        "Register a language specific converter for prettifying a code block (e.g.",
    ),
    (
        "Markdown::get_lang_counter",
        Arity::exact(0),
        &["Markdown::get_lang_counter"],
        "Return a dict of language specifier and number of occurrences in fenced code blocks.",
    ),
    (
        "Markdown::reset_lang_counter",
        Arity::exact(0),
        &["Markdown::reset_lang_counter"],
        "Reset the language counters.",
    ),
];

/// Build (non-pure) command specs for a package from its table.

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
    specs.extend(rows("Markdown", MARKDOWN_CMDS));
    specs
}
