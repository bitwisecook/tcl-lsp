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

/// The `lambda` package — anonymous-proc constructors.

fn lambda_specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "lambda",
            arity: Arity::at_least(2),
            arg_roles: &[(0, ArgRole::ParamList), (1, ArgRole::Body)],
            body_kind: BodyKind::Structural,
            // `DEFERS_BODY`: a lambda *constructor* — it returns a command
            // prefix, it does not run the body. tclsh 8.6.16 / 9.0.4,
            // byte-identical: `proc p {} { lambda {} {error stop}; set
            // ::reached 1 }` sets `::reached`. The body is a definition, and
            // runs in a frame of its own.
            traits: Traits::DEFERS_BODY.union(Traits::BODY_RUNS_IN_OWN_FRAME),
            hover: Some(HoverSnippet {
                summary: "Construct an anonymous procedure (a lambda term).",
                synopsis: &["lambda arguments body ?arg ...?"],
                snippet: "",
                source: "tcllib lambda package",
                examples: "",
                return_value: "A command prefix that applies the lambda.",
            }),
            tcllib_package: Some("lambda"),
            required_package: Some("lambda"),
            ..CommandSpec::DEFAULT
        },
        CommandSpec {
            name: "lambda@",
            arity: Arity::at_least(3),
            arg_roles: &[
                (0, ArgRole::Name),
                (1, ArgRole::ParamList),
                (2, ArgRole::Body),
            ],
            body_kind: BodyKind::Structural,
            // `DEFERS_BODY`, for the same reason as `lambda` above and proved
            // the same way on both oracles.
            traits: Traits::DEFERS_BODY.union(Traits::BODY_RUNS_IN_OWN_FRAME),
            hover: Some(HoverSnippet {
                summary: "Construct an anonymous procedure that runs in a namespace.",
                synopsis: &["lambda@ namespace arguments body ?arg ...?"],
                snippet: "",
                source: "tcllib lambda package",
                examples: "",
                return_value: "A command prefix that applies the lambda.",
            }),
            tcllib_package: Some("lambda"),
            required_package: Some("lambda"),
            ..CommandSpec::DEFAULT
        },
    ]
}

pub fn specs() -> Vec<CommandSpec> {
    let specs = lambda_specs();
    specs
}
