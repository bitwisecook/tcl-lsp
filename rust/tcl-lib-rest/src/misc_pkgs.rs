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

/// The `rest` package.

const REST_CMDS: &[Row] = &[
    (
        "rest::simple",
        Arity::at_least(2),
        &["rest::simple url query"],
        "Perform a one-shot REST request and return the response body.",
    ),
    (
        "rest::get",
        Arity::at_least(2),
        &["rest::get url query"],
        "Perform a REST GET request to a URL.",
    ),
    (
        "rest::post",
        Arity::at_least(2),
        &["rest::post url query"],
        "Perform a REST POST request to a URL.",
    ),
    (
        "rest::patch",
        Arity::at_least(2),
        &["rest::patch url query"],
        "Perform a REST PATCH request to a URL.",
    ),
    (
        "rest::head",
        Arity::at_least(2),
        &["rest::head url query"],
        "Perform a REST HEAD request to a URL.",
    ),
    (
        "rest::put",
        Arity::at_least(2),
        &["rest::put url query"],
        "Perform a REST PUT request to a URL.",
    ),
    (
        "rest::delete",
        Arity::at_least(2),
        &["rest::delete url query"],
        "These commands are all equivalent except for the http method used.",
    ),
    (
        "rest::save",
        Arity::exact(2),
        &["rest::save name file"],
        "This command saves a copy of the dynamically created procedures for all the API calls specified in the array.",
    ),
    (
        "rest::describe",
        Arity::exact(1),
        &["rest::describe name"],
        "This command prints a description of all API calls specified in the array variable name to the channel stdout.",
    ),
    (
        "rest::parameters",
        Arity::at_least(1),
        &["rest::parameters url"],
        "This command parses an url query string into a dictionary and returns said dictionary as its result.",
    ),
    (
        "rest::parse_opts",
        Arity::exact(4),
        &["rest::parse_opts static required optional words"],
        "This command implements a custom parserfor command options.",
    ),
    (
        "rest::substitute",
        Arity::exact(2),
        &["rest::substitute string var"],
        "This command takes a string, substitutes values for any option identifiers found inside and returns the modified.",
    ),
    (
        "rest::create_interface",
        Arity::exact(1),
        &["rest::create_interface name"],
        "This command creates procedures for all the API calls specified in the array variable name.",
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
    specs.extend(rows("rest", REST_CMDS));
    specs
}
