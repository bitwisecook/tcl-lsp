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

//! Original compiled private names, ordered operands and late ordinary lookup.

use super::super::ArgLoc;
use super::{
    line_of, obj, unavailable, BodyExecution, BodyListArguments, BodyListFrame, Builder, Code,
    CommandInstruction, HashMap, Interp, NamespaceOperand, NativeBodyArtifact, NativeCompilerWords,
    ValueError, WordInstruction,
};
use crate::interp::native_arguments::OriginalArguments;
use tcl_native_model::native_compilation::NativeNamedInvocationProtocol;
use tcl_native_model::native_instruction_plan::{
    NativeNamedInvocationInstruction, NativeNamedInvocationWord,
};

pub(super) struct NamedOperation {
    recipe: NativeNamedInvocationInstruction,
    head: usize,
    operands: Vec<NamespaceOperand>,
    pub(super) prepared_words: HashMap<usize, WordInstruction>,
}

impl Builder<'_> {
    fn named_command_literal(
        &mut self,
        bytes: &[u8],
        prerequisite: Option<
            &tcl_runtime_api::native_compilation::NativeCommandCompilerPrerequisite,
        >,
    ) -> Result<usize, ValueError> {
        match prerequisite {
            Some(prerequisite) => self.retained_selected_command_literal(bytes, prerequisite),
            None => self.selected_command_literal(bytes),
        }
    }

    pub(super) fn named_operation(
        &mut self,
        captured: &NativeCompilerWords<'_>,
        recipe: NativeNamedInvocationInstruction,
        prerequisite: Option<
            &tcl_runtime_api::native_compilation::NativeCommandCompilerPrerequisite,
        >,
        depth: u32,
    ) -> Result<NamedOperation, tcl_cmd_core::CmdError> {
        self.prepare_control_steps(captured, &recipe.preparations, depth)?;
        let direct = recipe.protocol == NativeNamedInvocationProtocol::Direct;
        let head = if direct {
            Some(self.named_command_literal(&recipe.name, prerequisite)?)
        } else {
            None
        };
        let mut prepared_words = HashMap::new();
        let mut operands = Vec::with_capacity(recipe.words.len());
        for word in &recipe.words {
            operands.push(match word {
                NativeNamedInvocationWord::Original(tcl_native_model::native_compiler_word_projection::NativeCompilerWordOperand::Original(0)) => {
                    prepared_words.insert(0, self.namespace_word(captured, 0, false, depth)?);
                    NamespaceOperand::Original(0)
                }
                NativeNamedInvocationWord::Original(operand) => self.namespace_operand(captured, operand, &mut prepared_words, depth)?,
                NativeNamedInvocationWord::Replacement(bytes) => NamespaceOperand::Literal(self.literals.intern_bytes(bytes)),
            });
        }
        let head = match head {
            Some(head) => head,
            None => self.named_command_literal(&recipe.name, prerequisite)?,
        };
        Ok(NamedOperation {
            recipe,
            head,
            operands,
            prepared_words,
        })
    }
}

impl Interp {
    pub(super) fn execute_body_named(
        &mut self,
        artifact: &NativeBodyArtifact,
        command: &CommandInstruction,
        named: &NamedOperation,
        execution: &mut BodyExecution,
    ) -> Result<Code, Code> {
        let original_operation =
            OriginalArguments::enter(self, &[]).map_err(|first| self.report_cmd_error(first))?;
        let frame = BodyListFrame::capture(self);
        frame
            .check(self, &original_operation)
            .map_err(|first| self.report_cmd_error(first))?;
        let outcome = (|| {
            let rewrite = named.recipe.protocol == NativeNamedInvocationProtocol::EnsembleRewrite;
            let direct_head = (!rewrite).then(|| {
                obj::Owned::retain(
                    artifact
                        .literals
                        .original(named.head)
                        .expect("compiled private name"),
                )
            });
            let mut values = Vec::with_capacity(named.operands.len());
            let mut originals = Vec::with_capacity(named.operands.len());
            for (operand, expanded) in named.operands.iter().zip(&named.recipe.expanded) {
                frame
                    .check(self, &original_operation)
                    .map_err(|first| self.report_cmd_error(first))?;
                let value = self.body_namespace_operand(artifact, command, operand, execution)?;
                frame
                    .check(self, &original_operation)
                    .map_err(|first| self.report_cmd_error(first))?;
                if execution.done {
                    return Ok(Code::Ok);
                }
                if *expanded {
                    let captured = BodyListArguments::capture(self, value.as_ptr(), None)
                        .map_err(|first| self.report_cmd_error(first))?;
                    let members = captured
                        .members(self, artifact.stamp.source_protocol)
                        .map_err(|first| self.report_cmd_error(first))?;
                    originals.extend(std::iter::repeat_n(None, members.len()));
                    values.extend(members.into_iter().map(obj::Owned::retain));
                } else {
                    originals.push(match operand {
                        NamespaceOperand::Original(index) => Some(&command.words[*index]),
                        NamespaceOperand::Literal(_) => None,
                    });
                    values.push(value);
                }
            }
            frame
                .check(self, &original_operation)
                .map_err(|first| self.report_cmd_error(first))?;
            let head = direct_head.unwrap_or_else(|| {
                obj::Owned::retain(
                    artifact
                        .literals
                        .original(named.head)
                        .expect("compiled private name"),
                )
            });
            let arguments = if rewrite {
                values
                    .get(named.recipe.arguments_from + 1..)
                    .ok_or_else(|| {
                        self.report_cmd_error(
                            unavailable("native named rewrite operand layout").into(),
                        )
                    })?
            } else {
                &values
            };
            let mut argv = Vec::with_capacity(arguments.len() + 1);
            argv.push(head.as_ptr());
            argv.extend(arguments.iter().map(obj::Owned::as_ptr));
            let root = rewrite
                && self.begin_ensemble_rewrite(values.to_vec(), named.recipe.arguments_from + 1, 1);
            let file = self
                .cmd_frames
                .borrow()
                .last()
                .and_then(|frame| frame.file.clone());
            let mut added = 0;
            if file.is_some() {
                for (word, value) in originals.iter().zip(&values) {
                    if let Some(word) = word.filter(|word| word.literal.is_some()) {
                        let line = self
                            .cmd_frames
                            .borrow()
                            .last()
                            .map_or(0, |frame| frame.line_base)
                            + line_of(
                                artifact.image.bytes(),
                                word.original.span().start() as usize,
                            );
                        self.arg_locs.borrow_mut().push(ArgLoc {
                            object: value.as_ptr(),
                            file: file.clone(),
                            line,
                            direct: false,
                        });
                        added += 1;
                    }
                }
            }
            frame
                .check(self, &original_operation)
                .map_err(|first| self.report_cmd_error(first))?;
            let code = if rewrite {
                self.dispatch_invoke(&argv)
            } else {
                self.dispatch(&argv)
            };
            let cleared = if root {
                self.clear_ensemble_rewrite_checked()
            } else {
                Ok(())
            };
            if added != 0 {
                let mut locations = self.arg_locs.borrow_mut();
                let length = locations.len() - added;
                locations.truncate(length);
            }
            if let Err(first) = cleared {
                return Err(self.refuse_native_execution(first));
            }
            Ok(code)
        })();
        frame
            .check(self, &original_operation)
            .map_err(|first| self.report_cmd_error(first))?;
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interp::native_body_artifact::cache;
    use crate::interp::native_body_artifact::Operation;

    #[test]
    fn compiled_named_invocations_retain_original_headers_and_late_lookup() {
        for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            let mut interp = super::super::tests::interpreter(profile);
            assert_eq!(
                interp.eval_str(b"proc p {} {set before 1; info locals}"),
                Code::Ok
            );
            assert_eq!(interp.eval_str(b"p"), Code::Ok);
            assert_eq!(interp.result_bytes(), b"before", "{profile}");
            let procedure = interp.proc_def(b"p").unwrap();
            let artifact =
                cache(procedure.body.as_ptr()).expect("authentic named instruction artifact");
            let named = artifact
                .scripts
                .values()
                .flat_map(|script| &script.commands)
                .find_map(|command| match &command.operation {
                    Operation::NamedInvocation(named) => Some(named),
                    _ => None,
                })
                .unwrap();
            let header = artifact.literals.original(named.head).unwrap();
            assert_eq!(
                crate::dict::native_object_bytes(header, artifact.stamp.source_protocol).unwrap(),
                named.recipe.name
            );
            assert_eq!(interp.eval_str(b"p"), Code::Ok);
            assert_eq!(artifact.literals.original(named.head), Some(header));
            assert_eq!(interp.eval_str(b"proc q {} {array unset a [proc ::tcl::array::unset args {return REPLACED}; set pat *]}"), Code::Ok);
            assert_eq!(interp.eval_str(b"q"), Code::Ok);
            assert_eq!(
                interp.result_bytes(),
                b"REPLACED",
                "{profile}: late private lookup after original argv"
            );
        }
    }
}
