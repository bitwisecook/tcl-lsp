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

/// The `cksum` package — one-shot command plus the incremental token API.

fn cksum_family() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "crc::cksum",
            arity: Arity::at_least(1),
            options: CKSUM_OPTS,
            hover: Some(HoverSnippet {
                summary: "Compute a cksum(1)-compatible checksum over a string, file, or channel.",
                synopsis: &[
                    "crc::cksum ?-format format? ?-chunksize size? ?-channel chan | -filename file | string?",
                ],
                snippet: "",
                source: "tcllib cksum package",
                examples: "",
                return_value: "The cksum(1)-compatible checksum value.",
            }),
            side_effects: tcl_registry::knowledge::Knowledge::declared(READS),
            tcllib_package: Some("cksum"),
            required_package: Some("cksum"),
            semantics: SemanticsDeclaration::Declared(
                &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
            ),
            ..CommandSpec::DEFAULT
        },
        token_cmd(
            "crc::CksumInit",
            "cksum",
            &["crc::CksumInit"],
            Arity::exact(0),
            "Begin an incremental cksum, returning a state token.",
        ),
        token_cmd(
            "crc::CksumUpdate",
            "cksum",
            &["crc::CksumUpdate token data"],
            Arity::exact(2),
            "Add data to an in-progress cksum.",
        ),
        token_cmd(
            "crc::CksumFinal",
            "cksum",
            &["crc::CksumFinal token"],
            Arity::exact(1),
            "Finalise an incremental cksum and return the result.",
        ),
    ]
}

/// Options for the `cksum` package command.

const CKSUM_OPTS: &[OptionSpec] = &[
    OptionSpec {
        name: "-format",
        value: OptionValue::value("format"),
        detail: "A printf-style format for the result.",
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
    specs.extend(cksum_family());
    specs
}
