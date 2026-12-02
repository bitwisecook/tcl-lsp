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

//! Jim source command.

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

/// Current Jim reads one filename; native encoding and `-nopkg` options are absent.
pub fn jim_spec() -> CommandSpec {
    let mut command = tcl_dialect_tcl::jim_base::source();
    command.surface = Some(tcl_dialect::surface![SpecSurface::core_in(
        tcl_dialect::model::Family::Jim,
        &[("0.84", None)]
    )]);
    command.arity = Arity::exact(1);
    command.command_forms = &command.command_forms[..1];
    command.forms = &[FormSpec {
        synopsis: "source fileName",
        ..FormSpec::DEFAULT
    }];
    command.options = &[];
    command.option_relations = &[];
    command.hover = Some(HoverSnippet {
        summary: "Evaluate a file in the current frame",
        synopsis: &["source fileName"],
        snippet: "Reads and evaluates the selected file in the caller's variable frame. A return ends file evaluation; errors and other native completion codes propagate. Encoding and -nopkg options are not accepted.",
        source: "Jim 0.84 Jim_SourceCoreCommand / Jim_EvalFile",
        examples: "source library.tcl",
        return_value: "Native command result",
    });
    command
}
