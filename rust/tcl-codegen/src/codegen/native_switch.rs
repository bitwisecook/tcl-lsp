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

//! Original native switch arm emission on the same compiler work stack.
use super::{CodegenCtx, NativeEmissionTask as Task, Op, Operand};
use tcl_registry::native_switch_compilation::{
    NativeSwitchInstruction, NativeSwitchMatch, NativeSwitchMode,
};
impl CodegenCtx<'_> {
    fn native_switch_table_tasks(
        recipe: &NativeSwitchInstruction,
        image: &tcl_lexer::SourceImage,
        config: tcl_lexer::LexerConfig,
        labels: &[String],
        end: &str,
        fallback: &str,
    ) -> Vec<Task> {
        let mut tasks = Vec::new();
        if recipe.nocase && recipe.mode == NativeSwitchMode::Exact {
            tasks.push(Task::SwitchOperation(Op::STR_LOWER, vec![], recipe.version));
        }
        let mut bytes = std::collections::HashMap::new();
        let mut integers = std::collections::HashMap::new();
        for (index, arm) in recipe.arms.iter().enumerate() {
            if recipe.terminal_default && index + 1 == recipe.arms.len() {
                continue;
            }
            let label = labels[arm.target].clone();
            if let Some(integer) = arm.integer {
                integers.entry(integer).or_insert(label);
            } else {
                let key = if recipe.nocase {
                    tcl_syntax::native_glob::lower_c_string_bytes(recipe.version, &arm.pattern)
                } else {
                    tcl_core_types::c_string_extent(&arm.pattern).to_vec()
                };
                bytes.entry(key).or_insert(label);
            }
        }
        tasks.push(Task::SwitchTable(
            recipe.version,
            recipe.mode == NativeSwitchMode::Integer,
            bytes,
            integers,
        ));
        let default = if recipe.terminal_default {
            labels.last().unwrap().clone()
        } else {
            fallback.to_owned()
        };
        tasks.push(Task::Operation(Op::JUMP4, vec![Operand::Label(default)]));
        for (index, arm) in recipe.arms.iter().enumerate() {
            if arm.body.is_none() || !arm.compile_body {
                continue;
            }
            tasks.push(Task::Label(labels[index].clone()));
            tasks.push(Task::Script(image.clone(), arm.body.unwrap(), config));
            tasks.push(Task::Operation(
                Op::JUMP4,
                vec![Operand::Label(end.to_owned())],
            ));
        }
        tasks
    }
    fn native_switch_match_tasks(
        &mut self,
        recipe: &NativeSwitchInstruction,
        image: &tcl_lexer::SourceImage,
        config: tcl_lexer::LexerConfig,
        labels: &[String],
        end: &str,
    ) -> Vec<Task> {
        let mut tasks = Vec::new();
        for (index, arm) in recipe.arms.iter().enumerate() {
            let next = self.fresh_label("native_switch_next");
            match &arm.matcher {
                NativeSwitchMatch::Always => {
                    let op = if recipe.terminal_default && index + 1 == recipe.arms.len() {
                        Op::JUMP4
                    } else {
                        tasks.push(Task::Literal(b"1".to_vec()));
                        Op::JUMP_TRUE4
                    };
                    tasks.push(Task::Operation(
                        op,
                        vec![Operand::Label(labels[arm.target].clone())],
                    ));
                }
                NativeSwitchMatch::Glob(pattern)
                | NativeSwitchMatch::Equal(pattern)
                | NativeSwitchMatch::Regexp(pattern) => {
                    tasks.push(Task::Literal(pattern.clone()));
                    tasks.push(Task::Operation(Op::OVER, vec![Operand::Imm(1)]));
                    let (op, flags) = match &arm.matcher {
                        NativeSwitchMatch::Glob(_) => {
                            (Op::STR_MATCH, vec![Operand::Imm(i32::from(recipe.nocase))])
                        }
                        NativeSwitchMatch::Regexp(_) => (
                            Op::REGEXP,
                            vec![Operand::Imm(3 | if recipe.nocase { 8 } else { 0 })],
                        ),
                        _ => (Op::STR_EQ, vec![]),
                    };
                    tasks.push(Task::SwitchOperation(op, flags, recipe.version));
                    tasks.push(Task::Operation(
                        Op::JUMP_TRUE4,
                        vec![Operand::Label(labels[arm.target].clone())],
                    ));
                }
                _ => unreachable!("table matcher"),
            }
            tasks.push(Task::Label(next));
            // Native bodies are compiled in arm order, after each test;
            // a fallthrough test jumps directly to the next real body.
            if let Some(body) = arm.body {
                let skip = self.fresh_label("native_switch_skip_body");
                tasks.push(Task::Operation(
                    Op::JUMP4,
                    vec![Operand::Label(skip.clone())],
                ));
                tasks.push(Task::Label(labels[index].clone()));
                tasks.push(Task::Operation(Op::POP, vec![]));
                tasks.push(Task::Script(image.clone(), body, config));
                tasks.push(Task::Operation(
                    Op::JUMP4,
                    vec![Operand::Label(end.to_owned())],
                ));
                tasks.push(Task::Label(skip));
            }
        }
        tasks.push(Task::Operation(Op::POP, vec![]));
        tasks
    }
    pub(super) fn native_switch_tasks(
        &mut self,
        command: &tcl_lexer::NativeScriptCommandWords,
        recipe: &NativeSwitchInstruction,
    ) -> Vec<Task> {
        use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand;
        let image = command.words[0].image().clone();
        let config = command.words[0].config();
        let mut tasks = vec![match &recipe.subject {
            NativeCompilerWordOperand::Original(index) => Task::Word(command.words[*index].clone()),
            NativeCompilerWordOperand::LiteralExpansion { value, .. } => {
                Task::Literal(value.clone())
            }
        }];
        let end = self.fresh_label("native_switch_end");
        let fallback = self.fresh_label("native_switch_default");
        let labels = recipe
            .arms
            .iter()
            .map(|_| self.fresh_label("native_switch_arm"))
            .collect::<Vec<_>>();
        let table = matches!(
            recipe.mode,
            NativeSwitchMode::Exact | NativeSwitchMode::Integer
        );
        tasks.extend(if table {
            Self::native_switch_table_tasks(recipe, &image, config, &labels, &end, &fallback)
        } else {
            self.native_switch_match_tasks(recipe, &image, config, &labels, &end)
        });
        if !recipe.terminal_default {
            tasks.push(Task::Label(fallback));
            tasks.push(Task::Literal(Vec::new()));
        }
        tasks.push(Task::Label(end));
        tasks
    }
}
