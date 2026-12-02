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

/// The `defer` package — run scripts on scope exit.

fn defer_specs() -> Vec<CommandSpec> {
    vec![
        defer_cmd(
            "defer::defer",
            Arity::at_least(1),
            0,
            &["defer::defer script ?script ...?"],
            "Schedule a script to run when the current scope exits.",
        ),
        defer_cmd(
            "defer::with",
            Arity::at_least(2),
            1,
            &["defer::with vars script"],
            "Schedule a script capturing the named variables at scope exit.",
        ),
        defer_cmd(
            "defer::autowith",
            Arity::exact(1),
            0,
            &["defer::autowith script"],
            "Schedule a script capturing all local variables at scope exit.",
        ),
        CommandSpec {
            name: "defer::cancel",
            arity: Arity::at_least(1),
            hover: Some(HoverSnippet::brief(
                "Cancel one or more previously deferred scripts by id.",
                &["defer::cancel id ?id ...?"],
                "tcllib defer package",
            )),
            tcllib_package: Some("defer"),
            required_package: Some("defer"),
            ..CommandSpec::DEFAULT
        },
    ]
}

/// A `defer::*` command whose trailing argument is a deferred script body.

fn defer_cmd(
    name: &'static str,
    arity: Arity,
    body_index: u8,
    synopsis: &'static [&'static str],
    summary: &'static str,
) -> CommandSpec {
    CommandSpec {
        name,
        arity,
        arg_roles: match body_index {
            0 => &[(0, ArgRole::Body)],
            1 => &[(1, ArgRole::Body)],
            _ => &[],
        },
        // `DEFERS_BODY`: the package's whole point is that the script runs at
        // *scope exit*, not here. tclsh 8.6.16 and 9.0.4, byte-identical, for
        // all three forms: with `proc p {} { defer::defer error stop; set
        // ::reached 1 }`, `::reached` is set — the statement after the
        // registration runs.
        traits: Traits::DEFERS_BODY,
        hover: Some(HoverSnippet::brief(
            summary,
            synopsis,
            "tcllib defer package",
        )),
        tcllib_package: Some("defer"),
        required_package: Some("defer"),
        ..CommandSpec::DEFAULT
    }
}

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(defer_specs());
    specs
}
