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

/// The `textutil::tabify` package.

///

/// `tabify`/`untabify`/`tabify2`/`untabify2` are also re-exported as the

/// flattened `::textutil::tabify` / `::textutil::untabify` /

/// `::textutil::tabify2` / `::textutil::untabify2` aliases by the `textutil`

/// umbrella package — see `textutil__tabify.rs` / `textutil__untabify.rs` /

/// `textutil__tabify2.rs` / `textutil__untabify2.rs` for those (gated on

/// `required_package: "textutil"`, not this package). Requiring

/// `textutil::tabify` alone grants only these three-segment names (same

/// meta-package-flattening shape as `textutil::adjust`;

/// confirmed against tclsh 9.0.4 + real tcllib-2.0).

const TEXTUTIL__TABIFY_CMDS: &[Row] = &[
    (
        "textutil::tabify::tabify",
        Arity::new(1, 2),
        &["textutil::tabify::tabify string ?num?"],
        "Replaces all appropriate occurrences of num spaces with a tab character in string.",
    ),
    (
        "textutil::tabify::untabify",
        Arity::new(1, 2),
        &["textutil::tabify::untabify string ?num?"],
        "Replaces all tabs in string with the appropriate number of spaces, assuming a tab size of num.",
    ),
    (
        "textutil::tabify::tabify2",
        Arity::new(1, 2),
        &["textutil::tabify::tabify2 string ?num?"],
        "Like tabify, but works line by line and only replaces spaces at true tab-stop-aligned positions.",
    ),
    (
        "textutil::tabify::untabify2",
        Arity::new(1, 2),
        &["textutil::tabify::untabify2 string ?num?"],
        "Like untabify, but works line by line.",
    ),
];

const GROUPS: &[(&str, &[Row])] = &[("textutil::tabify", TEXTUTIL__TABIFY_CMDS)];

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
                "textutil::tabify::tabify"
                    | "textutil::tabify::untabify"
                    | "textutil::tabify::tabify2"
                    | "textutil::tabify::untabify2"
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
