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

/// The `crc32` package — one-shot command plus the incremental token API.

fn crc32_family() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "crc::crc32",
            arity: Arity::at_least(1),
            options: CRC32_OPTS,
            hover: Some(HoverSnippet {
                summary: "Compute a 32-bit cyclic redundancy check over a message, file, or channel.",
                synopsis: &[
                    "crc::crc32 ?-format format? ?-seed value? ?-channel chan | -filename file | message?",
                ],
                snippet: "",
                source: "tcllib crc32 package",
                examples: "",
                return_value: "The 32-bit CRC value (formatted per -format).",
            }),
            side_effects: tcl_registry::knowledge::Knowledge::declared(READS),
            tcllib_package: Some("crc32"),
            required_package: Some("crc32"),
            semantics: SemanticsDeclaration::Declared(
                &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
            ),
            ..CommandSpec::DEFAULT
        },
        token_cmd(
            "crc::Crc32Init",
            "crc32",
            &["crc::Crc32Init ?seed?"],
            Arity::new(0, 1),
            "Begin an incremental CRC-32, returning a state token.",
        ),
        token_cmd(
            "crc::Crc32Update",
            "crc32",
            &["crc::Crc32Update token data"],
            Arity::exact(2),
            "Add data to an in-progress CRC-32.",
        ),
        token_cmd(
            "crc::Crc32Final",
            "crc32",
            &["crc::Crc32Final token"],
            Arity::exact(1),
            "Finalise an incremental CRC-32 and return the result.",
        ),
    ]
}

/// Options for the `crc32` package command.

const CRC32_OPTS: &[OptionSpec] = &[
    OptionSpec {
        name: "-format",
        value: OptionValue::value("format"),
        detail: "A printf-style format for the result (e.g. 0x%08X).",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-seed",
        value: OptionValue::value("value"),
        detail: "Override the initial CRC register value.",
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

/// `-channel` / `-filename` inputs read external data.

const READS: &[SideEffect] = &[SideEffect {
    reads: true,
    ..SideEffect::DEFAULT
}];

/// An incremental token-API command (`Crc32Init`/`Update`/`Final`, etc.).

fn token_cmd(
    name: &'static str,
    pkg: &'static str,
    synopsis: &'static [&'static str],
    arity: Arity,
    summary: &'static str,
) -> CommandSpec {
    CommandSpec {
        name,
        traits: Traits::empty(),
        arity,
        hover: Some(HoverSnippet::brief(summary, synopsis, "tcllib crc package")),
        tcllib_package: Some(pkg),
        required_package: Some(pkg),
        ..CommandSpec::DEFAULT
    }
}

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(crc32_family());
    specs
}
