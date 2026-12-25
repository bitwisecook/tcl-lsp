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

//! Descriptor-selected case bodies, with exact entered list-element provenance.

use super::{
    Arc, ModuleCommandBindings, SourceCommandBindings, SourceExecutionContext,
    SourceNativeInvocation, SourceOutcomes, boxed_source_branch, compiled_invocation,
    evaluated_script_realm, opaque_source_invocation,
};
use tcl_names::command::CommandAllocationSite;

impl SourceCommandBindings {
    pub(super) fn walk_case_bodies(
        &mut self,
        selection: &tcl_registry::case_bodies::CaseBodyOperands,
        native: SourceNativeInvocation<'_>,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        let incoming = boxed_source_branch(state);
        let mut outcomes = SourceOutcomes::normal(&incoming);
        let context = if selection.selection_unknown
            || selection.no_match_possible
            || selection.bodies.len() != 1
        {
            context.conditional()
        } else {
            context
        };
        for operand in &selection.bodies {
            let mut branch = boxed_source_branch(&incoming);
            outcomes.join(&self.walk_case_body(*operand, native, &mut branch, context));
        }
        let is_list_form = selection
            .bodies
            .iter()
            .all(|body| body.list_element.is_some());
        if selection.selection_unknown && is_list_form {
            // Tcl 8.4 raises when the subject before an arm list turns out to
            // be an option, because too few words are left.
            outcomes.add_abrupt(
                tcl_registry::completion_route::InvocationCompletionRoute::Tcl(
                    tcl_registry::completion::CompletionCode::Error,
                ),
                &incoming,
            );
        } else if selection.selection_unknown {
            let mut uncertain = boxed_source_branch(&incoming);
            outcomes.join(&opaque_source_invocation(&mut uncertain));
        }
        outcomes.publish(state);
        outcomes
    }

    fn walk_case_body(
        &mut self,
        operand: tcl_registry::body_execution::BodyOperand,
        native: SourceNativeInvocation<'_>,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        let Some(element) = operand.list_element else {
            return self.walk_body_operand(
                operand.argument,
                native.script_operands(),
                state,
                &context,
            );
        };
        let operands = native.script_operands();
        let realm =
            evaluated_script_realm(operand.argument..operand.argument + 1, operands, context);
        let context = compiled_invocation::body_context(operand.argument, operands, state, context);
        let context = SourceExecutionContext {
            control: (context).control.with_realm(realm),
            ..context
        };
        let Some(origin) = state.current_source_origin.as_ref() else {
            return opaque_source_invocation(state);
        };
        let parent = CommandAllocationSite {
            source: Arc::clone(origin),
            offset: context.invocation_offset,
        };
        let word = operand
            .argument
            .checked_sub(operands.target.prepended.len())
            .and_then(|index| operands.words.get(index + 1));
        let Some(list) = super::retained_script_operand(
            operand.argument,
            operands,
            state,
            context.invocation_offset,
            context.config,
        ) else {
            return opaque_source_invocation(state);
        };
        let Some(script) = list.list_element(
            parent.clone(),
            operand.argument,
            element,
            tcl_syntax::word_rules::WordValueRules::from_config(&context.config),
        ) else {
            return opaque_source_invocation(state);
        };
        if let Some(word) = word {
            self.record_executed_word(
                &parent.source,
                word.source().span,
                Some(element),
                script.clone(),
            );
        }
        if context.entered_frame().is_some() {
            self.record_executed_script(
                parent,
                operand.argument,
                script.clone(),
                context.entered_frame(),
                state.source_variables.namespace_identity.as_ref(),
            );
        } else {
            self.record_conditional_in_frame_script(
                parent,
                operand.argument,
                script.clone(),
                Some(&context.namespace_identity()),
            );
        }
        let previous = state
            .current_source_origin
            .replace(Arc::clone(&script.origin));
        let mut outcomes = self.walk_source_image(&script.text, script.base(), state, &context);
        outcomes.restore_source_origin(previous.as_ref());
        outcomes.publish(state);
        outcomes
    }
}
