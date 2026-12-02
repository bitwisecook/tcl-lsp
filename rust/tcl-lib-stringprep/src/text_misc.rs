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

/// The `stringprep` package — `register`, `stringprep`, and `compare`.

fn stringprep_specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "stringprep::register",
            traits: Traits::empty(),
            arity: Arity::at_least(1),
            options: REGISTER_OPTS,
            hover: Some(HoverSnippet {
                summary: "Register a named stringprep (RFC 3454) profile.",
                synopsis: &[
                    "stringprep::register profile ?-mapping list? ?-normalization form? ?-prohibited list? ?-prohibitedList list? ?-prohibitedCommand command? ?-prohibitedBidi boolean?",
                ],
                snippet: "",
                source: "tcllib stringprep package",
                examples: "",
                return_value: "",
            }),
            tcllib_package: Some("stringprep"),
            required_package: Some("stringprep"),
            ..CommandSpec::DEFAULT
        },
        CommandSpec {
            name: "stringprep::stringprep",
            arity: Arity::exact(2),
            hover: Some(HoverSnippet {
                summary: "Prepare a string according to a registered stringprep profile.",
                synopsis: &["stringprep::stringprep profile string"],
                snippet: "",
                source: "tcllib stringprep package",
                examples: "",
                return_value: "The prepared string.",
            }),
            tcllib_package: Some("stringprep"),
            required_package: Some("stringprep"),
            semantics: SemanticsDeclaration::Declared(
                &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
            ),
            ..CommandSpec::DEFAULT
        },
        CommandSpec {
            name: "stringprep::compare",
            arity: Arity::exact(3),
            hover: Some(HoverSnippet {
                summary: "Compare two strings after applying a stringprep profile.",
                synopsis: &["stringprep::compare profile string1 string2"],
                snippet: "",
                source: "tcllib stringprep package",
                examples: "",
                return_value: "0 if the prepared strings are equal, non-zero otherwise.",
            }),
            tcllib_package: Some("stringprep"),
            required_package: Some("stringprep"),
            semantics: SemanticsDeclaration::Declared(
                &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
            ),
            ..CommandSpec::DEFAULT
        },
    ]
}

/// Options for `stringprep::register`.

const REGISTER_OPTS: &[OptionSpec] = &[
    OptionSpec {
        name: "-mapping",
        value: OptionValue::value("list"),
        detail: "Character mapping tables to apply.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-normalization",
        value: OptionValue::value("form"),
        detail: "The Unicode normalisation form for the profile.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-prohibited",
        value: OptionValue::value("list"),
        detail: "Ranges of prohibited characters.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-prohibitedList",
        value: OptionValue::value("list"),
        detail: "An explicit list of prohibited characters.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-prohibitedCommand",
        value: OptionValue::deferred_command_prefix("command"),
        detail: "A command that decides whether a character is prohibited.",
        ..OptionSpec::DEFAULT
    },
    OptionSpec {
        name: "-prohibitedBidi",
        value: OptionValue::boolean(),
        detail: "Whether to apply the bidirectional-text checks.",
        ..OptionSpec::DEFAULT
    },
];

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(stringprep_specs());
    specs
}
