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

/// Options shared by the `-file`-only decoders (`uudecode`, `ydecode`).

const UUDECODE_OPTS: &[OptionSpec] = &[OptionSpec {
    name: "-file",
    value: OptionValue::value("filename"),
    detail: "Decode the contents of a file instead of a string.",
    ..OptionSpec::DEFAULT
}];

/// Options for the high-level `yencode::yencode`.

const YENCODE_OPTS: &[OptionSpec] = &[
    OptionSpec {
        name: "-name",
        value: OptionValue::value("string"),
        detail: "The file name recorded in the yEnc header.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-line",
        value: OptionValue::value("integer"),
        detail: "Maximum encoded line length.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-crc32",
        value: OptionValue::boolean(),
        detail: "Whether to append a CRC-32 trailer.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-file",
        value: OptionValue::value("filename"),
        detail: "Encode the contents of a file instead of a string.",
        ..OptionSpec::DEFAULT
    },
];

/// A pure single-argument codec (`::pkg::encode` / `::pkg::decode`).

fn codec(
    name: &'static str,
    pkg: &'static str,
    options: &'static [OptionSpec],
    synopsis: &'static [&'static str],
    summary: &'static str,
    return_value: &'static str,
) -> CommandSpec {
    CommandSpec {
        name,
        arity: Arity::at_least(1),
        options,
        hover: Some(HoverSnippet {
            summary,
            synopsis,
            snippet: "",
            source: "tcllib base64 module",
            examples: "",
            return_value,
        }),
        tcllib_package: Some(pkg),
        required_package: Some(pkg),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..CommandSpec::DEFAULT
    }
}

/// A high-level file-or-string encoder/decoder (reads a file with `-file`).

fn file_codec(
    name: &'static str,
    pkg: &'static str,
    options: &'static [OptionSpec],
    synopsis: &'static [&'static str],
    summary: &'static str,
) -> CommandSpec {
    CommandSpec {
        name,
        traits: Traits::empty(),
        arity: Arity::at_least(1),
        options,
        hover: Some(HoverSnippet {
            summary,
            synopsis,
            snippet: "",
            source: "tcllib base64 module",
            examples: "",
            return_value: "The encoded / decoded data.",
        }),
        side_effects: tcl_registry::knowledge::Knowledge::declared(READS),
        tcllib_package: Some(pkg),
        required_package: Some(pkg),
        ..CommandSpec::DEFAULT
    }
}

/// The `-file` form of the high-level encoders reads a file.

const READS: &[SideEffect] = &[SideEffect {
    reads: true,
    ..SideEffect::DEFAULT
}];

pub fn specs() -> Vec<CommandSpec> {
    vec![
        codec(
            "yencode::encode",
            "yencode",
            &[],
            &["yencode::encode string"],
            "Encode a string into raw yEnc data (no header).",
            "The raw yEnc-encoded data.",
        ),
        codec(
            "yencode::decode",
            "yencode",
            &[],
            &["yencode::decode string"],
            "Decode raw yEnc data (no header).",
            "The decoded binary string.",
        ),
        file_codec(
            "yencode::yencode",
            "yencode",
            YENCODE_OPTS,
            &[
                "yencode::yencode ?-name string? ?-line integer? ?-crc32 boolean? ?-file filename | ?--? string?",
            ],
            "yEnc-encode a file or string into a full yEnc document.",
        ),
        file_codec(
            "yencode::ydecode",
            "yencode",
            UUDECODE_OPTS,
            &["yencode::ydecode ?-file filename | ?--? string?"],
            "Decode a yEnc document into its component files.",
        ),
    ]
}
