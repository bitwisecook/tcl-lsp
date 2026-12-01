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

//! Freeze each reached template component before the next component executes.

use super::{
    Arc, ModuleCommandBindings, SourceCommandBindings, SourceExecutionContext, SourceOutcomes,
};
use tcl_source::words::WordPart;

impl SourceCommandBindings {
    pub(super) fn walk_template_substitutions(
        &mut self,
        word: &tcl_source::words::WordExpr,
        parts: &[WordPart],
        document: &str,
        base: u32,
        state: &mut ModuleCommandBindings,
        context: SourceExecutionContext<'_>,
    ) -> SourceOutcomes {
        let mut outcomes = SourceOutcomes::normal(state);
        let mut value = Some(String::new());
        let mut string_inputs = super::native_string_access::TemplateInputs::new(state);
        let native = super::original_name_value::original_native_word(word, state, context.config);
        // This closes evaluation of source text only. The independent literal
        // world excludes custom object methods; value bytes do not close a
        // substituted object's rendering or any command handler.
        // Implementation contract: naming.source.original-jim-text-evaluation
        // docs/design/analysis/name-resolution-proofs/original-jim-text-evaluation.md
        let static_text_complete = native.is_some()
            && parts
                .iter()
                .all(|part| matches!(part, WordPart::Text { .. }))
            && state.ordinary_literal_pool.as_ref().is_some_and(
                super::literal_object_pool::SourceOrdinaryLiteralPool::text_effects_current,
            );
        let mut native_value: Option<super::original_name_value::OriginalProducedNameValue> = None;
        let mut native_complete = true;
        let mut index = native
            .as_ref()
            .and_then(|word| EvaluatedVariableIndex::new(word, &state.source_variables));
        for part in parts {
            let Some(continuing) = outcomes.normal.take() else {
                break;
            };
            *state = *continuing;
            let next = match part {
                WordPart::Variable { spelling, source } => self.observe_variable_substitution(
                    spelling, source, document, base, state, context,
                ),
                WordPart::CommandSubstitution { spelling, source } => {
                    let script = spelling
                        .strip_prefix('[')
                        .and_then(|text| text.strip_suffix(']'))
                        .unwrap_or(spelling);
                    self.walk_source(script, source.span.start() + 1, state, &context)
                }
                _ => SourceOutcomes::normal(state),
            };
            string_inputs.observe(part, &next, state);
            let component = template_text_component(part, &next, context.config);
            let native_component =
                template_native_component(part, &next, native.as_ref(), &state.source_variables);
            if let Some(index) = &mut index {
                index.observe(part, &next, &state.source_variables);
            }
            if native_complete {
                native_value = match (native_value, native_component) {
                    (None, Some(component)) => Some(component),
                    (Some(value), Some(component)) => value.concatenated(&component),
                    _ => None,
                };
                native_complete = native_value.is_some();
            }
            value = value.zip(component).map(|(mut value, component)| {
                value.push_str(&component);
                value
            });
            outcomes.join(&next);
        }
        outcomes.normal_name_value = outcomes.normal.as_ref().and_then(|normal| {
            let mut value = if parts.is_empty() {
                super::original_name_value::capture_word(word, normal, context.config)
            } else {
                native_value
            }?;
            if let Some(index) = index.and_then(EvaluatedVariableIndex::finish) {
                value = value.with_evaluated_variable_index(
                    index.0,
                    index.1,
                    index.2,
                    &normal.source_variables,
                )?;
            }
            value
                .is_current(&normal.source_variables)
                .then(|| Arc::new(value))
        });
        outcomes.normal_representation = string_inputs.finish(&outcomes, native.is_some());
        outcomes.normal_rhs_read = None;
        outcomes.normal_value = outcomes.normal.as_ref().and(value).map(|text| {
            Arc::new(super::native_result::EvaluatedSourceValue {
                text,
                representation: tcl_syntax::value::ValueRepresentation::Unknown,
                numeric: None,
            })
        });
        if static_text_complete
            && outcomes.normal_name_value.is_some()
            && outcomes.abrupt.is_empty()
        {
            outcomes.retain_complete_normal_evaluation();
        }
        outcomes.publish(state);
        outcomes
    }
}

fn template_text_component(
    part: &WordPart,
    outcomes: &SourceOutcomes,
    config: tcl_lexer::LexerConfig,
) -> Option<String> {
    match part {
        WordPart::Text { text, .. } => {
            let bytes = tcl_syntax::backslash::decode_bytes_in(text.as_bytes(), config.escapes);
            std::str::from_utf8(&bytes).ok().map(str::to_owned)
        }
        WordPart::Variable { .. } | WordPart::CommandSubstitution { .. } => outcomes
            .normal_value
            .as_ref()
            .map(|value| value.text.clone()),
        WordPart::Opaque { .. } => None,
    }
}

fn template_native_component(
    part: &WordPart,
    outcomes: &SourceOutcomes,
    native: Option<&tcl_lexer::NativeWord>,
    context: &crate::var_resolve::ResolveContext,
) -> Option<super::original_name_value::OriginalProducedNameValue> {
    match part {
        WordPart::Text { source, .. } => {
            let policy = context
                .execution_name_policy
                .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe);
            native.zip(policy).and_then(|(native, policy)| {
                let fragment = crate::signature_scan::scope::SignatureSourceNameValue::from_original_text_fragment(native, source.span, policy)?;
                super::original_name_value::OriginalProducedNameValue::from_source_input(
                    &crate::signature_scan::scope::SignatureSourceNameInput::OriginalValue(fragment),
                    context,
                )
            })
        }
        WordPart::Variable { .. } | WordPart::CommandSubstitution { .. } => {
            outcomes.normal_name_value.as_deref().cloned()
        }
        WordPart::Opaque { .. } => None,
    }
}

/// Collect values while the existing evaluator visits the corresponding
/// original components once. Index text may omit the literal root wrappers;
/// substituted components must match the arena's exact source token extent.
struct EvaluatedVariableIndex {
    word: tcl_lexer::NativeWord,
    arena: tcl_lexer::ExecutablePartArena,
    policy: tcl_syntax::naming::NamePolicyProtocol,
    next: usize,
    value: Option<super::original_name_value::OriginalProducedNameValue>,
    closed: bool,
}

impl EvaluatedVariableIndex {
    fn new(
        word: &tcl_lexer::NativeWord,
        context: &crate::var_resolve::ResolveContext,
    ) -> Option<Self> {
        let policy = context.execution_name_policy?.native_recipe()?;
        let tcl_syntax::naming::NativeNameProtocol::C(version) = policy.recipe() else {
            return None;
        };
        let tcl_syntax::native_variable_words::NativeVariableWordOperand::CompoundArray {
            index,
            ..
        } = tcl_syntax::native_variable_words::native_variable_word(
            word,
            version,
            policy.string_protocol(),
        )
        .ok()?
        else {
            return None;
        };
        Some(Self {
            word: word.clone(),
            arena: index,
            policy,
            next: 0,
            value: None,
            closed: true,
        })
    }

    fn observe(
        &mut self,
        part: &WordPart,
        outcomes: &SourceOutcomes,
        context: &crate::var_resolve::ResolveContext,
    ) {
        if !self.closed {
            return;
        }
        let source = match part {
            WordPart::Text { source, .. }
            | WordPart::Variable { source, .. }
            | WordPart::CommandSubstitution { source, .. }
            | WordPart::Opaque { source, .. } => source,
        };
        if source.provenance != tcl_source::words::Provenance::Source {
            self.closed = false;
            return;
        }
        while let Some(component) = self.arena.list(self.arena.root()).get(self.next) {
            let Some(span) = self.arena.source_span(component) else {
                self.closed = false;
                return;
            };
            if span.start() >= source.span.end() {
                break;
            }
            if span.end() <= source.span.start() {
                self.closed = false;
                return;
            }
            let value = match (&component.part, part) {
                (tcl_lexer::ExecutablePart::Text(_), WordPart::Text { .. })
                    if source.span.start() <= span.start() && span.end() <= source.span.end() => {
                    crate::signature_scan::scope::SignatureSourceNameValue::from_original_executable_text_fragment(
                        &self.arena, self.word.image(), self.word.config(), component.span, self.policy,
                    ).and_then(|value| super::original_name_value::OriginalProducedNameValue::from_source_input(
                        &crate::signature_scan::scope::SignatureSourceNameInput::OriginalValue(value), context,
                    ))
                }
                (tcl_lexer::ExecutablePart::Variable { .. }, WordPart::Variable { .. })
                | (tcl_lexer::ExecutablePart::Command { .. }, WordPart::CommandSubstitution { .. })
                    if span == source.span => outcomes.normal_name_value.as_deref().cloned(),
                _ => None,
            };
            self.value = match (self.value.take(), value) {
                (None, Some(value)) => Some(value),
                (Some(previous), Some(value)) => previous.concatenated(&value),
                _ => None,
            };
            if self.value.is_none() {
                self.closed = false;
                return;
            }
            self.next += 1;
        }
    }

    fn finish(
        self,
    ) -> Option<(
        tcl_lexer::NativeWord,
        tcl_lexer::ExecutablePartArena,
        super::original_name_value::OriginalProducedNameValue,
    )> {
        (self.closed && self.next == self.arena.list(self.arena.root()).len()).then_some(())?;
        Some((self.word, self.arena, self.value?))
    }
}
