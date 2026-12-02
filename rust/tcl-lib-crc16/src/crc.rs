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

/// The `crc16` package (18 named 16-bit CRC variants).

fn crc16_family() -> Vec<CommandSpec> {
    CRC16_VARIANTS
        .iter()
        .map(|v| crc16_cmd(v, crc16_synopsis(v)))
        .collect()
}

/// The 18 named 16-bit CRC variants exposed by the `crc16` package, each with

/// its own polynomial / seed but the same calling convention.

const CRC16_VARIANTS: &[&str] = &[
    "crc16",
    "crc-ccitt",
    "xmodem",
    "kermit",
    "modbus",
    "mcrf4xx",
    "genibus",
    "crc-x25",
    "crc-sdlc",
    "crc-usb",
    "buypass",
    "umts",
    "gsm",
    "unknown2",
    "maxim",
    "unknown3",
    "unknown4",
    "cms",
];

/// One `crc16`-family checksum command.

fn crc16_cmd(variant: &'static str, synopsis: &'static [&'static str]) -> CommandSpec {
    CommandSpec {
        name: match variant {
            "crc16" => "crc::crc16",
            "crc-ccitt" => "crc::crc-ccitt",
            "xmodem" => "crc::xmodem",
            "kermit" => "crc::kermit",
            "modbus" => "crc::modbus",
            "mcrf4xx" => "crc::mcrf4xx",
            "genibus" => "crc::genibus",
            "crc-x25" => "crc::crc-x25",
            "crc-sdlc" => "crc::crc-sdlc",
            "crc-usb" => "crc::crc-usb",
            "buypass" => "crc::buypass",
            "umts" => "crc::umts",
            "gsm" => "crc::gsm",
            "unknown2" => "crc::unknown2",
            "maxim" => "crc::maxim",
            "unknown3" => "crc::unknown3",
            "unknown4" => "crc::unknown4",
            "cms" => "crc::cms",
            _ => unreachable!(),
        },
        arity: Arity::at_least(1),
        options: CRC16_OPTS,
        hover: Some(HoverSnippet {
            summary: "Compute a 16-bit cyclic redundancy check over a message or file.",
            synopsis,
            snippet: "",
            source: "tcllib crc16 package",
            examples: "",
            return_value: "The 16-bit CRC value (formatted per -format).",
        }),
        side_effects: tcl_registry::knowledge::Knowledge::declared(READS),
        tcllib_package: Some("crc16"),
        required_package: Some("crc16"),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..CommandSpec::DEFAULT
    }
}

/// Static per-variant synopsis strings (one owned slice per variant).

fn crc16_synopsis(variant: &str) -> &'static [&'static str] {
    match variant {
        "crc16" => &[
            "crc::crc16 ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "crc-ccitt" => &[
            "crc::crc-ccitt ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "xmodem" => &[
            "crc::xmodem ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "kermit" => &[
            "crc::kermit ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "modbus" => &[
            "crc::modbus ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "mcrf4xx" => &[
            "crc::mcrf4xx ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "genibus" => &[
            "crc::genibus ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "crc-x25" => &[
            "crc::crc-x25 ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "crc-sdlc" => &[
            "crc::crc-sdlc ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "crc-usb" => &[
            "crc::crc-usb ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "buypass" => &[
            "crc::buypass ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "umts" => &[
            "crc::umts ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "gsm" => &[
            "crc::gsm ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "unknown2" => &[
            "crc::unknown2 ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "maxim" => &[
            "crc::maxim ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "unknown3" => &[
            "crc::unknown3 ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "unknown4" => &[
            "crc::unknown4 ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        "cms" => &[
            "crc::cms ?-format format? ?-seed value? ?-implementation proc? ?-- message | -filename file?",
        ],
        _ => &["crc::crc16 ?options? message | -filename file"],
    }
}

/// Options shared by every `crc16`-family checksum command.

const CRC16_OPTS: &[OptionSpec] = &[
    OptionSpec {
        name: "-format",
        value: OptionValue::value("format"),
        detail: "A printf-style format for the result (e.g. 0x%04X).",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-seed",
        value: OptionValue::value("value"),
        detail: "Override the initial CRC register value.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-implementation",
        value: OptionValue::command_prefix("procname"),
        detail: "Use an alternate procedure to compute the CRC.",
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

pub fn specs() -> Vec<CommandSpec> {
    let specs = crc16_family();
    specs
}
