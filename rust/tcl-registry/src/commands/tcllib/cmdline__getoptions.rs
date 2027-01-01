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

//! `cmdline::getoptions` command.
use crate::prelude::*;
const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "cmdline::getoptions argvVar optlist ?usage?",
    ..FormSpec::DEFAULT
}];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "cmdline::getoptions",
        surface: None,
        // Reads argvVar, then rewrites it without the options it consumed.
        traits: Traits::READS_BEFORE_WRITE,
        arity: Arity::new(2, 3),
        hover: Some(HoverSnippet {
            summary: "Parse all command-line options according to a specification.",
            synopsis: &["cmdline::getoptions argvVar optlist ?usage?"],
            snippet: "Parses the argument list against the option specification and returns a dictionary of option values.",
            source: "tcllib cmdline package",
            examples: "set options [cmdline::getoptions argv {\n    {verbose \"Turn on verbose output\"}\n    {output.arg \"\" \"Output file\"}\n}]",
            return_value: "A dictionary of parsed option values.",
        }),
        forms: FORMS,
        arg_roles: &[(0, ArgRole::VarWrite)],
        semantics: SemanticsDeclaration::Declared(
            &crate::value_transfer::tcllib::WRITES_UNAUTHORED,
        ),
        tcllib_package: Some("cmdline"),
        required_package: Some("cmdline"),
        ..CommandSpec::DEFAULT
    }
}
