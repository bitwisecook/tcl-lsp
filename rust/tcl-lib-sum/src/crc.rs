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

/// The `sum` package — a single `crc::sum` command.

fn sum_cmd() -> CommandSpec {
    CommandSpec {
        name: "crc::sum",
        arity: Arity::at_least(1),
        options: SUM_OPTS,
        hover: Some(HoverSnippet {
            summary: "Compute a sum(1)-compatible checksum over a string, file, or channel.",
            synopsis: &[
                "crc::sum ?-bsd | -sysv? ?-format format? ?-chunksize size? ?-channel chan | -filename file | string?",
            ],
            snippet: "",
            source: "tcllib sum package",
            examples: "",
            return_value: "The sum(1)-compatible checksum value.",
        }),
        side_effects: tcl_registry::knowledge::Knowledge::declared(READS),
        tcllib_package: Some("sum"),
        required_package: Some("sum"),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..CommandSpec::DEFAULT
    }
}

/// `-channel` / `-filename` inputs read external data.

const READS: &[SideEffect] = &[SideEffect {
    reads: true,
    ..SideEffect::DEFAULT
}];

/// Options for the `sum` package command.

const SUM_OPTS: &[OptionSpec] = &[
    OptionSpec {
        name: "-format",
        value: OptionValue::value("format"),
        detail: "A printf-style format for the result.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-bsd",
        value: OptionValue::flag(),
        detail: "Use the BSD sum algorithm (the default).",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-sysv",
        value: OptionValue::flag(),
        detail: "Use the System V sum algorithm.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-chunksize",
        value: OptionValue::value("size"),
        detail: "Read the input in chunks of this many bytes.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-channel",
        value: OptionValue::channel("chan"),
        detail: "Compute the checksum over the contents of a channel.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-filename",
        value: OptionValue::value("file"),
        detail: "Compute the checksum over the contents of a file.",
        ..OptionSpec::DEFAULT
    },
];

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.push(sum_cmd());
    specs
}
