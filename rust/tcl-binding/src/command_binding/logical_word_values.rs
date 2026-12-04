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

//! Original Logical word values, independently of static words and Native reads.

use super::{Arc, ModuleCommandBindings, SourceExecutionContext};
use crate::var_resolve::{ContentsOrigin, ResolveContext};
use tcl_lexer::{ExecutablePart, NativeWord};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::origin::SourceOriginId;
use tcl_source::words::SourceSite;

/// A current source value retains its original word and stored read provenance.
/// It cannot become a static word, Native argv, read or completed invocation.
pub(super) struct LogicalOriginalWordValue {
    input: ResolvedAnalysisInput,
    source: Arc<SourceOriginId>,
    frame: tcl_names::variable::VariableExecutionFrame,
    namespace: SourceNamespaceKey,
    variables: Arc<ResolveContext>,
    word: NativeWord,
    value: String,
}

impl LogicalOriginalWordValue {
    pub(super) fn capture_invocation(
        words: &[tcl_source::words::WordExpr],
        offset: u32,
        state: &ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<Vec<Self>> {
        super::logical_definition::original_invocation_words(words, offset, state, context)?
            .into_iter()
            .map(|word| Self::capture(word, state, context))
            .collect()
    }

    fn capture(
        word: NativeWord,
        state: &ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> Option<Self> {
        let input = super::logical_definition::logical_entry(state, context)?;
        let source = state.current_source_origin.as_ref()?;
        if word.image() != source.source_image()
            || word.config() != context.config
            || state.variable_frame != *context.frame
            || state.source_variables.namespace != context.namespace
        {
            return None;
        }
        let bytes = tcl_syntax::word_rules::original_word_unicode_value_with_variables(
            &word,
            |arena, component| {
                let ExecutablePart::Variable { name, index: None } = component.part else {
                    return None;
                };
                if tcl_syntax::naming::split_element_ref_bytes(arena.bytes(name)?).is_some() {
                    return None;
                }
                let spelling = std::str::from_utf8(arena.bytes(component.span)?).ok()?;
                let original = (spelling, SourceSite::source(component.span));
                let access =
                    super::original_variable_compilation::logical_original_substitution_access(
                        Some(&original),
                        Some(arena),
                        state,
                        context,
                    )?;
                if access.dynamic
                    || access.observed
                    || access.kind != tcl_names::place::PlaceKind::Scalar
                    || access.index.is_some()
                    || !super::logical_operation::logical_cell_is_local(&access, state, context)
                    || !state.source_variables.contents_have_source(&access, source)
                    || !matches!(
                        state.source_variables.contents_origin(&access),
                        ContentsOrigin::WrittenAt(_)
                    )
                {
                    return None;
                }
                Some(
                    state
                        .source_variables
                        .literal_contents_at(&access, context.registry)?
                        .as_bytes()
                        .to_vec(),
                )
            },
        )?;
        Some(Self {
            input: input.clone(),
            source: Arc::clone(source),
            frame: state.variable_frame.clone(),
            namespace: context.namespace_identity(),
            variables: Arc::clone(&state.source_variables),
            word,
            value: String::from_utf8(bytes).ok()?,
        })
    }

    pub(super) fn is_current(
        &self,
        state: &ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> bool {
        super::logical_definition::logical_entry(state, context) == Some(&self.input)
            && state.current_source_origin.as_ref() == Some(&self.source)
            && state.variable_frame == self.frame
            && context.namespace_identity() == self.namespace
            && state.source_variables == self.variables
            && self.word.image() == self.source.source_image()
            && self.word.config() == context.config
    }

    pub(super) fn word(&self) -> &NativeWord {
        &self.word
    }

    pub(super) fn value(&self) -> &str {
        &self.value
    }
}
