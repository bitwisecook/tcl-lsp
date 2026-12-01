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

//! Transfer a proved source compiler rejection to the runtime admission ABI.
//!
//! Compiler errors have dependencies even though their rejected invocation
//! never reaches runtime dispatch. Retaining only ordinary reached command
//! sites would let a cached error survive replacement of its native handler.

use super::CodegenCtx;
use tcl_compiler::command_binding::SourceNativeCompilationFailure;
use tcl_runtime_api::{NativeCompilationError, NativeCompilationErrorCommand};

/// Project exact presentation without guessing missing source information.
pub(super) fn error(failure: &SourceNativeCompilationFailure) -> Option<NativeCompilationError> {
    let command_contexts = failure
        .contexts
        .iter()
        .map(|context| {
            Some(NativeCompilationErrorCommand {
                text: context.command.clone()?,
                line: context.line_in_chunk.filter(|line| *line != 0)?,
                before_context: context.before_context.clone(),
                after_context: context.after_context.clone(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let body_line = command_contexts.last()?.line;
    Some(NativeCompilationError {
        message: failure.failure.message.clone()?,
        error_code: failure.failure.error_code.clone(),
        command_contexts,
        body_line,
    })
}

/// Record the lookup assumptions of an entry rejection before collecting the
/// function's binding requirements. This is independent of opcode emission.
pub(super) fn retain_dependencies(ctx: &mut CodegenCtx, failure: &SourceNativeCompilationFailure) {
    for dependency in &failure.dependencies {
        ctx.retain_native_compilation_dependency(
            tcl_compiler::registry_invocation::native_compilation_dependency(dependency),
        );
    }
}
