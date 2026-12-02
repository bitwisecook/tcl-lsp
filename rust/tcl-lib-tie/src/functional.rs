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

/// The `tie` package — tie an array variable to a persistent data source.

fn tie_specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "tie::tie",
            arity: Arity::at_least(2),
            arg_roles: &[(0, ArgRole::VarWrite)],
            hover: Some(HoverSnippet {
                summary: "Tie an array variable to a persistent data source.",
                synopsis: &["tie::tie arrayvarname options... dstype dsname..."],
                snippet: "",
                source: "tcllib tie package",
                examples: "",
                return_value: "A token identifying the tie.",
            }),
            tcllib_package: Some("tie"),
            required_package: Some("tie"),
            semantics: SemanticsDeclaration::Declared(&crate::semantics::TIE),
            ..CommandSpec::DEFAULT
        },
        CommandSpec {
            name: "tie::untie",
            arity: Arity::new(1, 2),
            arg_roles: &[(0, ArgRole::VarWrite)],
            hover: Some(HoverSnippet::brief(
                "Break the tie between an array variable and its data source.",
                &["tie::untie arrayvarname ?token?"],
                "tcllib tie package",
            )),
            tcllib_package: Some("tie"),
            required_package: Some("tie"),
            semantics: SemanticsDeclaration::Declared(&crate::semantics::UNTIE),
            ..CommandSpec::DEFAULT
        },
        CommandSpec {
            name: "tie::info",
            arity: Arity::at_least(1),
            arg_values: &[(0, TIE_INFO_METHODS)],
            closed_value_args: &[0],
            hover: Some(HoverSnippet::brief(
                "Query the tie subsystem (ties / types / type).",
                &["tie::info ties arrayvarname | tie::info types | tie::info type dstype"],
                "tcllib tie package",
            )),
            tcllib_package: Some("tie"),
            required_package: Some("tie"),
            ..CommandSpec::DEFAULT
        },
        CommandSpec {
            name: "tie::register",
            arity: Arity::exact(3),
            hover: Some(HoverSnippet::brief(
                "Register a data-source class command under a type name.",
                &["tie::register dsclasscmd as dstype"],
                "tcllib tie package",
            )),
            tcllib_package: Some("tie"),
            required_package: Some("tie"),
            ..CommandSpec::DEFAULT
        },
    ]
}

/// The `tie::info` methods (a closed subcommand set).

const TIE_INFO_METHODS: &[ArgValue] = &[
    ArgValue {
        value: "ties",
        detail: "List the tokens tied to an array variable.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "types",
        detail: "List the registered data-source types.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "type",
        detail: "Return the class command for a data-source type.",
        ..ArgValue::DEFAULT
    },
];

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(tie_specs());
    specs
}
