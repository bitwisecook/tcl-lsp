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

const GROUPS: &[(&str, &[Row])] = &[("textutil::string", TEXTUTIL__STRING_CMDS)];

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
            // Match the semantics of this command's umbrella re-export.
            semantics: if matches!(name, "textutil::string::longestCommonPrefix") {
                SemanticsDeclaration::Declared(
                    &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
                )
            } else {
                SemanticsDeclaration::Inherited
            },
            ..CommandSpec::DEFAULT
        })
        .collect()
}

/// Apply [`textutil_submodule_trait_sources`]'s canonical traits onto their

/// matching `specs` entries in place. A missing name is a silent no-op — the

/// pairing is exhaustively checked by the `registry_commands.rs` contract

/// test instead of panicking here.

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

/// The `textutil::string` package.

const TEXTUTIL__STRING_CMDS: &[Row] = &[
    (
        "textutil::string::chop",
        Arity::exact(1),
        &["textutil::string::chop string"],
        "A convenience command.",
    ),
    (
        "textutil::string::tail",
        Arity::exact(1),
        &["textutil::string::tail string"],
        "A convenience command.",
    ),
    (
        "textutil::string::cap",
        Arity::exact(1),
        &["textutil::string::cap string"],
        "Capitalizes the first character of string and returns the modified string.",
    ),
    (
        "textutil::string::capEachWord",
        Arity::exact(1),
        &["textutil::string::capEachWord string"],
        "Capitalizes the first character of word of the string and returns the modified string.",
    ),
    (
        "textutil::string::uncap",
        Arity::exact(1),
        &["textutil::string::uncap string"],
        "The complementary operation to ::textutil::string::cap.",
    ),
    (
        "textutil::string::longestCommonPrefixList",
        Arity::exact(1),
        &["textutil::string::longestCommonPrefixList list"],
        "tcllib command.",
    ),
    (
        "textutil::string::longestCommonPrefix",
        Arity::at_least(0),
        &["textutil::string::longestCommonPrefix ?string...?"],
        "Returns the longest common prefix of the given strings.",
    ),
];

/// `(submodule-qualified name, that command's canonical spec)` pairs: every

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
