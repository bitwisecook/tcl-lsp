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

/// The `textutil::adjust` package.

///

/// `adjust` and `indent` are the package's two primary, most-used commands

/// (tcllib-2.0 `modules/textutil/adjust.tcl`); they are also re-exported as

/// the flattened `::textutil::adjust` / `::textutil::indent` aliases by the

/// `textutil` umbrella package (`textutil.tcl`'s `namespace import -force

/// adjust::adjust adjust::indent adjust::undent`) — see

/// `textutil__adjust.rs` / `textutil__indent.rs` for those, which are gated

/// on `required_package: "textutil"` (the umbrella), not this package.

/// Requiring `textutil::adjust` alone grants only these three-segment names

/// (confirmed against tclsh 9.0.4 + real tcllib-2.0: a

/// bare `::textutil::adjust` command exists only after `package require

/// textutil`, never after `package require textutil::adjust` alone).

const TEXTUTIL__ADJUST_CMDS: &[Row] = &[
    (
        "textutil::adjust::adjust",
        Arity::at_least(1),
        &[
            "textutil::adjust::adjust string ?-length num? ?-justify left|right|center|plain? ?-hyphenate bool? ?-full bool? ?-strictlength bool?",
        ],
        "Adjust/reformat a paragraph of text to a given line length, with optional justification and hyphenation.",
    ),
    (
        "textutil::adjust::indent",
        Arity::new(2, 3),
        &["textutil::adjust::indent text prefix ?skip?"],
        "Indent each line of text by prefixing it with prefix, skipping the first skip lines.",
    ),
    (
        "textutil::adjust::readPatterns",
        Arity::exact(1),
        &["textutil::adjust::readPatterns filename"],
        "Loads the internal storage for hyphenation patterns with the contents of the file filename.",
    ),
    (
        "textutil::adjust::listPredefined",
        Arity::exact(0),
        &["textutil::adjust::listPredefined"],
        "This command returns a list containing the names of the hyphenation files coming with this package.",
    ),
    (
        "textutil::adjust::getPredefined",
        Arity::exact(1),
        &["textutil::adjust::getPredefined filename"],
        "Use this command to query the package for the full path name of the hyphenation file filename coming with the pac",
    ),
    (
        "textutil::adjust::undent",
        Arity::exact(1),
        &["textutil::adjust::undent string"],
        "The command computes the common prefix for all lines in string consisting solely out of whitespace, removes this ",
    ),
];

const GROUPS: &[(&str, &[Row])] = &[("textutil::adjust", TEXTUTIL__ADJUST_CMDS)];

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
