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

/// The `inifile` package — the option-bearing `ini::open` plus the flat table.

fn inifile_specs() -> Vec<CommandSpec> {
    let mut specs = vec![CommandSpec {
        name: "ini::open",
        traits: Traits::empty(),
        arity: Arity::at_least(1),
        options: INI_OPEN_OPTS,
        hover: Some(HoverSnippet {
            summary: "Open an INI file and return a handle for the other ini commands.",
            synopsis: &["ini::open file ?-encoding encoding? ?access?"],
            snippet: "",
            source: "tcllib inifile package",
            examples: "",
            return_value: "A handle identifying the open INI file.",
        }),
        side_effects: tcl_registry::knowledge::Knowledge::declared(STATEFUL),
        tcllib_package: Some("inifile"),
        required_package: Some("inifile"),
        ..CommandSpec::DEFAULT
    }];
    // An INI handle's sections, keys and values are the open file's.
    specs.extend(rows(
        "inifile",
        INI_CMDS,
        SemanticsDeclaration::Declared(&tcl_registry::value_transfer::builtins::STATE_DECIDED),
    ));
    specs
}

/// The flat `ini::*` commands (all but the option-bearing `ini::open`).

const INI_CMDS: &[Row] = &[
    (
        "ini::close",
        Arity::exact(1),
        &["ini::close ini"],
        "Close an INI handle without saving.",
        true,
    ),
    (
        "ini::commit",
        Arity::exact(1),
        &["ini::commit ini"],
        "Write pending changes back to the INI file.",
        true,
    ),
    (
        "ini::revert",
        Arity::exact(1),
        &["ini::revert ini"],
        "Discard pending changes to an INI handle.",
        true,
    ),
    (
        "ini::filename",
        Arity::exact(1),
        &["ini::filename ini"],
        "Return the filename backing an INI handle.",
        false,
    ),
    (
        "ini::sections",
        Arity::exact(1),
        &["ini::sections ini"],
        "List the sections in an INI file.",
        false,
    ),
    (
        "ini::keys",
        Arity::exact(2),
        &["ini::keys ini section"],
        "List the keys in an INI section.",
        false,
    ),
    (
        "ini::get",
        Arity::exact(2),
        &["ini::get ini section"],
        "Return a section as a key/value list.",
        false,
    ),
    (
        "ini::exists",
        Arity::new(2, 3),
        &["ini::exists ini section ?key?"],
        "Test whether a section or key exists.",
        false,
    ),
    (
        "ini::value",
        Arity::new(3, 4),
        &["ini::value ini section key ?default?"],
        "Return the value of an INI key.",
        false,
    ),
    (
        "ini::set",
        Arity::exact(4),
        &["ini::set ini section key value"],
        "Set the value of an INI key.",
        true,
    ),
    (
        "ini::delete",
        Arity::new(2, 3),
        &["ini::delete ini section ?key?"],
        "Delete an INI section or key.",
        true,
    ),
    (
        "ini::comment",
        Arity::new(2, 4),
        &["ini::comment ini section ?key? ?text?"],
        "Get or set the comment for a section or key.",
        true,
    ),
    (
        "ini::commentchar",
        Arity::new(0, 1),
        &["ini::commentchar ?char?"],
        "Get or set the comment character.",
        false,
    ),
];

/// Options for `ini::open`.

const INI_OPEN_OPTS: &[OptionSpec] = &[OptionSpec {
    name: "-encoding",
    value: OptionValue::value("encoding"),
    detail: "The character encoding used to read and write the file.",
    ..OptionSpec::DEFAULT
}];

/// Commands that touch persistent state (file handles, counters).

const STATEFUL: &[SideEffect] = &[SideEffect {
    reads: true,
    writes: true,
    ..SideEffect::DEFAULT
}];

/// Build specs for a package from its command table, its pure commands

/// declaring pure.

fn rows(pkg: &'static str, table: &'static [Row], pure: SemanticsDeclaration) -> Vec<CommandSpec> {
    table
        .iter()
        .map(|&(name, arity, synopsis, summary, stateful)| {
            cmd(name, pkg, arity, synopsis, summary, stateful, pure)
        })
        .collect()
}

/// A row in a package's command table: name, arity, synopsis, summary, and

/// whether the command mutates state.

type Row = (
    &'static str,
    Arity,
    &'static [&'static str],
    &'static str,
    bool,
);

/// One command in a flat tcllib package.  `stateful` marks a state-mutating

/// command (file / counter side effects); otherwise the command is pure, and

/// declares pure: why no route evaluates it.

fn cmd(
    name: &'static str,
    pkg: &'static str,
    arity: Arity,
    synopsis: &'static [&'static str],
    summary: &'static str,
    stateful: bool,
    pure: SemanticsDeclaration,
) -> CommandSpec {
    CommandSpec {
        name,
        arity,
        hover: Some(HoverSnippet::brief(summary, synopsis, "tcllib package")),
        side_effects: tcl_registry::knowledge::Knowledge::declared(if stateful {
            STATEFUL
        } else {
            &[]
        }),
        tcllib_package: Some(pkg),
        required_package: Some(pkg),
        semantics: if stateful {
            SemanticsDeclaration::Inherited
        } else {
            pure
        },
        ..CommandSpec::DEFAULT
    }
}

pub fn specs() -> Vec<CommandSpec> {
    let specs = inifile_specs();
    specs
}
