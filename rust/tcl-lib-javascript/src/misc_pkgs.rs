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

/// The `javascript` package.

const JAVASCRIPT_CMDS: &[Row] = &[
    (
        "javascript::makeSelectorWidget",
        Arity::at_least(1),
        &[
            "javascript::makeSelectorWidget {id leftLabel leftValueList rightLabel rightValueList rightNameList}",
        ],
        "Construct HTML code to create a dual-multi-selection megawidget.",
    ),
    (
        "javascript::makeSubmitButton",
        Arity::exact(1),
        &["javascript::makeSubmitButton {name value}"],
        "Create an HTML submit button that resets a hidden field for each registered multi-selection box.",
    ),
    (
        "javascript::makeProtectedSubmitButton",
        Arity::exact(1),
        &["javascript::makeProtectedSubmitButton {name value msg}"],
        "Create an HTML submit button that prompts the user with a continue/cancel shutdown warning before the form is.",
    ),
    (
        "javascript::makeMasterButton",
        Arity::exact(1),
        &["javascript::makeMasterButton {master value slavePattern boolean}"],
        "Create an HTML button that sets its slave checkboxs to the boolean value.",
    ),
    (
        "javascript::makeParentCheckbox",
        Arity::exact(1),
        &["javascript::makeParentCheckbox {parentName childName}"],
        "Create an HTML checkbox and tie its value to that of its child checkbox.",
    ),
    (
        "javascript::makeChildCheckbox",
        Arity::exact(1),
        &["javascript::makeChildCheckbox {parentName childName}"],
        "Create an HTML checkbox and tie its value to that of its parent checkbox.",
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
    specs.extend(rows("javascript", JAVASCRIPT_CMDS));
    specs
}
