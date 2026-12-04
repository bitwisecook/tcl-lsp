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

//! Frozen expansion values and their original written argument ownership.

use super::{Arc, ModuleCommandBindings, SourceScriptOperands};
use crate::registry_invocation::{EffectiveInvocationWord as Word, InvocationWordOrigin as Origin};
use tcl_source::words::WordExpr;

pub(super) fn freeze_word(
    word: &WordExpr,
    value: Option<&super::native_result::EvaluatedSourceValue>,
    name_value: Option<&super::original_name_value::OriginalProducedNameValue>,
    config: tcl_lexer::LexerConfig,
    state: &mut ModuleCommandBindings,
    registry: tcl_registry::facts::FactView<'_>,
) -> Result<Word, ()> {
    let expanded = matches!(word, WordExpr::Expand { .. });
    let inner = match word {
        WordExpr::Expand { word, .. } => word.as_ref(),
        _ => word,
    };
    let current_name = name_value.filter(|value| value.is_current(&state.source_variables));
    let mut frozen = current_name.map_or_else(
        || {
            value.map_or_else(
                || {
                    super::source_effective_words(
                        std::slice::from_ref(inner),
                        state.baseline.dialect,
                        Some((&state.source_variables, registry)),
                    )
                    .into_iter()
                    .next()
                    .unwrap_or(Word::Opaque)
                },
                |value| Word::Literal(value.text.clone()),
            )
        },
        |value| Word::from_bytes(value.bytes()),
    );
    if frozen == Word::Dynamic
        && let Some(policy) = state
            .source_variables
            .execution_name_policy
            .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
        && let Some(original) =
            super::original_name_value::original_native_word(inner, state, config)
        && let Some(shape) =
            crate::registry_invocation::original_array_element_word(&original, policy)
    {
        frozen = shape;
    }
    if !expanded {
        return Ok(frozen);
    }
    Arc::make_mut(&mut state.source_variables).invalidate_shared_representations();
    if let Some(value) = current_name {
        let values = tcl_syntax::list::split_native_list_bytes(
            value.bytes(),
            value.policy().string_protocol(),
        )
        .map_err(|_| ())?;
        let unicode = values
            .iter()
            .map(|value| std::str::from_utf8(value).ok().map(str::to_owned))
            .collect::<Option<Vec<_>>>();
        return Ok(unicode.map_or_else(
            || {
                Word::KnownByteExpansion(
                    values
                        .into_iter()
                        .map(|value| Arc::from(value.into_owned()))
                        .collect(),
                )
            },
            Word::KnownExpansion,
        ));
    }
    let Word::Literal(text) = frozen else {
        return Ok(Word::Expanded);
    };
    let Some(dialect) = state.baseline.dialect else {
        return Ok(Word::Expanded);
    };
    let rules = tcl_syntax::word_rules::WordValueRules::from_grammar(&dialect.lexer_grammar);
    let values = tcl_syntax::list::split_list_bytes_in(
        text.as_bytes(),
        rules.list,
        dialect.lexer_grammar.escapes,
    )
    .map_err(|_| ())?;
    let unicode = values
        .iter()
        .map(|value| std::str::from_utf8(value).ok().map(str::to_owned))
        .collect::<Option<Vec<_>>>();
    // The compatibility expansion carrier cannot represent non-Unicode
    // element values; do not replace their bytes with a Unicode spelling.
    Ok(unicode.map_or(Word::Expanded, Word::KnownExpansion))
}

pub(super) fn runtime_words(word: &Word) -> Vec<Word> {
    match word {
        Word::KnownExpansion(elements) => elements.iter().cloned().map(Word::Literal).collect(),
        Word::KnownByteExpansion(elements) => elements
            .iter()
            .map(|value| Word::from_bytes(value))
            .collect(),
        word => vec![word.clone()],
    }
}

impl<'a> SourceScriptOperands<'a> {
    pub(super) fn written_origin(self, argument: usize) -> Option<Origin> {
        if argument < self.target.prepended.len() {
            return Some(Origin::BindingPrefix(argument));
        }
        let argument = argument.checked_sub(self.target.prepended.len())?;
        let Some(written) = self.written_arguments else {
            return Some(Origin::Written(argument + 1));
        };
        let mut actual = argument.checked_add(1)?;
        for (index, word) in written.iter().enumerate() {
            let count = match word {
                Word::KnownExpansion(values) => values.len(),
                Word::KnownByteExpansion(values) => values.len(),
                Word::Expanded => return None,
                _ => 1,
            };
            if actual < count {
                return Some(match word {
                    Word::KnownExpansion(_) | Word::KnownByteExpansion(_) => {
                        Origin::ExpandedElement {
                            written: index,
                            element: actual,
                        }
                    }
                    _ => Origin::Written(index),
                });
            }
            actual = actual.checked_sub(count)?;
        }
        None
    }

    pub(super) fn written_word(self, argument: usize) -> Option<&'a WordExpr> {
        match self.written_origin(argument)? {
            Origin::Written(index) => self.words.get(index),
            _ => None,
        }
    }
}

impl super::SourceInvocationBinding {
    /// Original argument contents in a retained authored model. This grants
    /// no Native read, handler entry, quiet store or executable erasure.
    #[must_use]
    pub fn original_authored_written_argument_value(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
        argument: usize,
        metadata: crate::registry_invocation::InvocationMetadataContext<'_>,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<&str> {
        if !matches!(
            self.original_invocation_source_purpose(tokens, metadata, registry)?,
            super::OriginalInvocationSourcePurpose::Standalone
                | super::OriginalInvocationSourcePurpose::AuthoredSimulation
        ) {
            return None;
        }
        let written = argument.checked_add(1)?;
        if tokens.synthetic.is_some()
            || self.original_lexer_config_for_tokens(tokens).is_none()
            || self.variable_context.dynamic_bindings
            || self.variable_context.dynamic_traces
            || self.variable_context.interpreter.is_some()
            || self.variable_context.execution.is_some()
            || matches!(tokens.words().get(written)?, WordExpr::Expand { .. })
            || self.frozen_written_words()?.len() != tokens.words().len()
        {
            return None;
        }
        let value = self.evaluated_written_argument_value(argument)?;
        (self.frozen_written_words()?.get(written)?.literal_bytes() == Some(value.as_bytes()))
            .then_some(value)
    }
}
