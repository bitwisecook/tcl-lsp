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

/// The `textutil::trim` package.

///

/// `trim`/`trimleft`/`trimright` are also re-exported as the flattened

/// `::textutil::trim` / `::textutil::trimleft` / `::textutil::trimright`

/// aliases by the `textutil` umbrella package — see `textutil__trim.rs` /

/// `textutil__trimleft.rs` / `textutil__trimright.rs` for those (gated on

/// `required_package: "textutil"`, not this package). Requiring

/// `textutil::trim` alone grants only these three-segment names (same

/// meta-package-flattening shape as `textutil::adjust`;

/// confirmed against tclsh 9.0.4 + real tcllib-2.0).

const TEXTUTIL__TRIM_CMDS: &[Row] = &[
    (
        "textutil::trim::trim",
        Arity::new(1, 2),
        &["textutil::trim::trim string ?trim?"],
        "Removes any leading and trailing occurrences of the characters in trim (a regular expression, default whitespace) from string.",
    ),
    (
        "textutil::trim::trimleft",
        Arity::new(1, 2),
        &["textutil::trim::trimleft string ?trim?"],
        "Removes any leading occurrences of the characters in trim (a regular expression, default whitespace) from string.",
    ),
    (
        "textutil::trim::trimright",
        Arity::new(1, 2),
        &["textutil::trim::trimright string ?trim?"],
        "Removes any trailing occurrences of the characters in trim (a regular expression, default whitespace) from string.",
    ),
    (
        "textutil::trim::trimPrefix",
        Arity::exact(2),
        &["textutil::trim::trimPrefix string prefix"],
        "Removes the prefix from the beginning of string and returns the result.",
    ),
    (
        "textutil::trim::trimEmptyHeading",
        Arity::exact(1),
        &["textutil::trim::trimEmptyHeading string"],
        "Looks for empty lines (including lines consisting of only whitespace) at the beginning of the string and removes ",
    ),
];

const GROUPS: &[(&str, &[Row])] = &[("textutil::trim", TEXTUTIL__TRIM_CMDS)];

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
            semantics: if matches!(
                name,
                "textutil::trim::trimleft" | "textutil::trim::trimright"
            ) {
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
