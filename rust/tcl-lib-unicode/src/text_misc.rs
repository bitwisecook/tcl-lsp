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

/// The `unicode` package — code-point conversion and normalisation.

fn unicode_specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "unicode::fromstring",
            arity: Arity::exact(1),
            hover: Some(HoverSnippet {
                summary: "Convert a Tcl string to a list of Unicode code points.",
                synopsis: &["unicode::fromstring string"],
                snippet: "",
                source: "tcllib unicode package",
                examples: "",
                return_value: "A list of integer Unicode code points.",
            }),
            tcllib_package: Some("unicode"),
            required_package: Some("unicode"),
            semantics: SemanticsDeclaration::Declared(
                &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
            ),
            ..CommandSpec::DEFAULT
        },
        CommandSpec {
            name: "unicode::tostring",
            arity: Arity::exact(1),
            hover: Some(HoverSnippet {
                summary: "Convert a list of Unicode code points to a Tcl string.",
                synopsis: &["unicode::tostring uclist"],
                snippet: "",
                source: "tcllib unicode package",
                examples: "",
                return_value: "The reconstructed Tcl string.",
            }),
            tcllib_package: Some("unicode"),
            required_package: Some("unicode"),
            semantics: SemanticsDeclaration::Declared(
                &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
            ),
            ..CommandSpec::DEFAULT
        },
        normalize(
            "unicode::normalize",
            &["unicode::normalize form uclist"],
            "Normalise a list of Unicode code points to the given form.",
        ),
        normalize(
            "unicode::normalizeS",
            &["unicode::normalizeS form string"],
            "Normalise a Tcl string to the given Unicode form.",
        ),
    ]
}

/// A `unicode` normalisation command taking a `form` then a list.

fn normalize(
    name: &'static str,
    synopsis: &'static [&'static str],
    summary: &'static str,
) -> CommandSpec {
    const FORM_OPT: &[ArgValue] = NORMAL_FORMS;
    CommandSpec {
        name,
        arity: Arity::exact(2),
        arg_values: &[(0, FORM_OPT)],
        closed_value_args: &[0],
        hover: Some(HoverSnippet {
            summary,
            synopsis,
            snippet: "",
            source: "tcllib unicode package",
            examples: "",
            return_value: "The normalised value.",
        }),
        tcllib_package: Some("unicode"),
        required_package: Some("unicode"),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..CommandSpec::DEFAULT
    }
}

/// Unicode normalisation forms accepted by `unicode::normalize` /

/// `unicode::normalizeS`.

const NORMAL_FORMS: &[ArgValue] = &[
    ArgValue {
        value: "D",
        detail: "Canonical decomposition (NFD).",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "C",
        detail: "Canonical decomposition then composition (NFC).",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "KD",
        detail: "Compatibility decomposition (NFKD).",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "KC",
        detail: "Compatibility decomposition then composition (NFKC).",
        ..ArgValue::DEFAULT
    },
];

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(unicode_specs());
    specs
}
