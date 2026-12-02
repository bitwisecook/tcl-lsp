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

/// Options for `ascii85::encode`.

const ASCII85_OPTS: &[OptionSpec] = &[
    OptionSpec {
        name: "-maxlen",
        value: OptionValue::value("maxlen"),
        detail: "Maximum length of each output line.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-wrapchar",
        value: OptionValue::value("wrapchar"),
        detail: "Character(s) used to wrap output lines.",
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

pub fn specs() -> Vec<CommandSpec> {
    vec![
        codec(
            "ascii85::encode",
            "ascii85",
            ASCII85_OPTS,
            &["ascii85::encode ?-maxlen maxlen? ?-wrapchar wrapchar? string"],
            "Encode binary data using the ascii85 encoding.",
            "The ascii85-encoded representation of the input.",
        ),
        codec(
            "ascii85::decode",
            "ascii85",
            &[],
            &["ascii85::decode string"],
            "Decode an ascii85-encoded string.",
            "The decoded binary string.",
        ),
    ]
}
