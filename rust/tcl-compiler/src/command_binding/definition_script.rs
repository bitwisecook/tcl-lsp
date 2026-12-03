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

//! Original definition-script coordinates supply no callable or entered frame.

use super::ir::{CommandTokens, Module, ProcedureId};
use crate::command_binding::SourceAnalysisEntry;
use crate::command_binding::ir_facts::ModuleBinding;
use tcl_lexer::{LexerConfig, NativeWord, SourceImage, Span};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::RegistrySemanticKey;
use tcl_registry::facts::FactView;

pub(crate) struct DefinitionScriptLayout {
    pub body: usize,
    pub name: usize,
    pub per_object: bool,
    pub offset: u32,
    pub grammar: &'static tcl_registry::definer::DefinitionBodyGrammar,
    pub descriptor: tcl_registry::CanonicalCommandDescriptorKey<'static>,
}

/// Selected source structure from the actual definition-script allocator.
#[derive(Debug, Clone)]
pub struct OriginalDefinitionScriptSource {
    id: ProcedureId,
    image: SourceImage,
    input: ResolvedAnalysisInput,
    entry: SourceAnalysisEntry,
    registry: RegistrySemanticKey,
    config: LexerConfig,
    tokens: CommandTokens,
    words: Vec<NativeWord>,
    body: usize,
    name: usize,
    per_object: bool,
    content: Span,
    declaration: Span,
    grammar: &'static tcl_registry::definer::DefinitionBodyGrammar,
    descriptor: tcl_registry::CanonicalCommandDescriptorKey<'static>,
}

impl PartialEq for OriginalDefinitionScriptSource {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.image == other.image
            && self.input == other.input
            && self.entry == other.entry
            && self.registry == other.registry
            && self.config == other.config
            && self.tokens == other.tokens
            && self.words == other.words
            && self.body == other.body
            && self.name == other.name
            && self.per_object == other.per_object
            && self.content == other.content
            && self.declaration == other.declaration
            && std::ptr::eq(self.grammar, other.grammar)
            && self.descriptor == other.descriptor
    }
}

impl OriginalDefinitionScriptSource {
    fn capture(
        module: &Module,
        id: ProcedureId,
        tokens: &CommandTokens,
        layout: &DefinitionScriptLayout,
        registry: FactView<'_>,
    ) -> Option<Self> {
        let DefinitionScriptLayout {
            body,
            name,
            per_object,
            offset,
            grammar,
            descriptor,
        } = *layout;
        let input = module.source_metadata_input.as_ref()?;
        if !input.has_logical_source_name_context()
            || module.source_entry().native_entry.is_some()
            || module.source_entry().unknown_entry
            || !module.procedure_ids.owns(id)
            || name >= tokens.words().len()
            || !tokens.original_words_match_argv_text()
            || tokens.synthetic.is_some()
            || module.registry_snapshot.as_ref()?.semantic_key()
                != registry.snapshot().semantic_key()
            || input
                .borrowed_context_registry()
                .commands()
                .facts()
                .snapshot()
                .semantic_key()
                != registry.snapshot().semantic_key()
        {
            return None;
        }
        let config = tokens.native_lexer_config(module.native_lexer_config());
        if config.nested() != input.lexer_config().nested() {
            return None;
        }
        let first = tokens
            .words()
            .first()?
            .original_written_span(module.source.bytes())?;
        let last = tokens
            .words()
            .last()?
            .original_written_span(module.source.bytes())?;
        let declaration = Span::new(first.start(), last.end());
        let plan = tcl_lexer::native_script_words_in_with_purpose(
            module.source.clone(),
            declaration,
            config,
            tcl_lexer::SourceSegmentationPurpose::NestedScript,
        )
        .ok()?;
        if plan.fatal_tail.is_some() {
            return None;
        }
        let [command] = plan.commands.as_slice() else {
            return None;
        };
        if command.words.len() != tokens.words().len()
            || command.words.iter().any(|word| word.group().expand)
            || !command
                .words
                .iter()
                .zip(tokens.words())
                .all(|(original, represented)| {
                    represented.original_written_span(module.source.bytes())
                        == Some(original.word_span())
                })
        {
            return None;
        }
        let content = crate::registry_invocation::original_written_script_body_span(
            command.words.get(body)?,
        )?;
        if content.start() != offset {
            return None;
        }
        Some(Self {
            id,
            image: module.source.clone(),
            input: input.clone(),
            entry: module.source_entry().clone(),
            registry: registry.snapshot().semantic_key(),
            config,
            tokens: tokens.clone(),
            words: command.words.clone(),
            body,
            name,
            per_object,
            content,
            declaration,
            grammar,
            descriptor,
        })
    }

    fn matches(&self, module: &Module, id: ProcedureId, registry: FactView<'_>) -> bool {
        self.id == id
            && module.procedure_ids.owns(id)
            && self.image == module.source
            && module.source_metadata_input.as_ref() == Some(&self.input)
            && self.input.has_logical_source_name_context()
            && self.entry == module.facts.source_entry
            && self.registry == registry.snapshot().semantic_key()
            && module
                .registry_snapshot
                .as_ref()
                .is_some_and(|held| held.semantic_key() == self.registry)
            && self.config.nested() == module.native_lexer_config().nested()
            && self.tokens.original_words_match_argv_text()
            && self
                .words
                .iter()
                .all(|word| word.image() == &module.source && word.config() == self.config)
    }

    pub(crate) fn matches_source_input(
        &self,
        image: &SourceImage,
        input: &ResolvedAnalysisInput,
    ) -> bool {
        &self.image == image
            && &self.input == input
            && self.config.nested() == input.lexer_config().nested()
    }

    /// Whole original definer words; selection and execution are separate.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.words
    }
    /// Exact selected original definition-body word.
    #[must_use]
    pub fn body_word(&self) -> &NativeWord {
        &self.words[self.body]
    }
    /// Exact script-content coordinate issued with this definition.
    #[must_use]
    pub const fn content_span(&self) -> Span {
        self.content
    }
    /// Complete original definer command extent.
    #[must_use]
    pub const fn declaration_span(&self) -> Span {
        self.declaration
    }
    /// Actual selected definition family; no provider or object allocation claim.
    #[must_use]
    pub const fn family(&self) -> tcl_registry::definer::DefinerFamily {
        self.grammar.family
    }
}

/// The original definition scripts binding retains on a module.
pub trait ModuleDefinitionScripts {
    /// Reborrow an actually issued current original definition-script coordinate.
    /// This supplies no callable body, namespace publication or physical frame.
    #[must_use]
    fn original_definition_script_source(
        &self,
        id: ProcedureId,
        registry: FactView<'_>,
    ) -> Option<&OriginalDefinitionScriptSource>;
}

/// Lowering's retention of original definition scripts on a module.
pub(crate) trait ModuleDefinitionScriptRetention {
    /// Issue a coordinate for a definition script and retain its source when
    /// the selected words still capture it.
    fn retain_definition_script_source(
        &mut self,
        tokens: &CommandTokens,
        layout: &DefinitionScriptLayout,
        registry: FactView<'_>,
    ) -> ProcedureId;

    /// The one retained definition script whose body and name words are the
    /// class's own; none when no script or more than one matches.
    fn original_class_definition_body_source(
        &self,
        class: &crate::analyser::ClassDef,
        registry: FactView<'_>,
    ) -> Option<OriginalDefinitionScriptSource>;
}

impl ModuleDefinitionScriptRetention for Module {
    fn retain_definition_script_source(
        &mut self,
        tokens: &CommandTokens,
        layout: &DefinitionScriptLayout,
        registry: FactView<'_>,
    ) -> ProcedureId {
        let id = self.procedure_ids.allocate();
        if let Some(source) =
            OriginalDefinitionScriptSource::capture(self, id, tokens, layout, registry)
        {
            self.facts
                .original_definition_scripts
                .insert(id, std::sync::Arc::new(source));
        }
        id
    }

    fn original_class_definition_body_source(
        &self,
        class: &crate::analyser::ClassDef,
        registry: FactView<'_>,
    ) -> Option<OriginalDefinitionScriptSource> {
        let mut selected = self
            .facts
            .original_definition_scripts
            .keys()
            .filter_map(|id| {
                let source = self.original_definition_script_source(*id, registry)?;
                if source.body_word().tokens().first()?.span != class.body_span {
                    return None;
                }
                if source.per_object
                    || source.words.get(source.name)?.tokens().first()?.span != class.name_span
                {
                    return None;
                }
                Some(source)
            });
        let source = selected.next()?;
        selected.next().is_none().then(|| source.clone())
    }
}

impl ModuleDefinitionScripts for Module {
    fn original_definition_script_source(
        &self,
        id: ProcedureId,
        registry: FactView<'_>,
    ) -> Option<&OriginalDefinitionScriptSource> {
        let source = self.facts.original_definition_scripts.get(&id)?;
        source.matches(self, id, registry).then_some(())?;
        let selected = crate::registry_invocation::source_structure::original_logical_registry_words_for_module(
            self, registry, &source.tokens,
        )?;
        let layout =
            crate::registry_invocation::original_source_definition_layout_from_selected_words(
                &selected,
                &source.input,
                &source.tokens,
            )?;
        (layout.name_word == source.name
            && layout.body_word == source.body
            && layout.per_object == source.per_object
            && layout.descriptor == source.descriptor
            && std::ptr::eq(layout.grammar, source.grammar))
        .then_some(source.as_ref())
    }
}
