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

//! `cmdline::typedUsage` command.
use tcl_registry::prelude::*;
const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "cmdline::typedUsage optlist ?usage?",
    ..FormSpec::DEFAULT
}];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "cmdline::typedUsage",
        surface: None,
        arity: Arity::new(1, 2),
        hover: Some(HoverSnippet {
            summary: "Generate a usage string from a typed option specification.",
            synopsis: &["cmdline::typedUsage optlist ?usage?"],
            snippet: "",
            source: "tcllib cmdline package",
            examples: "",
            return_value: "A formatted usage string.",
        }),
        forms: FORMS,
        tcllib_package: Some("cmdline"),
        required_package: Some("cmdline"),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        ..CommandSpec::DEFAULT
    }
}
