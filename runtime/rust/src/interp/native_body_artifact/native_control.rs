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

//! Retained original expression operands and structured native control ranges.
use super::native_list_conversion::BodyObjectOperation;
use super::{
    obj, unavailable, ArenaInstruction, BodyExecution, Builder, Code, CommandInstruction,
    EvaluatedTarget, ExecutablePartArena, HashMap, Interp, NativeBodyArtifact, NativeCompilerWords,
    Span,
};
use std::collections::HashSet;
#[cfg(have_tommath)]
use std::rc::Rc;
#[cfg(have_tommath)]
use tcl_lexer::{ExecutablePart, SourceImage};
use tcl_native_model::native_control_compilation::{
    NativeControlCompilation, NativeControlOutcome,
};
use tcl_native_model::native_control_instructions::{
    NativeControlBody, NativeControlInstruction, NativeControlTest,
};
use tcl_native_model::native_expression_program::{NativeExpressionProgram, NativeExpressionTree};
use tcl_syntax::expr::ExprNode;
#[cfg(have_tommath)]
use tcl_syntax::value::ValueError;

pub(super) struct PreparedNativeExpression {
    #[cfg_attr(not(have_tommath), allow(dead_code))]
    program: NativeExpressionProgram,
    literals: HashMap<(u32, u32), usize>,
    arenas: HashMap<u32, ArenaInstruction>,
    commands: HashMap<u32, Span>,
    function_heads: HashMap<u32, usize>,
    fixed_functions: HashMap<u32, tcl_runtime_api::native_compilation::NativeMathFunctionBinding>,
    rejected: Option<(usize, usize)>,
    #[cfg_attr(not(have_tommath), allow(dead_code))]
    folded: HashMap<tcl_syntax::expr::NativeExprNode, Result<usize, (usize, usize)>>,
    logical_left84: HashMap<tcl_syntax::expr::NativeExprNode, [usize; 2]>,
    /// The `!x` nodes a jump consumes by testing `x`.
    jump_negations: HashSet<tcl_syntax::expr::NativeExprNode>,
}

fn is_negation(node: &tcl_syntax::expr::NativeExprNode) -> bool {
    matches!(node, ExprNode::Unary { op, .. } if *op == tcl_syntax::expr::UnaryOp::Not)
}

enum BodyExpressionUse {
    Command,
    Condition,
}

#[cfg(have_tommath)]
struct ConstantExpressionContext {
    // Literal cleanup runs while the actual original entry is still held.
    literals: HashMap<(u32, u32), obj::Owned>,
    _scope: crate::interp::native_operation_currency::NativeOperationScope,
    interpreter: Interp,
    dialect: tcl_native_model::InvocationDialect,
    host: Rc<dyn tcl_platform::Host>,
}
#[cfg(have_tommath)]
impl ConstantExpressionContext {
    fn prepare(
        tree: &tcl_syntax::expr::NativeExprNode,
        interpreter: &Interp,
    ) -> Result<Self, ValueError> {
        let scope =
            crate::interp::native_operation_currency::NativeOperationScope::enter(interpreter)
                .map_err(|first| {
                    interpreter.clone().refuse_native_execution(first);
                    unavailable("original constant expression entry")
                })?;
        let dialect = interpreter.native_invocation_dialect();
        let host = interpreter.host();
        let current = || {
            scope
                .currency()
                .ensure_current_or_refuse()
                .map_err(|_| unavailable("original constant expression currency"))
        };
        let mut literals = HashMap::new();
        let mut pending = vec![tree];
        while let Some(node) = pending.pop() {
            current()?;
            match node {
                ExprNode::Literal { text, start, end } => {
                    let original = obj::Owned::fresh(obj::new_string_bytes(text));
                    let text = core::str::from_utf8(text)
                        .map_err(|_| unavailable("native constant numeral bytes"))?;
                    if let Some(number) = tcl_syntax::number::parse_whole_with(
                        text,
                        tcl_syntax::number::ParseFlags::for_syntax(dialect.numbers),
                    ) {
                        obj::adopt_native_scalar_cache(
                            original.as_ptr(),
                            tcl_syntax::scalar_getter::NativeScalarCache::Number(number),
                            dialect
                                .native_scalar_getter_protocol()
                                .ok_or(ValueError::ScalarNumericInputUnavailable)?,
                        )?;
                    }
                    literals.insert((*start, *end), original);
                }
                ExprNode::String { text, start, end } => {
                    let text = core::str::from_utf8(text)
                        .map_err(|_| unavailable("native constant string bytes"))?;
                    let text = tcl_syntax::expr::fixed_string_operand(text)
                        .ok_or_else(|| unavailable("native constant string preparation"))?;
                    literals.insert(
                        (*start, *end),
                        obj::Owned::fresh(obj::new_string_bytes(text.as_bytes())),
                    );
                }
                ExprNode::Unary { operand, .. } => pending.push(operand),
                ExprNode::Binary { left, right, .. } => {
                    pending.push(right);
                    pending.push(left);
                }
                ExprNode::Ternary {
                    condition,
                    true_branch,
                    false_branch,
                } => {
                    pending.push(false_branch);
                    pending.push(true_branch);
                    pending.push(condition);
                }
                _ => return Err(unavailable("native constant expression leaf")),
            }
        }
        current()?;
        Ok(Self {
            literals,
            _scope: scope,
            interpreter: interpreter.clone(),
            dialect,
            host,
        })
    }
}
#[cfg(have_tommath)]
impl crate::expr::ExprCtx for ConstantExpressionContext {
    fn boolean_interpreter(&mut self) -> Option<&mut Interp> {
        Some(&mut self.interpreter)
    }
    fn numeric_host(&self) -> Option<Rc<dyn tcl_platform::Host>> {
        Some(Rc::clone(&self.host))
    }
    fn invocation_dialect(&self) -> tcl_native_model::InvocationDialect {
        self.dialect
    }
    fn compiled_literal(&mut self, start: u32, end: u32) -> Option<obj::Owned> {
        self.literals.get(&(start, end)).cloned()
    }
    fn read_var(&mut self, _name: &str) -> Result<obj::Owned, crate::expr_error::ExprError> {
        Err(crate::expr_error::ExprError::host_refusal(
            unavailable("native constant expression variable")
                .native_access_refusal()
                .expect("typed refusal"),
        ))
    }
    fn eval_command(&mut self, _script: &str) -> Result<obj::Owned, crate::expr_error::ExprError> {
        Err(crate::expr_error::ExprError::host_refusal(
            unavailable("native constant expression script")
                .native_access_refusal()
                .expect("typed refusal"),
        ))
    }
    fn call_function(
        &mut self,
        _name: &str,
        _args: &[obj::Owned],
    ) -> Result<obj::Owned, crate::expr_error::ExprError> {
        Err(crate::expr_error::ExprError::host_refusal(
            unavailable("native constant expression function")
                .native_access_refusal()
                .expect("typed refusal"),
        ))
    }
}

pub(super) struct ControlOperation {
    pub(super) recipe: NativeControlCompilation<NativeControlInstruction>,
    pub(super) prepared: super::native_control_preparation::PreparedControlOperands,
    names: HashMap<Vec<u8>, usize>,
    empty: Option<usize>,
    zero: Option<usize>,
}
pub(super) struct ExpressionOperation {
    recipe: tcl_native_model::native_expression_program::NativeExpressionInstruction,
    pub(super) prepared: super::native_control_preparation::PreparedControlOperands,
    static_program: Option<PreparedNativeExpression>,
    separator: Option<usize>,
}

impl Builder<'_> {
    fn expression_syntax_message(&mut self, message: &[u8]) -> usize {
        if self
            .interp
            .native_invocation_dialect()
            .native_return_options_application(
                tcl_native_model::native_return_options::NativeReturnOptionsApplication::Syntax,
            )
            .is_some_and(|recipe| recipe.syntax_options_share_message())
        {
            self.literals.register_unshared(message)
        } else {
            self.literals.intern_bytes(message)
        }
    }

    /// The options `TclCompileSyntaxError` stores: `Tcl_GetReturnOptions` of the
    /// failure, whose `-errorinfo` 9.1 shares with an unextended message.
    fn expression_syntax_options(
        &mut self,
        error_code: Option<Vec<u8>>,
        error_info: Vec<u8>,
        message: Option<usize>,
    ) -> usize {
        use tcl_runtime_api::native_return_literal::{
            NativeKnownWordLiteral, NativeReturnOptionsLiteral,
        };
        let shared = message.filter(|_| {
            self.interp
                .native_invocation_dialect()
                .native_return_options_application(
                    tcl_native_model::native_return_options::NativeReturnOptionsApplication::Syntax,
                )
                .is_some_and(|recipe| recipe.syntax_options_share_message())
        });
        let mut words = vec![
            b"-code".to_vec(),
            b"1".to_vec(),
            b"-level".to_vec(),
            b"0".to_vec(),
            b"-errorcode".to_vec(),
            error_code.unwrap_or_else(|| b"NONE".to_vec()),
        ];
        if shared.is_none() {
            words.extend([
                b"-errorinfo".to_vec(),
                error_info,
                b"-errorline".to_vec(),
                b"1".to_vec(),
            ]);
        }
        let options = self
            .literals
            .register_private_return_options(NativeReturnOptionsLiteral {
                protocol: self.stamp.source_protocol,
                size: words.len() / 2 - 2,
                words: words
                    .into_iter()
                    .map(|bytes| NativeKnownWordLiteral {
                        pieces: vec![bytes],
                        composite: false,
                    })
                    .collect(),
                code: 1,
                level: 0,
                retains_controls: true,
            });
        if let Some(message) = shared {
            self.literals.retain_syntax_error_info(options, message);
        }
        options
    }

    pub(super) fn expression_operation(
        &mut self,
        captured: &NativeCompilerWords<'_>,
        recipe: tcl_native_model::native_expression_program::NativeExpressionInstruction,
        depth: u32,
    ) -> Result<ExpressionOperation, tcl_cmd_core::CmdError> {
        let static_program = recipe
            .program
            .as_ref()
            .map(|program| self.prepare_body_expression(program, depth))
            .transpose()?;
        let visits = if static_program.is_some() {
            Vec::new()
        } else {
            recipe
                .operands
                .iter()
                .cloned()
                .map(tcl_native_model::native_control_compilation::NativeControlPreparationStep::Word)
                .collect::<Vec<_>>()
        };
        let prepared = self.prepare_control_steps(captured, &visits, depth)?;
        let separator = (recipe.operands.len() > 1).then(|| self.literals.intern_bytes(b" "));
        Ok(ExpressionOperation {
            recipe,
            prepared,
            static_program,
            separator,
        })
    }
    pub(super) fn prepare_body_expression(
        &mut self,
        program: &NativeExpressionProgram,
        depth: u32,
    ) -> Result<PreparedNativeExpression, tcl_cmd_core::CmdError> {
        let mut prepared = PreparedNativeExpression {
            program: program.clone(),
            literals: HashMap::new(),
            arenas: HashMap::new(),
            commands: HashMap::new(),
            function_heads: HashMap::new(),
            fixed_functions: HashMap::new(),
            rejected: None,
            folded: HashMap::new(),
            logical_left84: HashMap::new(),
            jump_negations: HashSet::new(),
        };
        let NativeExpressionTree::Parsed(tree) = &program.tree else {
            if self.stamp.physical == tcl_dialect::TclVersion::V8_4 {
                let NativeExpressionTree::Rejected {
                    message,
                    error_code,
                } = &program.tree
                else {
                    unreachable!()
                };
                return Err((self.reject_native_compilation(
                    tcl_native_model::native_compilation::NativeCompilationFailure {
                        message: String::from_utf8(message.clone()).ok(),
                        error_code: error_code
                            .as_ref()
                            .and_then(|bytes| String::from_utf8(bytes.clone()).ok()),
                        error_info: None,
                    },
                ))
                .into());
            }
            if !program.evaluation_policy_matches(
                self.stamp.expression_policy.as_ref(),
                tcl_native_model::InvocationDialect::for_version(self.stamp.physical),
            ) {
                return Err((unavailable("native expression error evaluation policy")).into());
            }
            let NativeExpressionTree::Rejected {
                message,
                error_code,
            } = &program.tree
            else {
                unreachable!()
            };
            let mut info = message.clone();
            info.extend(tcl_syntax::expr::ExprSyntaxError::error_info_frame_bytes(
                &program.source,
            ));
            let message = self.expression_syntax_message(message);
            let options = self.expression_syntax_options(error_code.clone(), info, None);
            prepared.rejected = Some((message, options));
            return Ok(prepared);
        };
        if self.stamp.physical.jumps_on_negated_operand() {
            prepared.jump_negations = tree
                .jump_operands()
                .into_iter()
                .filter(|node| is_negation(node))
                .cloned()
                .collect();
        }
        let physical = tcl_native_model::InvocationDialect::for_version(self.stamp.physical);
        if tcl_native_model::native_expression_program::expression_program_emission_for_policy(
            program,
            self.stamp.expression_policy.as_ref(),
            physical,
        ) != tcl_native_model::native_expression_program::ExpressionProgramEmission::Native
        {
            return Err((unavailable("native expression evaluation policy")).into());
        }
        enum Preparation<'a> {
            Node(&'a tcl_syntax::expr::NativeExprNode),
            LogicalLeft84(&'a tcl_syntax::expr::NativeExprNode),
            Failure(tcl_native_model::native_compilation::NativeCompilationFailure),
        }
        let mut pending = vec![Preparation::Node(tree)];
        while let Some(preparation) = pending.pop() {
            let node = match preparation {
                Preparation::Node(node) => node,
                Preparation::LogicalLeft84(node) => {
                    let zero = self.literals.intern_bytes(b"0");
                    let one = self.literals.intern_bytes(b"1");
                    prepared.logical_left84.insert(node.clone(), [zero, one]);
                    continue;
                }
                Preparation::Failure(failure) => {
                    return Err((self.reject_native_compilation(failure)).into());
                }
            };
            #[cfg(have_tommath)]
            if tcl_registry::runtime_expr_validation::native_expression_pooled_subtrees(
                node,
                program.context.native_syntax,
            )
            .is_some_and(|trees| trees.first().is_some_and(|tree| *tree == node))
            {
                let mut context = ConstantExpressionContext::prepare(node, self.interp)?;
                let value = if node == tree && program.keeps_constant_spelling() {
                    crate::expr::eval_compiled_expression_node(node, &mut context)
                } else {
                    crate::expr::eval_compiler_constant(node, &mut context)
                };
                let folded = match value {
                    Ok(original) => {
                        let index = if tcl_native_model::native_expression_program::native_expression_boolean_operator(node) {
                            let boolean = crate::typed_value::native_boolean_for_interp(self.interp, original.as_ptr(),
                                tcl_native_model::native_boolean_truth::NativeBooleanTruthPurpose::ConditionalJump).map_err(|error| {
                                    if let Some(first) = error.native_execution_refusal().cloned().or_else(|| error.native_access_refusal().map(tcl_runtime_api::NativeExecutionError::from)) {
                                        self.interp.refuse_native_execution(first);
                                    }
                                    error.native_access_refusal().map_or_else(
                                        || unavailable("native folded Boolean producer"),
                                        ValueError::from)
                                })?;
                            if tcl_native_model::native_expression_program::native_expression_private_logical_boolean85(node, self.stamp.physical) {
                                self.literals.register_private_logical_boolean85(boolean)
                            } else {
                                self.literals.intern_bytes(if boolean { b"1" } else { b"0" })
                            }
                        } else {
                            if obj::has_string_rep(original.as_ptr()) {
                                let bytes = obj::bytes_of(original.as_ptr());
                                match obj::native_scalar_cache(original.as_ptr())? {
                                    Some(tcl_syntax::scalar_getter::NativeScalarCache::Number(number)) => {
                                        let number = tcl_bytecode_tables::NativeExpressionNumberLiteral::from_number(number).ok_or_else(|| unavailable("native resident constant numeric payload"))?;
                                        self.literals.intern_expression_number(&bytes, self.stamp.physical, number)
                                    }
                                    None => self.literals.intern_bytes(&bytes),
                                    Some(tcl_syntax::scalar_getter::NativeScalarCache::WordBoolean(_))
                                        if self.stamp.physical == tcl_dialect::TclVersion::V8_4 => {
                                        self.literals.intern_expression_boolean84(&bytes)
                                    }
                                    Some(_) => return Err((unavailable("native resident constant primary")).into()),
                                }
                            } else {
                                self.original_literal(original)
                            }
                        };
                        Ok(index)
                    }
                    Err(error) => {
                        if error.native_access_refusal.is_some()
                            || error.native_execution_refusal.is_some()
                        {
                            if let Some(first) =
                                error.native_execution_refusal.clone().or_else(|| {
                                    error
                                        .native_access_refusal
                                        .map(tcl_runtime_api::NativeExecutionError::from)
                                })
                            {
                                self.interp.refuse_native_execution(first);
                            }
                            return Err(
                                (unavailable("native constant expression execution")).into()
                            );
                        }
                        let message = self.expression_syntax_message(&error.msg);
                        let options =
                            self.expression_syntax_options(error.code, error.msg, Some(message));
                        Err((message, options))
                    }
                };
                prepared.folded.insert(node.clone(), folded);
                continue;
            }
            match node {
                ExprNode::Literal { text, start, end } => {
                    let index = if self.stamp.physical >= tcl_dialect::TclVersion::V8_5 {
                        #[cfg(have_tommath)]
                        {
                        let original = ConstantExpressionContext::prepare(node, self.interp)?;
                        let original = &original.literals[&(*start, *end)];
                        if let Some(tcl_syntax::scalar_getter::NativeScalarCache::Number(number)) =
                            obj::native_scalar_cache(original.as_ptr())?
                        {
                            let number =
                                tcl_bytecode_tables::NativeExpressionNumberLiteral::from_number(number)
                                    .ok_or_else(|| {
                                        unavailable("native expression literal numeric payload")
                                    })?;
                            self.literals.intern_expression_number(
                                text,
                                self.stamp.physical,
                                number,
                            )
                        } else {
                            self.literals.intern_bytes(text)
                        }

                        }
                        #[cfg(not(have_tommath))]
                        {
                            self.literals.intern_bytes(text)
                        }
                    } else {
                        if tcl_native_model::native_expression_program::native_expression_boolean_word84(text)
                        {
                            self.literals.intern_expression_boolean84(text)
                        } else {
                            self.literals.intern_bytes(text)
                        }
                    };
                    prepared.literals.insert((*start, *end), index);
                }
                ExprNode::String { text, start, end } => {
                    if text.first() == Some(&b'{') {
                        let value = tcl_syntax::backslash::collapse_brace_continuations_for(
                            &text[1..text.len() - 1],
                            self.stamp.grammar.brace_backslash_newline,
                        );
                        prepared
                            .literals
                            .insert((*start, *end), self.literals.intern_bytes(&value));
                    } else {
                        let span =
                            Span::new(program.span.start() + start + 1, program.span.start() + end);
                        let original = ExecutablePartArena::decompose(
                            self.image.clone(),
                            span,
                            tcl_lexer::SubstFlags::default(),
                            self.stamp.grammar,
                        )
                        .map_err(|_| unavailable("native expression quote arena"))?;
                        prepared
                            .arenas
                            .insert(*start, self.arena(&original, depth)?);
                    }
                }
                ExprNode::Var { start, end, .. } => {
                    let original = ExecutablePartArena::decompose(
                        self.image.clone(),
                        Span::new(program.span.start() + start, program.span.start() + end + 1),
                        tcl_lexer::SubstFlags::default(),
                        self.stamp.grammar,
                    )
                    .map_err(|_| unavailable("native expression variable arena"))?;
                    prepared
                        .arenas
                        .insert(*start, self.arena(&original, depth)?);
                }
                ExprNode::Command { start, end, .. } => {
                    let span =
                        Span::new(program.span.start() + start + 1, program.span.start() + end);
                    self.script(span, depth + 1)?;
                    prepared.commands.insert(*start, span);
                }
                ExprNode::Unary { operand, .. } => pending.push(Preparation::Node(operand)),
                ExprNode::Binary { op, left, right }
                    if matches!(op, tcl_syntax::expr::BinOp::And | tcl_syntax::expr::BinOp::Or)
                        && tcl_native_model::native_expression_program::native_logical_expression_compilation(
                            program.context.native_syntax,
                        ) == Some(tcl_native_model::native_expression_program::NativeLogicalExpressionCompilation::NormalizedLeft84) => {
                    pending.push(Preparation::Node(right));
                    pending.push(Preparation::LogicalLeft84(node));
                    pending.push(Preparation::Node(left));
                }
                ExprNode::Binary { left, right, .. } => {
                    pending.push(Preparation::Node(right));
                    pending.push(Preparation::Node(left));
                }
                ExprNode::Ternary {
                    condition,
                    true_branch,
                    false_branch,
                } => {
                    pending.push(Preparation::Node(false_branch));
                    pending.push(Preparation::Node(true_branch));
                    pending.push(Preparation::Node(condition));
                }
                ExprNode::Call {
                    function,
                    args,
                    start,
                    ..
                } => {
                    if tcl_native_model::native_expression_program::expression_function_dispatch(
                        self.stamp.expression_policy.as_ref(), physical,
                    ) == Some(tcl_registry::mathfunc::NativeMathFunctionDispatch::CommandTable) {
                        let mut head = b"tcl::mathfunc::".to_vec();
                        head.extend_from_slice(function);
                        prepared
                            .function_heads
                            .insert(*start, self.selected_command_literal(&head)?);
                    } else {
                        use tcl_native_model::native_compilation::NativeMathFunctionResolution as Compiler;
                        use tcl_runtime_api::native_compilation::NativeMathFunctionResolution as Actual;
                        let table = self
                            .stamp
                            .fixed_math
                            .as_ref()
                            .ok_or_else(|| unavailable("native fixed-function table"))?;
                        let binding = match table.lookup_bytes(function) {
                            Actual::Present(binding) => Some(binding.clone()),
                            Actual::Absent => None,
                            Actual::Unknown => {
                                return Err((unavailable("native fixed-function registration")).into())
                            }
                        };
                        if binding.as_ref().and_then(|binding| binding.arity) != Some(args.len()) {
                            let mut reached = program.clone();
                            reached.tree = NativeExpressionTree::Parsed(node.clone());
                            let failure = reached.compiler_steps(|name| match table.lookup(name) {
                                Actual::Present(binding) => binding.arity.map_or(Compiler::Unknown, |arity| Compiler::Known { arity }),
                                Actual::Absent => Compiler::Absent,
                                Actual::Unknown => Compiler::Unknown,
                            }).into_iter().find_map(|step| match step {
                                tcl_native_model::native_compilation::NativeExpressionCompilerStep::Failure(failure) => Some(failure),
                                _ => None,
                            }).ok_or_else(|| unavailable("native fixed-function compiler rejection"))?;
                            pending.push(Preparation::Failure(failure));
                            for arg in args
                                .iter()
                                .take(
                                    binding
                                        .as_ref()
                                        .and_then(|binding| binding.arity)
                                        .unwrap_or(0),
                                )
                                .rev()
                            {
                                pending.push(Preparation::Node(arg));
                            }
                            continue;
                        }
                        let binding = binding.expect("known fixed function arity");
                        if binding
                            .registry_identity
                            .as_deref()
                            .and_then(tcl_registry::mathfunc::global_command_bare_name)
                            .map(str::as_bytes)
                            != Some(function.as_slice())
                        {
                            return Err((unavailable("native fixed-function implementation")).into());
                        }
                        prepared.fixed_functions.insert(*start, binding);
                    }
                    for arg in args.iter().rev() {
                        pending.push(Preparation::Node(arg));
                    }
                }
                _ => return Err((unavailable("native expression executable tree")).into()),
            }
        }
        Ok(prepared)
    }

    pub(super) fn control_operation(
        &mut self,
        captured: &NativeCompilerWords<'_>,
        mut recipe: NativeControlCompilation<NativeControlInstruction>,
        depth: u32,
    ) -> Result<ControlOperation, tcl_cmd_core::CmdError> {
        let prepared = self.prepare_control_steps(captured, &recipe.preparations, depth)?;
        if let NativeControlOutcome::Rejected(failure) = &recipe.outcome {
            return Err((self.reject_native_compilation(failure.clone())).into());
        }
        self.validate_control_boolean_probes(captured, &recipe.preparations)?;
        if prepared.declined_script {
            recipe.outcome = NativeControlOutcome::Generic;
        }
        let mut names = HashMap::new();
        let protocol = self
            .interp
            .native_invocation_dialect()
            .native_compiled_variable_protocol()
            .ok_or_else(|| unavailable("native control local issuer"))?;
        let mut empty = None;
        let mut zero = None;
        if let NativeControlOutcome::Inline(instruction) = &recipe.outcome {
            match instruction {
                NativeControlInstruction::Catch {
                    result, options, ..
                } => {
                    for name in result.iter().chain(options.iter()) {
                        let slot = self
                            .lvt
                            .find_native(protocol, name)
                            .ok_or_else(|| unavailable("native catch local preparation"))?;
                        names.insert(name.clone(), slot);
                    }
                    zero = Some(self.literals.intern_bytes(b"0"));
                }
                NativeControlInstruction::Conditional(clauses)
                    if clauses.last().is_some_and(|clause| {
                        clause.test.is_none()
                            || clause.test == Some(NativeControlTest::Constant(true))
                    }) => {}
                _ => empty = Some(self.literals.intern_bytes(b"")),
            }
        }
        Ok(ControlOperation {
            recipe,
            prepared,
            names,
            empty,
            zero,
        })
    }
}

#[cfg(have_tommath)]
struct CompiledExpressionContext<'a> {
    interp: &'a mut Interp,
    artifact: &'a NativeBodyArtifact,
    prepared: &'a PreparedNativeExpression,
    execution: &'a mut BodyExecution,
    propagated: Option<Code>,
    original: Rc<BodyObjectOperation>,
    /// The whole expression, where it is a `!x` a jump consumes.
    negated_root: Option<&'a tcl_syntax::expr::NativeExprNode>,
}
#[cfg(have_tommath)]
impl CompiledExpressionContext<'_> {
    fn error(&mut self, code: Code) -> crate::expr_error::ExprError {
        self.propagated = Some(code);
        match self.interp.native_execution_refusal() {
            Some(error) => crate::expr_error::ExprError::from_execution_refusal(error),
            None => crate::expr_error::ExprError::from_bytes(Vec::new()),
        }
    }
}
#[cfg(have_tommath)]
impl crate::expr::ExprCtx for CompiledExpressionContext<'_> {
    fn boolean_interpreter(&mut self) -> Option<&mut Interp> {
        Some(self.interp)
    }
    fn numeric_host(&self) -> Option<Rc<dyn tcl_platform::Host>> {
        Some(self.interp.host())
    }
    fn invocation_dialect(&self) -> tcl_native_model::InvocationDialect {
        self.interp.native_invocation_dialect()
    }
    fn f5_string_predicate_provider(
        &self,
    ) -> Option<tcl_syntax::expr::operators::AuthoredF5StringPredicateProvider> {
        tcl_native_model::native_expression_program::authored_f5_string_predicate_provider(
            self.artifact.stamp.expression_policy.as_ref(),
        )
    }
    fn has_compiled_nodes(&self) -> bool {
        self.execution.native_i64_add.is_some()
            || !self.prepared.folded.is_empty()
            || !self.prepared.logical_left84.is_empty()
            || !self.prepared.jump_negations.is_empty()
            || self.negated_root.is_some()
    }
    fn compiled_node(
        &mut self,
        node: &tcl_syntax::expr::NativeExprNode,
    ) -> Option<Result<obj::Owned, crate::expr_error::ExprError>> {
        if let Some(result) = self.compiled_native_i64_node(node) {
            return Some(result);
        }
        if let Some(indices) = self.prepared.logical_left84.get(node).copied() {
            let ExprNode::Binary { op, left, right } = node else {
                unreachable!("original C84 logical recipe")
            };
            return Some((|| {
                let left = crate::expr::eval_compiled_expression_node(left.as_ref(), self)?;
                let dialect = self.interp.native_invocation_dialect();
                let host = self.interp.host();
                let truth = crate::expr::native_jump_boolean84(
                    left.as_ptr(),
                    dialect,
                    host.numeric_environment(),
                )?;
                drop(left);
                let normalized = obj::Owned::retain(
                    self.artifact
                        .literals
                        .original(indices[usize::from(truth)])
                        .expect("C84 original logical normalisation literal"),
                );
                let conjunction = *op == tcl_syntax::expr::BinOp::And;
                let selected = crate::expr::native_jump_boolean84(
                    normalized.as_ptr(),
                    dialect,
                    host.numeric_environment(),
                )?;
                if selected != conjunction {
                    return Ok(normalized);
                }
                let right = crate::expr::eval_compiled_expression_node(right.as_ref(), self)?;
                crate::expr::native_logical84(
                    dialect,
                    normalized,
                    right,
                    conjunction,
                    host.numeric_environment(),
                )
            })());
        }
        let Some(folded) = self.prepared.folded.get(node).copied() else {
            let ExprNode::Unary { operand, .. } = node else {
                return None;
            };
            if self.negated_root != Some(node) && !self.prepared.jump_negations.contains(node) {
                return None;
            }
            return Some((|| {
                let value = crate::expr::eval_compiled_expression_node(operand, self)?;
                let truth = self.original_boolean(
                    value.as_ptr(),
                    tcl_native_model::native_boolean_truth::NativeBooleanTruthPurpose::ConditionalJump,
                )?;
                crate::expr::native_integer_result(
                    self.interp.native_invocation_dialect(),
                    i64::from(!truth),
                    &[],
                )
            })());
        };
        Some(match folded {
            Ok(index) => Ok(obj::Owned::retain(
                self.artifact
                    .literals
                    .original(index)
                    .expect("native folded expression original"),
            )),
            Err((message, options)) => {
                let original_message = self
                    .artifact
                    .literals
                    .original(message)
                    .expect("native folded expression diagnostic");
                let original_options = self
                    .artifact
                    .literals
                    .original(options)
                    .expect("native folded expression options");
                let objects = match self.original.objects(self.interp) {
                    Ok(objects) => objects,
                    Err(error) => {
                        let code = self.interp.report_cmd_error(error);
                        return Some(Err(self.error(code)));
                    }
                };
                let code = match self.interp.process_original_c_return_options_with_objects(
                    tcl_native_model::native_return_options::NativeReturnOptionsApplication::Syntax,
                    1,
                    0,
                    original_options,
                    &objects,
                ) {
                    Ok(code) => code,
                    Err(error) => {
                        let code = self.interp.report_cmd_error(error);
                        return Some(Err(self.error(code)));
                    }
                };
                self.interp.set_result(original_message);
                if code == Code::Error {
                    self.interp.clear_error_logged();
                    if let Err(first) = self.interp.capture_original_return_instruction_context(
                        tcl_native_model::native_return_options::NativeReturnOptionsApplication::Syntax,
                        original_message,
                        original_options,
                    ) {
                        let code = self.interp.refuse_native_execution(first);
                        return Some(Err(self.error(code)));
                    }
                }
                Err(self.error(code))
            }
        })
    }
    fn compiled_literal(&mut self, start: u32, end: u32) -> Option<obj::Owned> {
        self.prepared.literals.get(&(start, end)).map(|index| {
            obj::Owned::retain(
                self.artifact
                    .literals
                    .original(*index)
                    .expect("compiled expression original literal"),
            )
        })
    }
    fn read_var(&mut self, _name: &str) -> Result<obj::Owned, crate::expr_error::ExprError> {
        Err(crate::expr_error::ExprError::host_refusal(
            unavailable("compiled expression unpositioned variable")
                .native_access_refusal()
                .expect("typed refusal"),
        ))
    }
    fn eval_command(&mut self, _script: &str) -> Result<obj::Owned, crate::expr_error::ExprError> {
        Err(crate::expr_error::ExprError::host_refusal(
            unavailable("compiled expression unpositioned script")
                .native_access_refusal()
                .expect("typed refusal"),
        ))
    }
    fn compiled_variable(
        &mut self,
        _reference: &[u8],
        start: u32,
    ) -> Result<obj::Owned, crate::expr_error::ExprError> {
        let arena = self
            .prepared
            .arenas
            .get(&start)
            .expect("compiled original variable arena");
        self.interp
            .body_arena(self.artifact, arena, self.execution)
            .map_err(|code| self.error(code))
    }
    fn compiled_string(
        &mut self,
        _inner: &[u8],
        start: u32,
        _end: u32,
    ) -> Result<obj::Owned, crate::expr_error::ExprError> {
        let arena = self
            .prepared
            .arenas
            .get(&start)
            .expect("compiled original quote arena");
        self.interp
            .body_arena(self.artifact, arena, self.execution)
            .map_err(|code| self.error(code))
    }
    fn compiled_command(
        &mut self,
        _script: &[u8],
        start: u32,
        _end: u32,
    ) -> Result<obj::Owned, crate::expr_error::ExprError> {
        let span = self.prepared.commands[&start];
        let code = self
            .interp
            .execute_body_region(self.artifact, span, self.execution);
        if code != Code::Ok {
            return Err(self.error(code));
        }
        Ok(obj::Owned::retain(self.interp.result_obj()))
    }
    fn call_function(
        &mut self,
        name: &str,
        args: &[obj::Owned],
    ) -> Result<obj::Owned, crate::expr_error::ExprError> {
        let pointers = args.iter().map(obj::Owned::as_ptr).collect::<Vec<_>>();
        let dispatch = tcl_native_model::native_expression_program::expression_function_dispatch(
            self.artifact.stamp.expression_policy.as_ref(),
            tcl_native_model::InvocationDialect::for_version(self.artifact.stamp.physical),
        )
        .ok_or_else(|| {
            crate::expr_error::ExprError::host_refusal(
                unavailable("native expression function policy")
                    .native_access_refusal()
                    .expect("typed refusal"),
            )
        })?;
        let code = if dispatch == tcl_registry::mathfunc::NativeMathFunctionDispatch::FixedTable {
            let surface = tcl_registry::expr_surface::RuntimeExprSurface::for_profile(
                tcl_dialect::DialectProfile::find("tcl8.4").expect("actual C8.4 grammar"),
            );
            match surface.math_function_call_target(name) {
                tcl_registry::expr_surface::MathFunctionCallTarget::FixedBuiltin(spec) => {
                    self.interp.eval_fixed_math_call(spec, &pointers)
                }
                _ => self.interp.set_error(b"unknown math function"),
            }
        } else {
            self.interp.eval_math_call(name.as_bytes(), &pointers)
        };
        if code != Code::Ok {
            return Err(self.error(code));
        }
        Ok(obj::Owned::retain(self.interp.result_obj()))
    }
    fn compiled_call(
        &mut self,
        name: &str,
        args: &[obj::Owned],
        start: u32,
    ) -> Result<obj::Owned, crate::expr_error::ExprError> {
        let dispatch = tcl_native_model::native_expression_program::expression_function_dispatch(
            self.artifact.stamp.expression_policy.as_ref(),
            tcl_native_model::InvocationDialect::for_version(self.artifact.stamp.physical),
        )
        .ok_or_else(|| {
            crate::expr_error::ExprError::host_refusal(
                unavailable("native expression function policy")
                    .native_access_refusal()
                    .expect("typed refusal"),
            )
        })?;
        if dispatch == tcl_registry::mathfunc::NativeMathFunctionDispatch::FixedTable {
            let binding = &self.prepared.fixed_functions[&start];
            if binding.name.as_bytes() != name.as_bytes() || binding.arity != Some(args.len()) {
                return Err(crate::expr_error::ExprError::host_refusal(
                    unavailable("native fixed-function operand contract")
                        .native_access_refusal()
                        .expect("typed refusal"),
                ));
            }
            return self.call_function(name, args);
        }
        let mut argv = Vec::with_capacity(args.len() + 1);
        argv.push(
            self.artifact
                .literals
                .original(self.prepared.function_heads[&start])
                .expect("native expression function literal"),
        );
        argv.extend(args.iter().map(obj::Owned::as_ptr));
        let code = self.interp.dispatch(&argv);
        if code != Code::Ok {
            return Err(self.error(code));
        }
        Ok(obj::Owned::retain(self.interp.result_obj()))
    }
}

impl Interp {
    #[cfg(not(have_tommath))]
    pub(super) fn refuse_missing_compiled_expression_backend(&mut self) -> Code {
        self.refuse_native_access(
            tcl_syntax::raw_string::NativeValueAccessRefusal::ExpressionEngineUnavailable,
        )
    }

    fn execute_body_expression(
        &mut self,
        artifact: &NativeBodyArtifact,
        prepared: &PreparedNativeExpression,
        execution: &mut BodyExecution,
        purpose: BodyExpressionUse,
    ) -> Result<obj::Owned, Code> {
        let original =
            BodyObjectOperation::capture(self).map_err(|error| self.report_cmd_error(error))?;
        if let Some((message, options)) = prepared.rejected {
            let options = artifact
                .literals
                .original(options)
                .expect("native expression SYNTAX options");
            let objects = original
                .objects(self)
                .map_err(|error| self.report_cmd_error(error))?;
            let code = self
                .process_original_c_return_options_with_objects(
                    tcl_native_model::native_return_options::NativeReturnOptionsApplication::Syntax,
                    1,
                    0,
                    options,
                    &objects,
                )
                .map_err(|error| self.report_cmd_error(error))?;
            self.set_result(
                artifact
                    .literals
                    .original(message)
                    .expect("native expression SYNTAX result"),
            );
            if code == Code::Error {
                self.clear_error_logged();
                self.capture_original_return_instruction_context(
                    tcl_native_model::native_return_options::NativeReturnOptionsApplication::Syntax,
                    self.result_obj(),
                    options,
                )
                .map_err(|first| self.refuse_native_execution(first))?;
            }
            return Err(code);
        }
        #[cfg(not(have_tommath))]
        {
            let _ = (execution, purpose);
            Err(self.refuse_missing_compiled_expression_backend())
        }
        #[cfg(have_tommath)]
        {
            let NativeExpressionTree::Parsed(tree) = &prepared.program.tree else {
                unreachable!()
            };
            let mut context = CompiledExpressionContext {
                interp: self,
                artifact,
                prepared,
                execution,
                propagated: None,
                original: original.clone(),
                negated_root: Some(tree).filter(|tree| {
                    matches!(purpose, BodyExpressionUse::Condition)
                        && artifact.stamp.physical.jumps_on_negated_operand()
                        && is_negation(tree)
                }),
            };
            let result =
                crate::expr::eval_compiled_expression_node(tree, &mut context).and_then(|value| {
                    let converts = if matches!(purpose, BodyExpressionUse::Command) {
                        prepared.program.converts_command_result()
                    } else {
                        prepared.program.context.native_syntax
                            == tcl_syntax::expr::parser::NativeExprSyntax::Tcl(
                                tcl_dialect::TclVersion::V8_4,
                            )
                            && tree.needs_numeric_result_conversion()
                    };
                    if converts {
                        crate::expr::normalise_compiled_numeric_result(value, context.interp)
                    } else {
                        Ok(value)
                    }
                });
            match result {
                Ok(value) => Ok(value),
                Err(error) => {
                    let code = context.propagated;
                    Err(code.unwrap_or_else(|| self.report_expr_error(error)))
                }
            }
        }
    }
    pub(super) fn execute_control_body(
        &mut self,
        artifact: &NativeBodyArtifact,
        command: &CommandInstruction,
        prepared: &super::native_control_preparation::PreparedControlOperands,
        body: &NativeControlBody,
        execution: &mut BodyExecution,
    ) -> Code {
        if let Some(span) = body.script {
            return self.execute_body_region(artifact, span, execution);
        }
        let original = match self.body_control_operand(
            artifact,
            command,
            prepared,
            &body.operand,
            execution,
        ) {
            Ok(value) => value,
            Err(code) => return code,
        };
        self.eval_compiled_stack_control_body(original.as_ptr())
    }
    /// [`Self::execute_control_body`] in a compiled exception range, and
    /// whether its completion passes that range's handlers.
    pub(super) fn execute_exception_body(
        &mut self,
        artifact: &NativeBodyArtifact,
        command: &CommandInstruction,
        prepared: &super::native_control_preparation::PreparedControlOperands,
        body: &NativeControlBody,
        execution: &mut BodyExecution,
    ) -> (Code, bool) {
        let frame = self.cmd_frames.borrow().len();
        self.with_exception_range(Some(body.script.is_some()), frame, |interp| {
            interp.execute_control_body(artifact, command, prepared, body, execution)
        })
    }
    pub(super) fn body_control_operand(
        &mut self,
        artifact: &NativeBodyArtifact,
        command: &CommandInstruction,
        prepared: &super::native_control_preparation::PreparedControlOperands,
        operand: &tcl_native_model::native_compiler_word_projection::NativeCompilerWordOperand,
        execution: &mut BodyExecution,
    ) -> Result<obj::Owned, Code> {
        match operand {
            tcl_native_model::native_compiler_word_projection::NativeCompilerWordOperand::Original(
                index,
            ) => self.body_word(artifact, &command.words[*index], execution),
            _ => Ok(obj::Owned::retain(
                artifact
                    .literals
                    .original(prepared.literals[operand])
                    .expect("original expanded control operand"),
            )),
        }
    }
    pub(super) fn execute_body_expression_instruction(
        &mut self,
        artifact: &NativeBodyArtifact,
        command: &CommandInstruction,
        expression: &ExpressionOperation,
        execution: &mut BodyExecution,
    ) -> Result<Code, Code> {
        let original =
            BodyObjectOperation::capture(self).map_err(|error| self.report_cmd_error(error))?;
        let mut parts = Vec::new();
        let reached = (|| {
            if let Some(prepared) = &expression.static_program {
                let value = self.execute_body_expression(
                    artifact,
                    prepared,
                    execution,
                    BodyExpressionUse::Command,
                )?;
                original
                    .check(self)
                    .map_err(|error| self.report_cmd_error(error))?;
                self.set_result(value.as_ptr());
                let current = original.check(self);
                drop(value);
                current.map_err(|error| self.report_cmd_error(error))?;
                return Ok(Code::Ok);
            }
            for (index, operand) in expression.recipe.operands.iter().enumerate() {
                original
                    .check(self)
                    .map_err(|error| self.report_cmd_error(error))?;
                let value = self.body_control_operand(
                    artifact,
                    command,
                    &expression.prepared,
                    operand,
                    execution,
                )?;
                let current = original.check(self);
                parts.push(value);
                current.map_err(|error| self.report_cmd_error(error))?;
                if index + 1 < expression.recipe.operands.len() {
                    parts.push(obj::Owned::retain(
                        artifact
                            .literals
                            .original(expression.separator.expect("emitted expression separator"))
                            .expect("original expression separator"),
                    ));
                }
            }
            let source = self
                .concatenate_body_values_using(std::mem::take(&mut parts), Some(&original))
                .map_err(|error| self.report_cmd_error(error))?;
            #[cfg(have_tommath)]
            let code = Ok(crate::builtins::eval_expr_original(self, source.as_ptr()));
            #[cfg(not(have_tommath))]
            let code = Err(self.refuse_missing_compiled_expression_backend());
            let current = original.check(self);
            drop(source);
            current.map_err(|error| self.report_cmd_error(error))?;
            code
        })();
        // Every partially reached operand retires under the original entry,
        // including the backend-unavailable and Guest error paths.
        drop(parts);
        original
            .check(self)
            .map_err(|error| self.report_cmd_error(error))?;
        reached
    }

    fn control_boolean(
        &mut self,
        artifact: &NativeBodyArtifact,
        control: &ControlOperation,
        test: &NativeControlTest,
        execution: &mut BodyExecution,
    ) -> Result<bool, Code> {
        match test {
            NativeControlTest::Constant(value) => Ok(*value),
            NativeControlTest::Expression(program) => {
                let value = self.execute_body_expression(
                    artifact,
                    &control.prepared.expressions[&program.operand],
                    execution,
                    BodyExpressionUse::Condition,
                )?;
                crate::typed_value::expression_boolean_for_interp(self, value.as_ptr(),
                    tcl_native_model::native_boolean_truth::NativeBooleanExpressionResultProduction::InlineExpression)
                    .map_err(|error| self.report_cmd_error(error))
            }
        }
    }
    pub(super) fn execute_body_control(
        &mut self,
        artifact: &NativeBodyArtifact,
        command: &CommandInstruction,
        control: &ControlOperation,
        execution: &mut BodyExecution,
    ) -> Result<Code, Code> {
        let NativeControlOutcome::Inline(instruction) = &control.recipe.outcome else {
            return Err(self
                .report_cmd_error(unavailable("native control declined execution recipe").into()));
        };
        match instruction {
            NativeControlInstruction::Conditional(clauses) => {
                for clause in clauses {
                    if clause
                        .test
                        .as_ref()
                        .map(|test| self.control_boolean(artifact, control, test, execution))
                        .transpose()?
                        .unwrap_or(true)
                    {
                        return Ok(self.execute_control_body(
                            artifact,
                            command,
                            &control.prepared,
                            &clause.body,
                            execution,
                        ));
                    }
                }
            }
            NativeControlInstruction::While { test, body } => {
                while self.control_boolean(artifact, control, test, execution)? {
                    if let Some(code) = self.limit_check_tick() {
                        return Ok(code);
                    }
                    let code = self.execute_control_body(
                        artifact,
                        command,
                        &control.prepared,
                        body,
                        execution,
                    );
                    if execution.done || self.host_refusal_pending() {
                        return Ok(code);
                    }
                    match code {
                        Code::Ok => {}
                        Code::Continue if !execution.leaves_loops => {}
                        Code::Break => break,
                        other => return Ok(other),
                    }
                }
            }
            NativeControlInstruction::For {
                start,
                test,
                next,
                body,
            } => {
                let code = self.execute_control_body(
                    artifact,
                    command,
                    &control.prepared,
                    start,
                    execution,
                );
                if code != Code::Ok || execution.done {
                    return Ok(code);
                }
                loop {
                    if let Some(code) = self.limit_check_tick() {
                        return Ok(code);
                    }
                    let value = self.execute_body_expression(
                        artifact,
                        &control.prepared.expressions[&test.operand],
                        execution,
                        BodyExpressionUse::Condition,
                    )?;
                    if !crate::typed_value::expression_boolean_for_interp(self, value.as_ptr(),
                        tcl_native_model::native_boolean_truth::NativeBooleanExpressionResultProduction::InlineExpression)
                        .map_err(|error| self.report_cmd_error(error))?
                    {
                        break;
                    }
                    drop(value);
                    let code = self.execute_control_body(
                        artifact,
                        command,
                        &control.prepared,
                        body,
                        execution,
                    );
                    if execution.done || self.host_refusal_pending() {
                        return Ok(code);
                    }
                    match code {
                        Code::Ok => {}
                        Code::Continue if !execution.leaves_loops => {}
                        Code::Break => break,
                        other => return Ok(other),
                    }
                    let code = self.execute_control_body(
                        artifact,
                        command,
                        &control.prepared,
                        next,
                        execution,
                    );
                    if execution.done || self.host_refusal_pending() {
                        return Ok(code);
                    }
                    match code {
                        Code::Ok => {}
                        Code::Break => break,
                        other => {
                            execution.leaves_loops |= other == Code::Continue
                                && !self
                                    .runtime_version()
                                    .for_step_continue_reaches_outer_loop();
                            return Ok(other);
                        }
                    }
                }
            }
            NativeControlInstruction::Catch {
                protocol,
                body,
                result,
                options,
            } => {
                let variable_original = BodyObjectOperation::capture(self)
                    .map_err(|error| self.report_cmd_error(error))?;
                let actual = self.clone();
                let stage = || variable_original.check(&actual);
                let reached = (|| {
                    // Construction of a substituted script precedes the protected
                    // range. Its errors propagate instead of becoming catch results.
                    let dynamic = if body.script.is_none() {
                        Some(self.body_control_operand(
                            artifact,
                            command,
                            &control.prepared,
                            &body.operand,
                            execution,
                        )?)
                    } else {
                        None
                    };
                    let frame = self.cmd_frames.borrow().len();
                    let (code, skip_handler) =
                        self.with_exception_range(Some(dynamic.is_none()), frame, |interp| {
                            if let Some(original) = &dynamic {
                                interp.eval_compiled_stack_control_body(original.as_ptr())
                            } else {
                                interp.execute_body_region(
                                    artifact,
                                    body.script.expect("static catch script"),
                                    execution,
                                )
                            }
                        });
                    execution.leaves_loops = false;
                    variable_original
                        .check(self)
                        .map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
                    if skip_handler || self.host_refusal_pending() || execution.done {
                        return Ok(code);
                    }
                    // An error leaving a substituted script logs the `catch`
                    // before its range catches it.
                    if code == Code::Error && dynamic.is_some() {
                        self.clear_error_logged();
                        self.log_current_command();
                    }
                    obj::check_native_liveness(self.result_obj())
                        .map_err(|error| self.report_cmd_error_using(error.into(), Some(&stage)))?;
                    let empty = obj::Owned::fresh(obj::new_string_bytes(b""));
                    let original_result = self.result.replace(empty.into_raw());
                    // SAFETY: PUSH_RESULT transfers the interpreter's existing
                    // reference to the protected result on the evaluation stack.
                    let original_result = unsafe { obj::Owned::from_raw(original_result) };
                    let original_options = if options.is_some() {
                        let options = crate::cmd_error::completion_options(self, code)
                            .map_err(|error| self.refuse_native_execution(error))?;
                        Some(obj::Owned::fresh(options))
                    } else {
                        None
                    };
                    variable_original
                        .check(self)
                        .map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
                    if protocol.resets_result_before_stores() {
                        // END_CATCH reaches Tcl_ResetResult after the original
                        // result/options have been captured, before either store.
                        // Its real global writes can invoke guest trace callbacks.
                        self.publish_and_reset_error();
                        variable_original
                            .check(self)
                            .map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
                        if self.host_refusal_pending() {
                            return Err(Code::Error);
                        }
                        self.set_return_state(1, Code::Ok);
                    }
                    self.clear_return_options_checked()
                        .map_err(|first| self.refuse_native_execution(first))?;
                    variable_original
                        .check(self)
                        .map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
                    let result_store = result.as_ref().map(|name| (name, &original_result));
                    let options_store = options.as_ref().zip(original_options.as_ref());
                    let stores = if protocol.result_before_options() {
                        [result_store, options_store]
                    } else {
                        [options_store, result_store]
                    };
                    for (name, value) in stores.into_iter().flatten() {
                        let target = EvaluatedTarget {
                            root: name.clone(),
                            element: None,
                            original_name: None,
                            original_index: None,
                            combined: false,
                        };
                        let store_code = self.body_store_using(
                            &target,
                            Some(control.names[name]),
                            value,
                            &variable_original,
                        );
                        if store_code != Code::Ok {
                            return Ok(store_code);
                        }
                    }
                    if code == Code::Ok {
                        self.set_result(
                            artifact
                                .literals
                                .original(control.zero.expect("native catch zero"))
                                .expect("native catch zero literal"),
                        );
                    } else {
                        let result = obj::Owned::fresh(obj::new_wide_int_obj(code.as_int()));
                        self.set_result(result.as_ptr());
                        let current = variable_original.check(self);
                        drop(result);
                        current
                            .map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
                    }
                    variable_original
                        .check(self)
                        .map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
                    Ok(Code::Ok)
                })();
                variable_original
                    .check(self)
                    .map_err(|error| self.report_cmd_error(error))?;
                return reached;
            }
        }
        self.set_result(
            artifact
                .literals
                .original(control.empty.expect("native empty control result"))
                .expect("registered control result"),
        );
        Ok(Code::Ok)
    }
}

impl PreparedNativeExpression {
    fn compaction_hazards(
        &self,
    ) -> Vec<tcl_native_model::native_compiler_pass::NativeCompilerPassHazard> {
        if self.function_heads.is_empty() {
            Vec::new()
        } else {
            vec![tcl_native_model::native_compiler_pass::NativeCompilerPassHazard::Invocation]
        }
    }
}
impl ExpressionOperation {
    pub(super) fn compaction_hazards(
        &self,
    ) -> Vec<tcl_native_model::native_compiler_pass::NativeCompilerPassHazard> {
        self.static_program.as_ref().map_or_else(||vec![tcl_native_model::native_compiler_pass::NativeCompilerPassHazard::ExpressionEvaluation],PreparedNativeExpression::compaction_hazards)
    }
}
impl ControlOperation {
    pub(super) fn compaction_hazards(
        &self,
    ) -> Vec<tcl_native_model::native_compiler_pass::NativeCompilerPassHazard> {
        use tcl_native_model::native_compiler_pass::NativeCompilerPassHazard as Hazard;
        let mut hazards = self
            .prepared
            .expressions
            .values()
            .flat_map(PreparedNativeExpression::compaction_hazards)
            .collect::<Vec<_>>();
        let dynamic = match &self.recipe.outcome {
            NativeControlOutcome::Generic => {
                hazards.push(Hazard::Invocation);
                false
            }
            NativeControlOutcome::Rejected(_) => false,
            NativeControlOutcome::Inline(instruction) => match instruction {
                NativeControlInstruction::Conditional(clauses) => {
                    clauses.iter().any(|clause| clause.body.script.is_none())
                }
                NativeControlInstruction::While {
                    test: NativeControlTest::Constant(false),
                    ..
                } => false,
                NativeControlInstruction::While { body, .. }
                | NativeControlInstruction::Catch { body, .. } => body.script.is_none(),
                NativeControlInstruction::For {
                    start, body, next, ..
                } => [start, body, next]
                    .into_iter()
                    .any(|body| body.script.is_none()),
            },
        };
        if dynamic {
            hazards.push(Hazard::ScriptEvaluation);
        }
        hazards
    }
}

#[cfg(have_tommath)]
pub(super) struct I64AddOperands<'a> {
    pub(super) program: &'a NativeExpressionProgram,
    pub(super) slots: [usize; 2],
    pub(super) names: [&'a [u8]; 2],
}

#[cfg(have_tommath)]
impl ExpressionOperation {
    pub(super) fn native_i64_add_operands(
        &self,
        image: &SourceImage,
    ) -> Option<I64AddOperands<'_>> {
        let prepared = self.static_program.as_ref()?;
        if prepared.rejected.is_some()
            || !prepared.commands.is_empty()
            || !prepared.function_heads.is_empty()
            || !prepared.fixed_functions.is_empty()
            || !prepared.folded.is_empty()
            || !prepared.literals.is_empty()
            || !prepared.logical_left84.is_empty()
            || prepared.arenas.len() != 2
        {
            return None;
        }
        let NativeExpressionTree::Parsed(ExprNode::Binary {
            op: tcl_syntax::expr::BinOp::Add,
            left,
            right,
        }) = &prepared.program.tree
        else {
            return None;
        };
        let mut slots = [0; 2];
        let mut names = [&[][..]; 2];
        for (index, node) in [left.as_ref(), right.as_ref()].into_iter().enumerate() {
            let ExprNode::Var {
                name: variable_name,
                start,
                ..
            } = node
            else {
                return None;
            };
            let arena = prepared.arenas.get(start)?;
            let [part] = arena.original.list(arena.original.root()) else {
                return None;
            };
            let ExecutablePart::Variable { name, index: None } = &part.part else {
                return None;
            };
            if image.bytes().get(name.as_range())? != variable_name.as_slice()
                || arena.locals.len() != 1
            {
                return None;
            }
            slots[index] = *arena.locals.get(name)?;
            names[index] = variable_name;
        }
        Some(I64AddOperands {
            program: &prepared.program,
            slots,
            names,
        })
    }
}

#[cfg(have_tommath)]
impl CompiledExpressionContext<'_> {
    fn compiled_native_i64_node(
        &mut self,
        node: &tcl_syntax::expr::NativeExprNode,
    ) -> Option<Result<obj::Owned, crate::expr_error::ExprError>> {
        let selected = self
            .execution
            .native_i64_add
            .as_ref()
            .is_some_and(|plan| plan.matches(self.artifact, &self.prepared.program, node));
        if self.execution.native_i64_add.is_some() {
            crate::interp::native_i64_body::observe("root-match", Some(u64::from(selected)));
        }
        if selected {
            let plan = self
                .execution
                .native_i64_add
                .take()
                .expect("selected entered i64 strategy");
            return Some((|| {
                plan.check(self.interp, &self.original)?;
                let ExprNode::Binary {
                    op: tcl_syntax::expr::BinOp::Add,
                    left,
                    right,
                } = node
                else {
                    unreachable!("selected ADD tree");
                };
                let left = crate::expr::eval_compiled_expression_operand(left, self)?;
                let right = crate::expr::eval_compiled_expression_operand(right, self)?;
                plan.check(self.interp, &self.original)?;
                let traces = self.interp.traces.borrow();
                let quiet = traces.cmd_traces.is_empty()
                    && traces.traces.is_empty()
                    && traces.step_active.is_empty();
                drop(traces);
                let original = Rc::clone(&self.original);
                let (value, primitive) =
                    crate::expr::retained_i64_add(self, left, right, |context| {
                        let interpreter = context.boolean_interpreter().ok_or_else(|| {
                            crate::expr_error::ExprError::host_refusal(
                                unavailable("native i64 original numeric context")
                                    .native_access_refusal()
                                    .expect("typed refusal"),
                            )
                        })?;
                        plan.check(interpreter, &original)?;
                        Ok(quiet && plan.optimization_is_current(interpreter))
                    })?;
                plan.check(self.interp, &self.original)?;
                self.execution.native_i64_ran =
                    primitive && plan.optimization_is_current(self.interp);
                crate::interp::native_i64_body::observe(
                    "numeric-settled",
                    Some(u64::from(primitive) | (u64::from(self.execution.native_i64_ran) << 1)),
                );
                Ok(value)
            })());
        }
        None
    }
}

#[cfg(all(test, have_tommath))]
mod constant_owner_tests {
    use super::*;

    fn native() -> Interp {
        Interp::with_native_core(
            crate::interp::default_host(),
            tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile(),
            tcl_registry::special_vars::NativeBootstrapInputs::default(),
        )
        .unwrap()
    }
    fn tree() -> tcl_syntax::expr::NativeExprNode {
        ExprNode::Ternary {
            condition: Box::new(ExprNode::Literal {
                text: b"1".to_vec(),
                start: 0,
                end: 1,
            }),
            true_branch: Box::new(ExprNode::String {
                text: b"{17}".to_vec(),
                start: 4,
                end: 8,
            }),
            false_branch: Box::new(ExprNode::String {
                text: b"{unused}".to_vec(),
                start: 11,
                end: 19,
            }),
        }
    }

    #[test]
    fn original_constant_ternary_runs_numeric_instruction_under_retained_actual_entry() {
        // naming.embedding.original-host-publication-and-fact-transport
        // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
        // Software admitted constant/result owner, not original compiled code or pool identity.
        let interpreter = native();
        let tree = tree();
        let mut context = ConstantExpressionContext::prepare(&tree, &interpreter).unwrap();
        assert_eq!(interpreter.entered_native_operation_count(), 1);
        assert_eq!(
            context.interpreter.runtime_context(),
            interpreter.runtime_context()
        );
        let literal = context.literals[&(4, 8)].as_ptr();
        assert_eq!(obj::bytes_of(literal), b"17");
        assert!(obj::native_scalar_cache(literal).unwrap().is_none());
        let result = crate::expr::eval_compiler_constant(&tree, &mut context).unwrap();
        assert_ne!(result.as_ptr(), literal);
        assert!(matches!(
            obj::native_scalar_cache(result.as_ptr()).unwrap(),
            Some(tcl_syntax::scalar_getter::NativeScalarCache::Number(
                tcl_syntax::number::Number::Int(17)
            ))
        ));
        assert!(!obj::has_string_rep(result.as_ptr()));
        assert_eq!(obj::bytes_of(literal), b"17");
        assert_eq!(unsafe { (*literal).ref_count }, 1);
        assert_eq!(interpreter.entered_native_operation_count(), 1);
        drop(result);
        drop(context);
        assert_eq!(interpreter.entered_native_operation_count(), 0);
        assert!(interpreter.native_execution_refusal().is_none());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn original_constant_entry_cannot_revive_after_context_restore_or_first_host() {
        // naming.embedding.original-host-publication-and-fact-transport
        // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
        // Actual prepare owner and inherited currency, not external compiler equivalence.
        for restored in [false, true] {
            let mut interpreter = native();
            let tree = tree();
            let mut context = ConstantExpressionContext::prepare(&tree, &interpreter).unwrap();
            let literal = context.literals[&(4, 8)].as_ptr();
            let before = obj::native_object_snapshot(literal).unwrap();
            if restored {
                let original = interpreter.runtime_context();
                let mut changed = original.clone();
                changed.packages = vec![("constant-currency-control".to_owned(), "1.0".to_owned())];
                interpreter.pin_context(&changed).unwrap();
                interpreter.pin_context(&original).unwrap();
                assert_eq!(interpreter.runtime_context(), original);
            } else {
                interpreter.refuse_host_command("first constant owner cause");
            }
            let error = crate::expr::eval_compiler_constant(&tree, &mut context)
                .err()
                .expect("original constant must refuse");
            let first = interpreter.native_execution_refusal().unwrap();
            assert_eq!(error.native_execution_refusal, Some(first));
            assert_eq!(obj::native_object_snapshot(literal).unwrap(), before);
            assert_eq!(unsafe { (*literal).ref_count }, 1);
            assert_eq!(interpreter.entered_native_operation_count(), 1);
            drop(context);
            assert_eq!(interpreter.entered_native_operation_count(), 0);
        }
    }
}

#[cfg(all(test, not(have_tommath)))]
mod no_tower_owner_tests;

#[cfg(test)]
mod original_cat_boundary_tests;

#[cfg(test)]
mod compiled_stack_object_tests {
    use super::*;
    use crate::interp::native_body_artifact::cache;
    use crate::interp::native_body_artifact::Operation;
    use crate::obj::TclObj;
    use tcl_dialect::TclVersion;
    use tcl_syntax::native_object::NativeObjectCacheSnapshot;

    fn native(profile: &str) -> Interp {
        Interp::with_native_core(
            crate::interp::default_host(),
            crate::environment::profile_for_dialect(profile),
            tcl_registry::special_vars::NativeBootstrapInputs::default(),
        )
        .expect("authenticated original core constructor")
    }

    fn original_list(interp: &Interp, words: &[&[u8]]) -> obj::Owned {
        let words = words
            .iter()
            .map(|word| obj::Owned::fresh(obj::new_string_bytes(word)))
            .collect::<Vec<_>>();
        obj::Owned::fresh(
            interp.new_list_object(&words.iter().map(obj::Owned::as_ptr).collect::<Vec<_>>()),
        )
    }

    fn assert_compiled(original: &obj::Owned, version: TclVersion) {
        let snapshot = obj::native_object_snapshot(original.as_ptr()).unwrap();
        assert!(snapshot.resident.is_some(), "{version:?}");
        assert!(
            matches!(snapshot.cache,
                NativeObjectCacheSnapshot::Bytecode { version: actual } if actual == version
            ),
            "{version:?}: {snapshot:?}"
        );
        assert!(
            cache(original.as_ptr()).is_some(),
            "actual emitted body artifact"
        );
    }

    #[test]
    fn compiled_stack_control_sites_compile_the_same_original_list_header() {
        for (profile, version) in [
            ("tcl8.4", TclVersion::V8_4),
            ("tcl8.5", TclVersion::V8_5),
            ("tcl8.6", TclVersion::V8_6),
            ("tcl9.0", TclVersion::V9_0),
            ("tcl9.1", TclVersion::V9_1),
        ] {
            for (source, catch) in [
                (&b"proc p {body} {catch $body result; set result}"[..], true),
                (
                    &b"proc p {body} {for $body 0 {} {}; set written}"[..],
                    false,
                ),
            ] {
                let mut interp = native(profile);
                assert_eq!(interp.eval_str(source), Code::Ok, "{profile}");
                let original = original_list(&interp, &[b"set", b"written", b"VALUE"]);
                let before = obj::native_object_snapshot(original.as_ptr()).unwrap();
                assert!(before.resident.is_none(), "{profile}");
                assert!(matches!(
                    before.cache,
                    NativeObjectCacheSnapshot::List { length: 3, .. }
                ));
                let head = obj::Owned::fresh(obj::new_string_bytes(b"p"));
                let code = interp.eval_original_object_vector(&[head.as_ptr(), original.as_ptr()]);
                assert_eq!(code, Code::Ok, "{profile}: {:?}", interp.result_bytes());
                assert_eq!(interp.result_bytes(), b"VALUE", "{profile}");
                assert!(!interp.host_refusal_pending(), "{profile}");
                let procedure = interp.proc_def(b"p").unwrap();
                let artifact =
                    cache(procedure.body.as_ptr()).expect("actual outer compiler artifact");
                assert!(
                    artifact
                        .scripts
                        .values()
                        .flat_map(|script| &script.commands)
                        .any(|command| {
                            let Operation::Control(control) = &command.operation else {
                                return false;
                            };
                            match &control.recipe.outcome {
                                NativeControlOutcome::Inline(NativeControlInstruction::Catch {
                                    body,
                                    ..
                                }) => catch && body.script.is_none(),
                                NativeControlOutcome::Inline(NativeControlInstruction::For {
                                    start,
                                    ..
                                }) => !catch && start.script.is_none(),
                                _ => false,
                            }
                        }),
                    "{profile}: retained EVAL_STK recipe"
                );
                assert_compiled(&original, version);
            }
        }
    }

    fn original_element(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
        assert_eq!(argv.len(), 2);
        interp.set_result(argv[1]);
        Code::Ok
    }

    #[test]
    fn compiled_stack_purpose_keeps_generic_lists_and_literal_compilation_distinct() {
        for (profile, version) in [
            ("tcl8.4", TclVersion::V8_4),
            ("tcl8.5", TclVersion::V8_5),
            ("tcl8.6", TclVersion::V8_6),
            ("tcl9.0", TclVersion::V9_0),
            ("tcl9.1", TclVersion::V9_1),
        ] {
            let mut interp = native(profile);
            interp.register_builtin(b"original_element", original_element);
            let element = obj::Owned::fresh(obj::new_string_bytes(b"VALUE"));
            let head = obj::Owned::fresh(obj::new_string_bytes(b"original_element"));
            for resident in [false, true] {
                let generic =
                    obj::Owned::fresh(interp.new_list_object(&[head.as_ptr(), element.as_ptr()]));
                if resident {
                    assert_eq!(
                        interp.eval_object_bytes(generic.as_ptr()).unwrap(),
                        b"original_element VALUE"
                    );
                }
                assert_eq!(
                    interp.eval_generic_control_body(generic.as_ptr()),
                    Code::Ok,
                    "{profile}"
                );
                if version == TclVersion::V8_4 {
                    assert_compiled(&generic, version);
                } else {
                    let snapshot = obj::native_object_snapshot(generic.as_ptr()).unwrap();
                    assert_eq!(snapshot.resident.is_some(), resident, "{profile}");
                    assert!(matches!(
                        snapshot.cache,
                        NativeObjectCacheSnapshot::List { length: 2, .. }
                    ));
                    assert_eq!(
                        interp.result_obj(),
                        element.as_ptr(),
                        "original List element identity"
                    );
                }
            }
            for resident in [false, true] {
                let selected = original_list(&interp, &[b"original_element", b"VALUE"]);
                if resident {
                    assert_eq!(
                        interp
                            .eval_object_bytes(selected.as_ptr())
                            .unwrap()
                            .as_slice(),
                        b"original_element VALUE"
                    );
                    let snapshot = obj::native_object_snapshot(selected.as_ptr()).unwrap();
                    assert!(
                        matches!(snapshot.cache, NativeObjectCacheSnapshot::List { canonical, .. } if canonical == (version != TclVersion::V8_4)),
                        "{profile}: reached native List updater"
                    );
                }
                assert_eq!(
                    interp.eval_compiled_stack_control_body(selected.as_ptr()),
                    Code::Ok,
                    "{profile}"
                );
                assert_eq!(interp.result_bytes(), b"VALUE", "{profile}");
                assert_compiled(&selected, version);
            }
            let literal = obj::Owned::fresh(obj::new_string_bytes(b"original_element VALUE"));
            assert_eq!(
                interp.eval_generic_control_body(literal.as_ptr()),
                Code::Ok,
                "{profile}"
            );
            assert_eq!(interp.result_bytes(), b"VALUE", "{profile}");
            assert_compiled(&literal, version);
        }
    }

    #[test]
    fn compiled_stack_rejects_jim_before_changing_the_original_header() {
        let mut interp = native("jim");
        let original = original_list(&interp, &[b"set", b"written", b"VALUE"]);
        let before = obj::native_object_snapshot(original.as_ptr()).unwrap();
        assert_eq!(
            interp.eval_compiled_stack_control_body(original.as_ptr()),
            Code::Error
        );
        assert_eq!(
            obj::native_object_snapshot(original.as_ptr()).unwrap(),
            before
        );
    }
}
