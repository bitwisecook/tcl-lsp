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

//! Original native coroutine worklist, without reconstructed operand strings.

use super::{CodegenCtx, NativeEmissionTask, Op, Operand};
use tcl_registry::native_coroutine_compilation::{NativeCoroutineInstruction, NativeCoroutineStep};

impl CodegenCtx<'_> {
    pub(super) fn native_coroutine_tasks(
        &mut self,
        command: &tcl_lexer::NativeScriptCommandWords,
        recipe: NativeCoroutineInstruction,
    ) -> Option<Vec<NativeEmissionTask>> {
        use NativeEmissionTask as Task;
        recipe.steps.into_iter().map(|step| Some(match step {
            NativeCoroutineStep::Word(operand) => Self::native_namespace_word_task(&command.words, operand)?,
            NativeCoroutineStep::CommandWord { bytes, .. } => {
                let entry = self.native_entry?;
                let literal = tcl_registry::native_command_literal::native_compiled_command_name_literal(entry, &bytes).ok()?;
                Task::NativeCommandLiteral(Box::new(literal))
            }
            NativeCoroutineStep::Empty => Task::Literal(Vec::new()),
            NativeCoroutineStep::CurrentNamespace => Task::Operation(Op::CURRENT_NAMESPACE, vec![]),
            NativeCoroutineStep::List(count) => Task::Operation(Op::LIST, vec![Operand::Imm(i32::try_from(count).ok()?)]),
            NativeCoroutineStep::Concat => Task::Operation(Op::LIST_CONCAT, vec![]),
            NativeCoroutineStep::Tailcall { count, legacy } => Task::Operation(if legacy { Op::TAILCALL } else { Op::TAILCALL4 }, vec![Operand::Imm(i32::try_from(count).ok()?)]),
            NativeCoroutineStep::TailcallList => Task::Operation(Op::TAILCALL_LIST, vec![]),
            NativeCoroutineStep::Yield => Task::Operation(Op::YIELD, vec![]),
            NativeCoroutineStep::YieldTo => Task::Operation(Op::YIELD_TO_INVOKE, vec![]),
            NativeCoroutineStep::Name => Task::Operation(Op::CORO_NAME, vec![]),
        })).collect()
    }
}
