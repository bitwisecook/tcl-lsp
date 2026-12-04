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

//! Namespace syntax of a genuine original immediate body, without body entry.

use super::SourceInvocationBinding;
use crate::command_binding::ir::CommandTokens;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::{ExecutedScriptWords, SourceOriginLexical};
use crate::registry_invocation::{
    EffectiveInvocationWord, InvocationMetadataContext, InvocationWordOrigin,
    effective_invocation_word, original_structured_invocation_with_metadata_context,
};
use tcl_lexer::{LexerConfig, Span};
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::origin::ExecutedScriptSource;
use tcl_registry::facts::FactView;
use tcl_registry::{ArgRole, BodyInterpreter, BodyKind, ScriptTiming};

impl SourceInvocationBinding {
    /// Retain a static whole original operand at its genuine parent allocation
    /// and written ordinal. This lexical projection creates no namespace,
    /// reached body, native parser entry or successful argument evaluation.
    #[must_use]
    pub fn original_body_source_for_word(
        &self,
        parent: &CommandTokens,
        span: Span,
        config: LexerConfig,
    ) -> Option<ExecutedScriptSource> {
        if self.original_lexer_config_for_tokens(parent)? != config {
            return None;
        }
        let site = self.invocation_site().or_else(|| {
            self.original_inline_control_compilation(parent).map(
                super::compiled_invocation::SourceNativeStructuredPreparation::compilation_site,
            )
        })?;
        let original = site
            .source
            .original_lexical_command(parent.words(), site.offset, config)?;
        let mut selected = None;
        for (index, (word, native)) in parent
            .words()
            .iter()
            .zip(original.native_words())
            .enumerate()
            .skip(1)
        {
            // Braced literal IR retains the lexer's inner-end span. The
            // original NativeWord owns the whole written extent, including its
            // closer; only the shared extent owner may reconcile those views.
            if word.source().span != span
                || native.span()
                    != tcl_lexer::word_span_at(site.source.source_image().bytes(), span)
            {
                continue;
            }
            let EffectiveInvocationWord::Literal(value) = effective_invocation_word(
                word,
                config.escapes,
                tcl_syntax::word_rules::WordValueRules::from_config(&config),
            ) else {
                return None;
            };
            let source =
                ExecutedScriptSource::from_word(site.clone(), index - 1, word, &value, config);
            if selected
                .as_ref()
                .is_some_and(|previous| previous != &source)
            {
                return None;
            }
            selected = Some(source);
        }
        selected
    }

    /// A known Logical current/root body recipe retains only source coordinates.
    /// Relative caller levels cannot borrow the declaration namespace.
    pub(crate) fn original_logical_frame_body_namespace(
        &self,
        registry: FactView<'_>,
        input: &tcl_model::input::ResolvedAnalysisInput,
        parent: &CommandTokens,
    ) -> Option<SourceNamespaceKey> {
        let metadata = self.original_invocation_metadata_for_input(parent, input, registry)?;
        if self.original_source_advice_purpose(parent, metadata, registry)?
            != super::OriginalInvocationSourcePurpose::Logical
        {
            return None;
        }
        let advice = self.original_logical_declaration_layout_advice(parent)?;
        if !advice.closed_logical_source_lookup() {
            return None;
        }
        let selected =
            crate::registry_invocation::original_logical_frame_invocation_with_metadata_context(
                registry, metadata, parent,
            )?;
        let tcl_registry::frame_effect::FrameArgumentResolution::Valid { level, .. } =
            selected.arguments()?
        else {
            return None;
        };
        match selected.layout()? {
            tcl_registry::FrameArgLayout::ScriptInCurrentFrame => Some(advice.namespace().clone()),
            tcl_registry::FrameArgLayout::ScriptInSelectedFrame if level.is_current_frame() => {
                Some(advice.namespace().clone())
            }
            tcl_registry::FrameArgLayout::ScriptInSelectedFrame if level.is_global_frame() => {
                advice.snapshot.state.source_root_namespace_key()
            }
            _ => None,
        }
    }

    /// Inherit namespace syntax only for an independently selected immediate
    /// Plain body in the Current interpreter. Exact source, full supplied
    /// metadata and the retained namespace incarnation remain prerequisites.
    /// This issues no reached lookup, entered frame, Normal completion,
    /// Native body preparation or inline compiler admission.
    #[must_use]
    pub fn original_body_namespace_context(
        &self,
        registry: FactView<'_>,
        request: InvocationMetadataContext<'_>,
        parent: &CommandTokens,
        source: &ExecutedScriptSource,
    ) -> Option<SourceNamespaceKey> {
        let input = request.source_analysis_input()?;
        let advice = self.declaration_operand_layout_advice(parent)?;
        let metadata = advice
            .original_declaration_metadata_context(registry, parent)
            .ok()??;
        if metadata.source_analysis_input() != Some(input) || !request.matches_registry(registry) {
            return None;
        }
        let namespace = advice.namespace();
        if let Some(native) = namespace.native_context() {
            if !advice.closed_lookup() || advice.has_opaque_handler_alternatives() {
                return None;
            }
            let entry = advice.snapshot.state.baseline.native_entry.as_deref()?;
            if entry.retained_namespace_context(native.token).ok().as_ref() != Some(native) {
                return None;
            }
        } else if input.has_logical_source_name_context() {
            if !advice.closed_logical_source_lookup() {
                return None;
            }
        } else if advice.snapshot.state.baseline.native_entry.is_some()
            || !advice.closed_lookup()
            || advice.has_opaque_handler_alternatives()
        {
            // Authored simulation (no native entry, no Logical name context)
            // retains the parent's own closed authored namespace: a plain,
            // same-invocation body of the current interpreter runs where its
            // parent runs. The walk enters every body that may run, so this
            // is reached for an arm it proves never runs; that body then
            // lowers with its commands bound `NotEntered` instead of as one
            // opaque barrier.
            return None;
        }
        let invocation =
            original_structured_invocation_with_metadata_context(registry, metadata, parent)?;
        let config = self.original_lexer_config_for_tokens(parent)?;
        let roles = invocation.written_argument_roles();
        let mut selected_body = false;
        for (index, origin) in invocation.effective.origins.iter().enumerate().skip(1) {
            let InvocationWordOrigin::Written(written) = origin else {
                continue;
            };
            let argument = index - 1;
            let written_argument = written.checked_sub(1)?;
            if !roles.contains(&(written_argument, ArgRole::Body)) {
                continue;
            }
            let word = parent.words().get(*written)?;
            let expected =
                self.original_body_source_for_word(parent, word.source().span, config)?;
            if &expected != source {
                continue;
            }
            let immediate =
                invocation.with_metadata_schema(registry, metadata, advice.realm(), |schema| {
                    Some(
                        schema.semantics.body_kind == BodyKind::Plain
                            && schema.semantics.body_interpreter == BodyInterpreter::Current
                            && schema.authored_source_script_timing_at(argument)
                                == Some(ScriptTiming::SameInvocation),
                    )
                })?;
            if !immediate {
                return None;
            }
            selected_body = true;
        }
        selected_body.then(|| namespace.clone())
    }
}

/// Namespace syntax from the actual source scope and selected original body.
/// Relative caller frames cannot borrow the declared procedure's namespace.
#[must_use]
pub fn original_logical_frame_body_namespace_for_module(
    module: &crate::command_binding::ir::Module,
    registry: FactView<'_>,
    parent: &CommandTokens,
    body: &crate::registry_invocation::OriginalSourceScriptBody,
) -> Option<SourceNamespaceKey> {
    let input = module.source_metadata_input.as_ref()?;
    let words =
        crate::registry_invocation::source_structure::original_logical_registry_words_for_module(
            module, registry, parent,
        )?;
    if body.source_words() != &words {
        return None;
    }
    let binding = parent.source_binding()?;
    if binding.has_original_source_layout_owner() {
        return binding.original_logical_frame_body_namespace(registry, input, parent);
    }
    let crate::registry_invocation::source_structure::OriginalRegistrySource::SourceTransitions(
        advice,
    ) = words.source()
    else {
        return None;
    };
    let scope = advice.logical_source_scope()?;
    if !scope.matches_input(input)
        || !scope.owns_words(advice.original_words())
        || !body.matches_source(&module.source, input.lexer_config())
        || !body.matches_context(input.borrowed_context_registry())
    {
        return None;
    }
    let (layout, arguments) =
        words.with_source_schema(input.borrowed_context_registry(), |schema| {
            Some((
                schema.semantics.frame_effect?.layout,
                schema.authored_logical_source_frame_argument_layout()?,
            ))
        })??;
    let tcl_registry::frame_effect::FrameArgumentResolution::Valid { level, .. } = arguments else {
        return None;
    };
    let body = std::sync::Arc::new(body.clone());
    let selected = match layout {
        tcl_registry::FrameArgLayout::ScriptInCurrentFrame => scope.with_body(body)?,
        tcl_registry::FrameArgLayout::ScriptInSelectedFrame if level.is_current_frame() => {
            scope.with_body(body)?
        }
        tcl_registry::FrameArgLayout::ScriptInSelectedFrame if level.is_global_frame() => {
            scope.with_global_body(body)?
        }
        _ => return None,
    };
    SourceNamespaceKey::authored_path(selected.namespace_recipe())
}
