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

//! Native assignment evaluates each original target after the preceding store.

use super::{
    Arc, ModuleCommandBindings, PreparedSourceArguments, SourceArgumentReceipts,
    SourceCommandBindings, SourceCommandInput, SourceExecutionContext, SourceObserverExecution,
    SourceOutcomes, compiled_invocation, frozen_arguments, literal_object_pool, native_result,
    opaque_source_invocation, original_name_value, publish_source_branch,
    source_argument_context_boxed, source_arguments, source_effective_words, variable_observers,
};
use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand as Operand;
use tcl_registry::native_list_operations_compilation::{
    NativeListOperationInstruction as Plan, NativeListVariableOperand as Target,
};

struct AssignmentRun<'a> {
    input: SourceCommandInput<'a>,
    base: u32,
    prepared: Box<PreparedSourceArguments>,
    converted: Option<Vec<original_name_value::OriginalProducedNameValue>>,
    conversion_operation: Option<original_name_value::OriginalProducedNameValue>,
    list_operand: &'a Operand,
    pool: Option<literal_object_pool::SourceOrdinaryLiteralPool>,
}

#[derive(Clone, Copy)]
struct AssignmentProgress {
    entered: bool,
    evaluated_targets: usize,
    target_count: usize,
}

impl SourceCommandBindings {
    pub(super) fn walk_original_list_assignment(
        &mut self,
        input: SourceCommandInput<'_>,
        base: u32,
        state: &mut ModuleCommandBindings,
        compiled: &compiled_invocation::CompiledInvocationSelection,
        context: &SourceExecutionContext<'_>,
    ) -> Option<SourceOutcomes> {
        #[cfg(test)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_ASSIGNMENT").is_some() {
            eprintln!(
                "ORIGINAL_ASSIGNMENT offset={} stage=selection preview={} live={} unknown={} error={} named={} proofs={} structured={}",
                input.segment.span.start(),
                self.declaration_preview_depth,
                compiled.live,
                compiled.unknown,
                compiled.compile_error,
                compiled.named.len(),
                compiled.proofs.len(),
                compiled.structured.is_some(),
            );
        }
        if self.declaration_preview_depth != 0
            || compiled.live
            || compiled.unknown
            || compiled.compile_error
            || !compiled.named.is_empty()
            || compiled.proofs.is_empty()
        {
            return None;
        }
        let preparation = compiled.structured.as_ref()?;
        let tcl_registry::native_instruction_plan::NativeInstructionPlan::ListOperations(
            Plan::Assign { list, targets },
        ) = preparation.recipe()
        else {
            return None;
        };
        let mut run = AssignmentRun::new(input, base, list, state);
        let mut outcomes = self.evaluate_assignment_operand(list, &mut run, state, context);
        #[cfg(test)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_ASSIGNMENT").is_some() {
            eprintln!(
                "ORIGINAL_ASSIGNMENT offset={} stage=list normal={} complete={} targets={}",
                input.segment.span.start(),
                outcomes.normal.is_some(),
                run.prepared.complete_normally,
                targets.len(),
            );
        }
        let mut entered = false;
        let mut evaluated_targets = 0;
        for (index, target) in targets.iter().enumerate() {
            let Some(normal) = outcomes.normal.take() else {
                break;
            };
            publish_source_branch(state, normal);
            let operand = target_operand(target);
            let evaluated = self.evaluate_assignment_operand(operand, &mut run, state, context);
            let name = run.operand_value(operand).map(str::to_owned);
            outcomes.join(&evaluated);
            let Some(normal) = outcomes.normal.take() else {
                break;
            };
            publish_source_branch(state, normal);
            entered = true;
            evaluated_targets += 1;
            outcomes.join(&self.store_assignment_member(
                index,
                name.as_deref(),
                &mut run,
                state,
                *context,
            ));
        }
        Some(self.finish_list_assignment(
            &mut run,
            state,
            compiled,
            context,
            outcomes,
            AssignmentProgress {
                entered,
                evaluated_targets,
                target_count: targets.len(),
            },
        ))
    }

    fn finish_list_assignment(
        &mut self,
        run: &mut AssignmentRun<'_>,
        state: &mut ModuleCommandBindings,
        compiled: &compiled_invocation::CompiledInvocationSelection,
        context: &SourceExecutionContext<'_>,
        mut outcomes: SourceOutcomes,
        progress: AssignmentProgress,
    ) -> SourceOutcomes {
        let input = run.input;
        if let Some(normal) = outcomes.normal.take() {
            publish_source_branch(state, normal);
            let mut result = SourceOutcomes::invocation(
                state,
                tcl_registry::completion_route::InvocationCompletionRoute::Tcl(
                    tcl_registry::completion::CompletionCode::Ok,
                ),
            );
            if let Some(members) = &run.converted
                && let Some(operation) = &run.conversion_operation
            {
                let remainder = members.get(progress.target_count..).unwrap_or_default();
                result.normal_name_value =
                    original_name_value::OriginalProducedNameValue::list_result(
                        remainder, operation,
                    )
                    .filter(|value| value.is_current(&state.source_variables))
                    .map(Arc::new);
                let text = result
                    .normal_name_value
                    .as_deref()
                    .and_then(|value| ascii_value(value.bytes()))
                    .map(str::to_owned);
                result.normal_value = text.map(|text| {
                    Arc::new(native_result::EvaluatedSourceValue {
                        text,
                        representation: tcl_syntax::value::ValueRepresentation::List,
                        numeric: None,
                    })
                });
            }
            outcomes.join(&result);
        }
        if progress.entered {
            run.prepared.complete_normally &= progress.evaluated_targets == progress.target_count;
            run.prepared.effective = run
                .prepared
                .written_arguments
                .iter()
                .flat_map(frozen_arguments::runtime_words)
                .collect();
            let argument_context = source_argument_context_boxed(
                context,
                SourceArgumentReceipts {
                    arguments: &run.prepared.written_arguments,
                    values: &run.prepared.written_values,
                    name_values: &run.prepared.written_name_values,
                    representations: &run.prepared.written_representations,
                    objects: &run.prepared.written_objects,
                    prefixes: &run.prepared.written_method_prefixes,
                    reads: &run.prepared.written_variable_reads,
                },
            );
            let arguments = argument_context.context();
            let input = SourceCommandInput {
                effective: &run.prepared.effective,
                ..input
            };
            let basis = self.record_evaluated_source_point(
                input,
                state,
                compiled,
                SourceObserverExecution::from_observed(false),
                run.prepared.complete_normally,
                &arguments,
            );
            outcomes.retain_complete_normal_evaluation();
            self.record_invocation_normal_result(basis, &outcomes);
        }
        outcomes.publish(state);
        outcomes
    }

    fn evaluate_assignment_operand(
        &mut self,
        operand: &Operand,
        run: &mut AssignmentRun<'_>,
        state: &mut ModuleCommandBindings,
        context: &SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        match operand {
            Operand::LiteralExpansion { original_word, .. } => {
                // This member is an authenticated parser TEXT expansion, with no runtime substitutions.
                let Some(word) = run.input.words.get(*original_word) else {
                    return opaque_source_invocation(state);
                };
                let Some(name_value) =
                    super::original_name_value::capture_word(word, state, context.config)
                else {
                    return opaque_source_invocation(state);
                };
                let Ok(frozen) = frozen_arguments::freeze_word(
                    word,
                    None,
                    Some(&name_value),
                    context.config,
                    state,
                    context.registry,
                ) else {
                    return SourceOutcomes::invocation(
                        state,
                        tcl_registry::completion_route::InvocationCompletionRoute::Tcl(
                            tcl_registry::completion::CompletionCode::Error,
                        ),
                    );
                };
                Arc::make_mut(&mut run.prepared.written_arguments)[*original_word] = frozen;
                run.prepared.written_name_values[*original_word] = Some(Arc::new(name_value));
                SourceOutcomes::normal(state)
            }
            Operand::Original(index) => {
                let Ok(source) = run.input.image.try_text() else {
                    return opaque_source_invocation(state);
                };
                let prepared = self.prepare_source_argument_range(
                    source_arguments::SourceArgumentSlice {
                        source,
                        base: run.base,
                        words: run.input.words,
                        selected: *index..*index + 1,
                    },
                    state,
                    run.input.segment,
                    context,
                );
                run.prepared.complete_normally &= prepared.complete_normally && prepared.ready;
                let ready = prepared.ready;
                if ready {
                    run.replace_argument(*index, &prepared);
                }
                let mut outcomes = prepared.into_outcomes();
                if ready {
                    outcomes.join(&SourceOutcomes::normal(state));
                }
                outcomes
            }
        }
    }

    fn assignment_conversion_failure(
        &mut self,
        index: usize,
        run: &mut AssignmentRun<'_>,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<SourceOutcomes> {
        #[cfg(not(test))]
        let _ = index;
        let closed = run.list_effects_closed(state, context);
        #[cfg(test)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_ASSIGNMENT").is_some() {
            eprintln!(
                "ORIGINAL_ASSIGNMENT offset={} target={} stage=conversion effects={} converted={} pool={}",
                run.input.segment.span.start(),
                index,
                closed,
                run.converted.is_some(),
                state
                    .ordinary_literal_pool
                    .as_ref()
                    .is_some_and(literal_object_pool::SourceOrdinaryLiteralPool::effects_current),
            );
        }
        self.record_object_callback_effects(state, run.input.segment.span.start(), closed);
        if !closed {
            return Some(opaque_source_invocation(state));
        }
        if run.converted.is_none() {
            let Some(list) = run.operand_input(run.list_operand, state, context.config) else {
                return Some(opaque_source_invocation(state));
            };
            let Some(children) = list.original_list_elements() else {
                return Some(
                    if tcl_syntax::list::split_native_list_bytes(
                        list.bytes(),
                        list.policy().string_protocol(),
                    )
                    .is_err()
                    {
                        SourceOutcomes::invocation(
                            state,
                            tcl_registry::completion_route::InvocationCompletionRoute::Tcl(
                                tcl_registry::completion::CompletionCode::Error,
                            ),
                        )
                    } else {
                        opaque_source_invocation(state)
                    },
                );
            };
            run.conversion_operation =
                original_name_value::OriginalProducedNameValue::from_source_input(
                    &list,
                    &state.source_variables,
                );
            run.converted = children
                .iter()
                .map(|child| {
                    original_name_value::OriginalProducedNameValue::from_source_input(
                        child,
                        &state.source_variables,
                    )
                })
                .collect();
            if run.conversion_operation.is_none() || run.converted.is_none() {
                return Some(opaque_source_invocation(state));
            }
        }
        None
    }

    fn store_assignment_member(
        &mut self,
        index: usize,
        name: Option<&str>,
        run: &mut AssignmentRun<'_>,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        if let Some(failure) = self.assignment_conversion_failure(index, run, state, context) {
            return failure;
        }
        let argument_context = source_argument_context_boxed(
            &context,
            SourceArgumentReceipts {
                arguments: &run.prepared.written_arguments,
                values: &run.prepared.written_values,
                name_values: &run.prepared.written_name_values,
                representations: &run.prepared.written_representations,
                objects: &run.prepared.written_objects,
                prefixes: &run.prepared.written_method_prefixes,
                reads: &run.prepared.written_variable_reads,
            },
        );
        let arguments = argument_context.context();
        let Some(compilation) = arguments.original_variable_compilation else {
            #[cfg(test)]
            if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_ASSIGNMENT").is_some() {
                eprintln!(
                    "ORIGINAL_ASSIGNMENT offset={} target={} stage=missing-compilation",
                    run.input.segment.span.start(),
                    index
                );
            }
            return opaque_source_invocation(state);
        };
        let Some(target) =
            super::original_variable_compilation::original_compiler_list_assignment_operand(
                compilation,
                index,
                &state.source_variables,
            )
        else {
            #[cfg(test)]
            if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_ASSIGNMENT").is_some() {
                eprintln!(
                    "ORIGINAL_ASSIGNMENT offset={} target={} stage=missing-target",
                    run.input.segment.span.start(),
                    index
                );
            }
            return opaque_source_invocation(state);
        };
        let receiver = target.resolve(
            &state.source_variables,
            context.registry,
            false,
            tcl_registry::TraceOperation::Write,
        );
        let name_value = run
            .converted
            .as_ref()
            .and_then(|members| members.get(index))
            .cloned()
            .or_else(|| {
                original_name_value::OriginalProducedNameValue::list_assignment_empty(
                    run.conversion_operation.as_ref()?,
                )
            });
        let value = name_value
            .as_ref()
            .and_then(|value| ascii_value(value.bytes()));
        #[cfg(test)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_ORIGINAL_ASSIGNMENT").is_some() {
            eprintln!(
                "ORIGINAL_ASSIGNMENT offset={} target={} stage=store receiver={receiver:?} value={} current={} normal-write={}",
                run.input.segment.span.start(),
                index,
                name_value.is_some(),
                name_value
                    .as_ref()
                    .is_some_and(|value| value.is_current(&state.source_variables)),
                state
                    .source_variables
                    .original_normal_value_write(&receiver, context.registry)
                    .is_some(),
            );
        }
        self.walk_original_opcode_store(
            variable_observers::OriginalOpcodeStore {
                receiver: &receiver,
                reference: name,
                value,
                name_value: name_value.as_ref(),
                offset: run.input.segment.span.start(),
            },
            state,
            context,
        )
    }
}

// The logical compatibility table retains ASCII only. Exact native bytes
// travel separately and never borrow this presentation as a name producer.
fn ascii_value(bytes: &[u8]) -> Option<&str> {
    bytes
        .iter()
        .all(u8::is_ascii)
        .then(|| std::str::from_utf8(bytes).ok())
        .flatten()
}

fn target_operand(target: &Target) -> &Operand {
    match target {
        Target::Original { operand, .. } | Target::ExpandedLiteral { operand, .. } => operand,
    }
}
impl<'a> AssignmentRun<'a> {
    fn new(
        input: SourceCommandInput<'a>,
        base: u32,
        list_operand: &'a Operand,
        state: &ModuleCommandBindings,
    ) -> Self {
        let mut prepared = PreparedSourceArguments::boxed(input.words.len());
        prepared.written_arguments =
            source_effective_words(input.words, state.baseline.dialect, None).into();
        prepared.written_values.resize(input.words.len(), None);
        prepared.written_name_values.resize(input.words.len(), None);
        prepared
            .written_representations
            .resize(input.words.len(), None);
        prepared.written_objects.resize(input.words.len(), None);
        prepared
            .written_method_prefixes
            .resize(input.words.len(), None);
        prepared
            .written_variable_reads
            .resize(input.words.len(), None);
        Self {
            input,
            base,
            prepared,
            converted: None,
            conversion_operation: None,
            list_operand,
            pool: state.ordinary_literal_pool.clone(),
        }
    }
    fn replace_argument(&mut self, index: usize, operand: &PreparedSourceArguments) {
        Arc::make_mut(&mut self.prepared.written_arguments)[index] =
            operand.written_arguments[0].clone();
        self.prepared.written_values[index].clone_from(&operand.written_values[0]);
        self.prepared.written_name_values[index].clone_from(&operand.written_name_values[0]);
        self.prepared.written_representations[index]
            .clone_from(&operand.written_representations[0]);
        self.prepared.written_objects[index].clone_from(&operand.written_objects[0]);
        self.prepared.written_method_prefixes[index]
            .clone_from(&operand.written_method_prefixes[0]);
        self.prepared.written_variable_reads[index].clone_from(&operand.written_variable_reads[0]);
    }
    fn operand_input(
        &self,
        operand: &Operand,
        state: &ModuleCommandBindings,
        config: tcl_lexer::LexerConfig,
    ) -> Option<crate::signature_scan::scope::SignatureSourceNameInput> {
        use crate::signature_scan::scope::{SignatureSourceNameInput, SignatureSourceNameValue};
        match operand {
            Operand::Original(index) => {
                let value = self.prepared.written_name_values.get(*index)?.as_deref()?;
                value.is_current(&state.source_variables).then(|| {
                    SignatureSourceNameInput::OriginalValue(
                        SignatureSourceNameValue::from_original_produced_value(value),
                    )
                })
            }
            Operand::LiteralExpansion {
                original_word,
                value_span,
                ..
            } => {
                let word = original_name_value::original_native_word(
                    self.input.words.get(*original_word)?,
                    state,
                    config,
                )?;
                let policy = state
                    .source_variables
                    .execution_name_policy?
                    .native_recipe()?;
                let parent = SignatureSourceNameInput::OriginalValue(
                    SignatureSourceNameValue::from_original_static_word(
                        &word,
                        tcl_syntax::word_rules::WordValueRules::from_config(&config),
                        policy,
                    )?,
                );
                let mut children = parent
                    .original_list_elements_with_source_spans()?
                    .into_iter()
                    .filter(|(_, span)| *span == Some(*value_span));
                let child = children.next()?.0;
                children.next().is_none().then_some(child)
            }
        }
    }

    fn operand_value<'b>(&'b self, operand: &'b Operand) -> Option<&'b str> {
        match operand {
            Operand::Original(index) => self
                .prepared
                .written_arguments
                .get(*index)?
                .as_registry_word()
                .literal(),
            Operand::LiteralExpansion { value, .. } => std::str::from_utf8(value).ok(),
        }
    }
    fn list_effects_closed(
        &self,
        state: &ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> bool {
        if self.converted.is_some()
            && self.pool == state.ordinary_literal_pool
            && self
                .pool
                .as_ref()
                .is_some_and(literal_object_pool::SourceOrdinaryLiteralPool::effects_current)
        {
            return true;
        }
        match self.list_operand {
            Operand::LiteralExpansion { .. } => state
                .ordinary_literal_pool
                .as_ref()
                .is_some_and(literal_object_pool::SourceOrdinaryLiteralPool::effects_current),
            Operand::Original(index) => {
                self.prepared.written_representations[*index]
                    .as_ref()
                    .is_some_and(|receipt| {
                        receipt.callback_input_is_closed_for(
                            &state.source_variables,
                            tcl_registry::list_object_methods::NativeListMethod::Index,
                        )
                    })
                    || self.operand_value(self.list_operand).is_some_and(|value| {
                        literal_object_pool::SourceOrdinaryLiteralObject::capture_original_word(
                            &self.input.words[*index],
                            value,
                            state,
                            context.config,
                        )
                        .is_some()
                    })
            }
        }
    }
}
