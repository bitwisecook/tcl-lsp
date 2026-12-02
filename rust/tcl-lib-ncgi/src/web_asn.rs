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

/// The `ncgi` package (CGI request/response helpers).

const NCGI_CMDS: &[Row] = &[
    (
        "ncgi::cookie",
        Arity::exact(1),
        &["ncgi::cookie cookie"],
        "Return a list of values for cookie, if any.",
    ),
    (
        "ncgi::decode",
        Arity::exact(1),
        &["ncgi::decode str"],
        "Decode strings in www-url-encoding, which represents special characters with a %xx sequence, where xx is the.",
    ),
    (
        "ncgi::empty",
        Arity::exact(1),
        &["ncgi::empty name"],
        "Returns 1 if the CGI variable name is not present or has the empty string as its value.",
    ),
    (
        "ncgi::exists",
        Arity::exact(1),
        &["ncgi::exists name"],
        "The return value is a boolean.",
    ),
    (
        "ncgi::encode",
        Arity::exact(1),
        &["ncgi::encode string"],
        "Encode string into www-url-encoded format.",
    ),
    (
        "ncgi::header",
        Arity::at_least(1),
        &["ncgi::header args"],
        "Output the CGI header to standard output.",
    ),
    (
        "ncgi::import",
        Arity::at_least(1),
        &["ncgi::import cginame"],
        "This creates a variable in the current scope with the value of the CGI variable cginame.",
    ),
    (
        "ncgi::importAll",
        Arity::at_least(1),
        &["ncgi::importAll args"],
        "This imports several CGI variables as Tcl variables.",
    ),
    (
        "ncgi::importFile",
        Arity::at_least(2),
        &["ncgi::importFile cmd cginame"],
        "This provides information about an uploaded file from a form input field of type file with name cginame.",
    ),
    (
        "ncgi::input",
        Arity::at_least(0),
        &["ncgi::input"],
        "This reads and decodes the CGI values from the environment.",
    ),
    (
        "ncgi::multipart",
        Arity::exact(1),
        &["ncgi::multipart {type query}"],
        "This procedure parses a multipart/form-data query.",
    ),
    (
        "ncgi::nvlist",
        Arity::exact(0),
        &["ncgi::nvlist"],
        "This returns all the query data as a name, value list.",
    ),
    (
        "ncgi::names",
        Arity::exact(0),
        &["ncgi::names"],
        "This returns all names found in the query data, as a list.",
    ),
    (
        "ncgi::parse",
        Arity::exact(0),
        &["ncgi::parse"],
        "This reads and decodes the CGI values from the environment.",
    ),
    (
        "ncgi::parseMimeValue",
        Arity::exact(1),
        &["ncgi::parseMimeValue value"],
        "This decodes the Content-Type and other MIME headers that have the form of primary value; param=val; p2=v2 It.",
    ),
    (
        "ncgi::query",
        Arity::exact(0),
        &["ncgi::query"],
        "This returns the raw query data.",
    ),
    (
        "ncgi::redirect",
        Arity::exact(1),
        &["ncgi::redirect url"],
        "Generate a response that causes a 302 redirect by the Web server.",
    ),
    (
        "ncgi::reset",
        Arity::exact(1),
        &["ncgi::reset {query type}"],
        "Set the query data and Content-Type for the current CGI session.",
    ),
    (
        "ncgi::setCookie",
        Arity::at_least(1),
        &["ncgi::setCookie args"],
        "Set a cookie value that will be returned as part of the reply.",
    ),
    (
        "ncgi::setDefaultValue",
        Arity::exact(1),
        &["ncgi::setDefaultValue {key defvalue}"],
        "Set a CGI value if it does not already exists.",
    ),
    (
        "ncgi::setDefaultValueList",
        Arity::exact(1),
        &["ncgi::setDefaultValueList {key defvaluelist}"],
        "Like ::ncgi::setDefaultValue except that the value already has list structure to represent multiple checkboxes or.",
    ),
    (
        "ncgi::setValue",
        Arity::exact(1),
        &["ncgi::setValue {key value}"],
        "Set a CGI value, overriding whatever was present in the CGI environment already.",
    ),
    (
        "ncgi::setValueList",
        Arity::exact(1),
        &["ncgi::setValueList {key valuelist}"],
        "Like ::ncgi::setValue except that the value already has list structure to represent multiple checkboxes or a.",
    ),
    (
        "ncgi::type",
        Arity::exact(0),
        &["ncgi::type"],
        "Returns the Content-Type of the current CGI values.",
    ),
    (
        "ncgi::urlStub",
        Arity::at_least(0),
        &["ncgi::urlStub"],
        "Returns the current URL, but without the protocol, server, and port.",
    ),
    (
        "ncgi::value",
        Arity::at_least(1),
        &["ncgi::value key"],
        "Return the CGI value identified by key.",
    ),
    (
        "ncgi::valueList",
        Arity::at_least(1),
        &["ncgi::valueList key"],
        "Like ::ncgi::value, but this always returns a list of values (even if there is only one value).",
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
    specs.extend(rows("ncgi", NCGI_CMDS));
    specs
}
