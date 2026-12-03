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

//! Positioned Logical procedure-header advice through the existing source cells.

use super::{
    AdviceCell, AdviceGraph, AdviceNamingPolicy, OriginalLogicalAbsoluteCommandCandidate,
    OriginalSourceCommandTransition, OriginalSourceTransitionAdviceTape, SourceAdviceWord,
    original_words,
};
use crate::analyser::AnalysisResult;
use crate::analyser::types::LogicalSourceProcedureDeclaration;
use std::sync::Arc;
use tcl_lexer::{NativeWord, SourceImage};
use tcl_model::input::ResolvedAnalysisInput;

#[derive(Debug, Clone, PartialEq, Eq)]
enum SourceRecipe {
    Named(Box<super::logical_navigation::OriginalLogicalVariableWords>),
    Absolute(Box<OriginalLogicalAbsoluteCommandCandidate>),
}

/// One actual original source call's conditional header selection. The original
/// definition transition, complete current argv, alias/move lineage, captured
/// prefix and caller source recipe remain held. This supplies no installed
/// procedure, actual call, Native formal grammar, entered frame or edit grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalLogicalProcedureCall {
    input: ResolvedAnalysisInput,
    original: Arc<[NativeWord]>,
    recipe: SourceRecipe,
    definition: Arc<OriginalSourceCommandTransition>,
    slot: tcl_core_types::ByteCommandSlot,
    prefix: Vec<SourceAdviceWord>,
    lineage: Vec<Arc<OriginalSourceCommandTransition>>,
    earlier_unknown_mutations: bool,
    operand_effects: bool,
}
impl OriginalLogicalProcedureCall {
    /// Whole current written vector; captured prefix words never gain its spans.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.original
    }
    /// Genuine selected original definition, independent of reporting labels.
    #[must_use]
    pub fn definition(&self) -> &OriginalSourceCommandTransition {
        &self.definition
    }
    /// Conditional source slot reached by the original cell/alias walk. This
    /// grants no installed command table, executed lookup or Native identity.
    #[must_use]
    pub const fn source_slot(&self) -> &tcl_core_types::ByteCommandSlot {
        &self.slot
    }
    /// Original alias/move recipes, without successful transition execution.
    #[must_use]
    pub fn lineage(&self) -> &[Arc<OriginalSourceCommandTransition>] {
        &self.lineage
    }
    /// Captured post-head values occupy slots without written cursor anchors.
    #[must_use]
    pub fn captured_argument_count(&self) -> usize {
        self.prefix.len()
    }
    /// Earlier and current operand effects remain source applicability debt.
    /// False still grants no installed lookup or entered procedure/frame.
    #[must_use]
    pub const fn has_unresolved_applicability(&self) -> bool {
        self.earlier_unknown_mutations || self.operand_effects
    }
    /// Exact full image/input/Registry and independently retained source recipe.
    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, input: &ResolvedAnalysisInput) -> bool {
        self.input == *input
            && input.has_logical_source_name_context()
            && self
                .original
                .iter()
                .all(|word| word.image() == image && word.config() == input.lexer_config())
            && self
                .definition
                .original_words()
                .iter()
                .all(|word| word.image() == image && word.config() == input.lexer_config())
            && self.prefix.iter().all(|word| {
                word.original.image() == image && word.original.config() == input.lexer_config()
            })
            && match &self.recipe {
                SourceRecipe::Named(recipe) => {
                    super::logical_navigation::OriginalLogicalVariableWords::matches_original_source_words(recipe, image, input, &self.original)
                }
                SourceRecipe::Absolute(recipe) => {
                    recipe.matches_source(image, input)
                        && recipe.original_words() == self.original.as_ref()
                }
            }
    }
    fn matches_analysis(&self, analysis: &AnalysisResult) -> bool {
        let Some(input) = analysis.resolved_input.as_ref() else {
            return false;
        };
        let Some(head) = self.original.first() else {
            return false;
        };
        analysis.allows_retained_logical_declaration_advice()
            && analysis.matches_original_source_image(head.image(), input.lexer_config())
            && self.matches_source(head.image(), input)
            && analysis
                .retained_command_realm()
                .and_then(|realm| {
                    crate::realm::CommandBindingRealm::original_logical_procedure_call_at(
                        realm,
                        input,
                        head.span().start(),
                    )
                })
                .as_ref()
                == Some(self)
    }
    /// Join only the independently genuine header at this exact original
    /// definition site/vector. Missing/conflicting cards stay unavailable; no
    /// final reporting procedure map or rendered terminal spelling is searched.
    #[must_use]
    pub fn declaration<'a>(
        &self,
        analysis: &'a AnalysisResult,
    ) -> Option<&'a LogicalSourceProcedureDeclaration> {
        self.matches_analysis(analysis).then_some(())?;
        let mut declarations = analysis
            .logical_source_procedure_declarations()
            .filter(|header| {
                LogicalSourceProcedureDeclaration::matches_original_source_transition(
                    header,
                    analysis,
                    &self.definition,
                )
            });
        let header = declarations.next()?;
        declarations.next().is_none().then_some(header)
    }
    /// Cursor ordinals are source geometry only. Native expansion/list/formal
    /// policies remain separate; unrepresented Logical expansion stays unknown.
    #[must_use]
    pub fn active_parameter_for_cursor(
        &self,
        cursor: &tcl_lexer::word_parts::ArgumentCursor,
    ) -> Option<u32> {
        let head = self.original.first()?;
        let config = self
            .input
            .lexer_config()
            .at_depth(u32::from(cursor.region_span().start() != 0));
        if !cursor.matches_source(head.image(), cursor.region_span(), config)
            || cursor.head_span() != head.span()
            || cursor.written_word_count() != self.original.len()
            || self.prefix.iter().any(|word| word.original.group().expand)
        {
            return None;
        }
        let written = cursor.word_index();
        if written == 0
            || written > self.original.len()
            || (!cursor.is_empty_boundary() && written == self.original.len())
            || self
                .original
                .iter()
                .take(written.saturating_add(1))
                .skip(1)
                .any(|word| word.group().expand)
        {
            return None;
        }
        u32::try_from(self.prefix.len().checked_add(written.checked_sub(1)?)?).ok()
    }
}
impl OriginalSourceTransitionAdviceTape {
    pub(super) fn retain_logical_procedure_call(
        &mut self,
        graph: &AdviceGraph,
        original: &[NativeWord],
    ) {
        let Some(head) = original.first() else {
            return;
        };
        if !matches!(graph.policy, AdviceNamingPolicy::Logical(_)) {
            return;
        }
        let call = self.capture_logical_procedure_call(graph, original);
        super::source_class::merge_receipt(
            &mut self.logical_procedure_calls,
            head.span().start(),
            call,
        );
    }
    /// Record this walk's capture, including a withdrawal, only where the walk
    /// holds a Named or Absolute source recipe at this head. Without either, a
    /// failed capture is absence, never evidence against another walk's receipt.
    pub(super) fn retain_recipe_logical_procedure_call(
        &mut self,
        graph: &AdviceGraph,
        original: &[NativeWord],
    ) {
        let Some(head) = original.first() else {
            return;
        };
        let AdviceNamingPolicy::Logical(input) = &graph.policy else {
            return;
        };
        if self
            .original_logical_source_word_context(input, original)
            .is_none()
            && self
                .logical_absolute_navigation
                .get(&head.span().start())
                .and_then(Option::as_ref)
                .is_none()
        {
            return;
        }
        self.retain_logical_procedure_call(graph, original);
    }
    fn capture_logical_procedure_call(
        &self,
        graph: &AdviceGraph,
        original: &[NativeWord],
    ) -> Option<OriginalLogicalProcedureCall> {
        let AdviceNamingPolicy::Logical(input) = &graph.policy else {
            return None;
        };
        let head = original.first()?;
        let recipe = self
            .original_logical_source_word_context(input, original)
            .map(|recipe| SourceRecipe::Named(Box::new(recipe)))
            .or_else(|| {
                self.logical_absolute_navigation
                    .get(&head.span().start())
                    .and_then(Option::as_ref)
                    .map(|recipe| SourceRecipe::Absolute(Box::new(recipe.clone())))
            })?;
        let written = original_words(original, &graph.policy)?;
        let name = written.first()?.input.as_ref()?;
        name.logical_input()?;
        let mut selected: super::SourceAliasCellSelection<'_> = graph.resolve_source_cell(name)?;
        let AdviceCell::LogicalSourceProcedure {
            definition,
            lineage,
        } = selected.cell
        else {
            return None;
        };
        selected.lineage.extend(lineage.iter().cloned());
        for (ordinal, word) in selected.prefix.iter_mut().enumerate() {
            word.origin = crate::registry_invocation::InvocationWordOrigin::BindingPrefix(ordinal);
        }
        let call = OriginalLogicalProcedureCall {
            input: input.clone(),
            original: Arc::from(original),
            recipe,
            definition: Arc::clone(definition),
            slot: selected.slot,
            prefix: selected.prefix,
            lineage: selected.lineage,
            earlier_unknown_mutations: !graph.uncertain_operations.is_empty(),
            operand_effects: !super::body_effects::original_operand_effects(original).is_empty(),
        };
        call.matches_source(head.image(), input).then_some(call)
    }
    pub(crate) fn logical_procedure_call_inventory(
        &self,
        input: &ResolvedAnalysisInput,
        image: &SourceImage,
    ) -> Vec<OriginalLogicalProcedureCall> {
        self.logical_procedure_calls
            .keys()
            .filter_map(|offset| self.logical_procedure_call_at(input, image, *offset))
            .collect()
    }

    pub(crate) fn logical_procedure_call_at(
        &self,
        input: &ResolvedAnalysisInput,
        image: &SourceImage,
        offset: u32,
    ) -> Option<OriginalLogicalProcedureCall> {
        let call = self.logical_procedure_calls.get(&offset)?.as_ref()?;
        (call.original.first()?.span().start() == offset && call.matches_source(image, input))
            .then(|| call.clone())
    }
}
