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

//! Jim error command.

use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

pub fn jim_spec() -> CommandSpec {
    let mut command = tcl_dialect_tcl::jim_base::error();
    command.surface = Some(tcl_dialect::surface![SpecSurface::core_in(
        tcl_dialect::model::Family::Jim,
        &[("0.84", None)]
    )]);
    command.arity = Arity::new(1, 2);
    command.forms = &[FormSpec {
        synopsis: "error message ?stacktrace?",
        ..FormSpec::DEFAULT
    }];
    command.hover = Some(HoverSnippet {
        summary: "Generate a Jim error",
        synopsis: &["error message ?stacktrace?"],
        snippet: "Raises an error with the selected message and optional raw stack trace. The error code is NONE; a third error-code operand is not accepted.",
        source: "Jim 0.84 Jim_ErrorCoreCommand",
        examples: "error BOOM",
        return_value: "Native command result",
    });
    command.native_compilation = Some(tcl_registry::native_compilation::NativeCompilationSpec {
        grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
        operation: tcl_registry::SemanticOperationId::Invoke,
        body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
    });
    command
}
