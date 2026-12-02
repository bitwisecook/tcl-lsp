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

/// The `base32::core` package — building blocks for base32 codecs.

fn base32_core_specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "base32::core::define",
            arity: Arity::exact(4),
            arg_roles: &[
                (1, ArgRole::VarWrite),
                (2, ArgRole::VarWrite),
                (3, ArgRole::VarWrite),
            ],
            hover: Some(HoverSnippet::brief(
                "Build the forward / backward maps for a base32 variant.",
                &["base32::core::define map forwvar backwvar ivar"],
                "tcllib base32::core package",
            )),
            tcllib_package: Some("base32::core"),
            required_package: Some("base32::core"),
            semantics: SemanticsDeclaration::Declared(&crate::semantics::WRITES_UNAUTHORED),
            ..CommandSpec::DEFAULT
        },
        CommandSpec {
            name: "base32::core::valid",
            arity: Arity::exact(3),
            arg_roles: &[(2, ArgRole::VarWrite)],
            hover: Some(HoverSnippet::brief(
                "Test whether a string is a valid base32 encoding.",
                &["base32::core::valid string pattern mvar"],
                "tcllib base32::core package",
            )),
            tcllib_package: Some("base32::core"),
            required_package: Some("base32::core"),
            semantics: SemanticsDeclaration::Declared(&crate::semantics::WRITES_UNAUTHORED),
            ..CommandSpec::DEFAULT
        },
    ]
}

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(base32_core_specs());
    specs
}
