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

//! Conditional Logical lambda source, independent of body entry or Native frames.

use crate::registry_invocation::source_structure::OriginalRegistryWords;
use std::sync::Arc;
use tcl_lexer::{NativeWord, SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_names::namespace::SignatureNamespaceScope;

/// The actual selected source call, unchanged list roster and body ancestry.
/// Namespace, formals and argument topology retain separate source purposes;
/// none establishes an entered lambda, cell, implementation or Normal result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalLogicalLambdaBody {
    input: ResolvedAnalysisInput,
    words: Arc<OriginalRegistryWords>,
    producer: Vec<NativeWord>,
    lambda: NativeWord,
    body: Arc<crate::registry_invocation::OriginalSourceScriptBody>,
    content: Span,
    namespace: SignatureNamespaceScope,
    fields: Vec<crate::signature_scan::name_value::LogicalSourceListNameInput>,
    formals: Option<Arc<crate::signature_scan::formal_parameters::LogicalSourceFormalParameters>>,
}

impl OriginalLogicalLambdaBody {
    pub fn capture(
        input: &ResolvedAnalysisInput,
        words: OriginalRegistryWords,
        producer: &[NativeWord],
        purpose: crate::signature_scan::original_name::OriginalSourceNamePurpose,
    ) -> Option<Self> {
        let context = input.context_registry();
        let image = producer.first()?.image();
        if !input.has_logical_source_name_context()
            || producer
                .iter()
                .any(|word| word.image() != image || word.config() != input.lexer_config())
            || !words.matches_source(image, input.lexer_config())
            || !words.matches_registry(context.commands().facts())
            || words.context() != Some(context.context())
            || words.origins().len() != producer.len()
            || words.origins().iter().enumerate().any(|(ordinal, origin)| {
                *origin != crate::registry_invocation::InvocationWordOrigin::Written(ordinal)
            })
        {
            return None;
        }
        let crate::registry_invocation::source_structure::OriginalRegistrySource::SourceTransitions(
            advice,
        ) = words.source()
        else {
            return None;
        };
        if advice.logical_source_input() != Some(input) || advice.original_words() != producer {
            return None;
        }
        let selected = words.with_source_schema(&context, |schema| {
            (schema.semantics.analyser_hook == Some(tcl_registry::hooks::AnalyserHookId::Apply))
                .then(|| schema.authored_source_lambda_call())
                .flatten()
        })??;
        let lambda = words
            .original_argument_word(selected.lambda_argument)?
            .clone();
        let body = words.original_lambda_body_geometry(&context)?;
        if body.original_container() != &lambda {
            return None;
        }
        let fields = purpose.logical_list_inputs(
            &lambda,
            tcl_syntax::word_rules::WordValueRules::from_config(&input.lexer_config()),
        )?;
        let namespace = crate::signature_scan::scope::namespace_from_logical_lambda_list(&fields)?;
        let formals = crate::signature_scan::formal_parameters::LogicalSourceFormalParameters::from_lambda_fields(
            &fields, crate::command_binding::source_input_dialect(input),
        ).map(Arc::new);
        Some(Self {
            input: input.clone(),
            words: Arc::new(words),
            producer: producer.to_vec(),
            lambda,
            content: body.content_span(),
            body: Arc::new(body),
            namespace,
            fields,
            formals,
        })
    }

    pub(crate) fn current_advice(
        &self,
        input: &ResolvedAnalysisInput,
    ) -> Option<&crate::command_binding::OriginalSourceCommandTransitionAdvice> {
        if self.input != *input
            || !input.has_logical_source_name_context()
            || self.lambda.config() != input.lexer_config()
            || self.producer.is_empty()
            || self.producer.iter().any(|word| {
                word.image() != self.lambda.image() || word.config() != input.lexer_config()
            })
        {
            return None;
        }
        let context = input.context_registry();
        if !self
            .source_words()
            .matches_source(self.lambda.image(), input.lexer_config())
            || !self.words.matches_registry(context.commands().facts())
            || self.words.context() != Some(context.context())
        {
            return None;
        }
        let crate::registry_invocation::source_structure::OriginalRegistrySource::SourceTransitions(
            advice,
        ) = self.words.source()
        else {
            return None;
        };
        if advice.logical_source_input() != Some(input) || advice.original_words() != self.producer
        {
            return None;
        }
        let body = self.words.original_lambda_body_geometry(&context)?;
        if body != *self.body
            || body.original_container() != &self.lambda
            || body.content_span() != self.content
            || crate::signature_scan::scope::namespace_from_logical_lambda_list(&self.fields)
                .as_ref()
                != Some(&self.namespace)
        {
            return None;
        }
        Some(advice)
    }

    #[must_use]
    pub fn matches_source(&self, image: &SourceImage, input: &ResolvedAnalysisInput) -> bool {
        self.lambda.image() == image && self.current_advice(input).is_some()
    }

    pub fn frame_source(
        &self,
        input: &ResolvedAnalysisInput,
    ) -> Option<(
        Arc<tcl_names::origin::SourceOriginId>,
        u32,
        Span,
        SignatureNamespaceScope,
    )> {
        let advice = self.current_advice(input)?;
        let context = input.context_registry();
        let call = self.words.with_source_schema(
            &context,
            crate::registry_invocation::source_schema_queries::lambda_call,
        )??;
        let formals = self.formals.as_deref()?;
        if call.count.indeterminate {
            return None;
        }
        crate::signature_scan::formal_count::logical_formal_argument_bindings(
            formals.parameter_field().value(),
            formals.parameters(),
            usize::from(call.count.minimum),
        )?;
        Some((
            Arc::clone(&advice.site().source),
            advice.site().offset,
            self.content,
            self.namespace.clone(),
        ))
    }

    pub(crate) fn formal_name_field(
        self: &Arc<Self>,
        input: &ResolvedAnalysisInput,
        parameter: usize,
    ) -> Option<crate::signature_scan::name_value::OriginalLogicalListField> {
        crate::signature_scan::name_value::OriginalLogicalListField::from_lambda_formal(
            Arc::clone(self),
            input,
            parameter,
        )
    }

    pub(crate) fn original_formal_name_field(
        &self,
        input: &ResolvedAnalysisInput,
        parameter: usize,
    ) -> Option<tcl_syntax::word_rules::OriginalSourceListElement> {
        self.frame_source(input)?;
        let formals = self.formal_parameters()?;
        super::super::logical_definition::local_formals_are_unique(
            formals.parameters(),
            self.name_policy(),
        )
        .then_some(())?;
        let expected = formals.parameters().get(parameter)?;
        let specifiers = formals.parameter_field().elements()?;
        let fields = specifiers.get(parameter)?.elements()?;
        let field = fields.first()?;
        let span = field.source_span()?;
        if fields.len() != 1 + usize::from(expected.default.is_some())
            || field.value() != expected.name
            || fields
                .get(1)
                .map(tcl_syntax::word_rules::OriginalSourceListElement::value)
                != expected.default.as_deref()
            || field.original_word() != self.lambda()
            || self.lambda.image().bytes().get(span.as_range())? != expected.name.as_bytes()
            || formals.name_sources().get(parameter)?.source_span() != Some(span)
            || expected.name.as_bytes().contains(&0)
        {
            return None;
        }
        Some(field.clone())
    }

    pub(crate) fn name_policy(&self) -> tcl_syntax::naming::NamePolicyProtocol {
        self.fields[0].policy()
    }

    pub(crate) fn original_words(&self) -> &[NativeWord] {
        &self.producer
    }

    #[must_use]
    pub fn lambda(&self) -> &NativeWord {
        &self.lambda
    }
    #[must_use]
    pub fn body(&self) -> &Arc<crate::registry_invocation::OriginalSourceScriptBody> {
        &self.body
    }
    #[must_use]
    pub fn namespace(&self) -> &SignatureNamespaceScope {
        &self.namespace
    }
    pub(crate) fn source_words(&self) -> &OriginalRegistryWords {
        &self.words
    }
    #[must_use]
    pub fn formal_parameters(
        &self,
    ) -> Option<&crate::signature_scan::formal_parameters::LogicalSourceFormalParameters> {
        self.formals.as_deref()
    }
    #[must_use]
    pub fn namespace_field(
        &self,
    ) -> Option<&crate::signature_scan::name_value::LogicalSourceListNameInput> {
        self.fields.get(2)
    }
}
