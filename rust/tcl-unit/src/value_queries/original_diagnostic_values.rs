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

//! Original Logical source contents for advisory consumers. Construction joins
//! the immutable Module, function and actual semantic-projection inputs; each
//! query additionally joins its original point and read versions. Text obtained
//! here supplies no Native result, representation, frame, Normal or erasure proof.

use tcl_lexer::{LexerConfig, Span};
use tcl_registry::RegistrySnapshot;
use tcl_registry::facts::FactView;

use super::{ProvenReadFacts, StatementId, SubstitutionHost};
use crate::compilation_unit::FunctionUnit;
use tcl_analysis::sccp::DiagnosticValueFacts;
use tcl_binding::command_binding::ModuleInvocationSource;
use tcl_binding::command_binding::cfg::BlockId;
use tcl_binding::command_binding::ir::{CommandTokens, Module, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::InvocationMetadataContext;
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_binding::word_subst::LiftedCall;

/// Borrowed original Logical value contents, separate from executable facts.
/// The only public value projection is checked UTF-8 text for source advice.
pub struct OriginalDiagnosticValues<'a> {
    module: &'a Module,
    function: &'a FunctionUnit,
    registry: RegistrySnapshot,
    facts: DiagnosticValueFacts<'a>,
}

impl<'a> OriginalDiagnosticValues<'a> {
    /// Retain the real supplied producer. Missing or changed construction
    /// inputs refuse even if a cached diagnostic projection is populated.
    #[must_use]
    pub fn for_module_function(
        module: &'a Module,
        function: &'a FunctionUnit,
        registry: FactView<'_>,
    ) -> Option<Self> {
        module
            .facts
            .retained_source_bindings
            .as_deref()?
            .matches_module(module, registry)
            .then_some(())?;
        let metadata = function.invocation_metadata_context_for_module(registry, module)?;
        (module.original_invocation_source_purpose(registry, metadata)?
            == tcl_binding::native::OriginalInvocationSourcePurpose::Logical)
            .then_some(())?;
        function.has_original_semantic_value_owner().then_some(())?;
        let input = metadata.source_analysis_input()?;
        function
            .semantic_value_projection
            .matches_source_input(registry, input)
            .then_some(())?;
        let facts = DiagnosticValueFacts::from_semantic(function.semantic_values()?);
        Some(Self {
            module,
            function,
            registry: registry.snapshot(),
            facts,
        })
    }

    /// Whether `block` is executable under these facts.
    #[must_use]
    pub fn reaches(&self, block: BlockId) -> bool {
        self.facts.executable_blocks().contains(&block)
    }

    fn point_tokens(&self, host: SubstitutionHost) -> Option<&'a CommandTokens> {
        let (block, index) = match host {
            SubstitutionHost::Statement(id) => (id.block, id.index),
            SubstitutionHost::Terminator(block) => (block, usize::MAX),
        };
        self.reaches(block).then_some(())?;
        if index != usize::MAX {
            let statement = self
                .function
                .cfg
                .blocks
                .get(&block)?
                .statements
                .get(index)?;
            let at = self
                .function
                .ssa
                .blocks
                .get(&block)?
                .statements
                .get(index)?;
            (statement == &at.statement).then_some(())?;
        }
        let tokens = self.function.cfg.source_tokens_at(block, index)?;
        self.point_metadata(tokens)?;
        Some(tokens)
    }

    fn point_metadata<'t>(
        &self,
        tokens: &'t CommandTokens,
    ) -> Option<InvocationMetadataContext<'t>> {
        let metadata = tokens
            .source_binding()?
            .original_invocation_metadata_for_module(
                tokens,
                self.module,
                self.registry.registry().facts(),
            )?;
        (tokens
            .source_binding()?
            .original_invocation_source_purpose(
                tokens,
                metadata,
                self.registry.registry().facts(),
            )?
            == tcl_binding::native::OriginalInvocationSourcePurpose::Logical)
            .then_some(())?;
        let config = metadata.source_analysis_input()?.lexer_config();
        (config.nested().normalized() == self.function.source_lexer_config().nested().normalized())
            .then_some(metadata)
    }

    fn original_calls(&self, tokens: &CommandTokens) -> Option<Vec<LiftedCall>> {
        let metadata = self.point_metadata(tokens)?;
        tcl_binding::word_subst::checked_original_lifted_calls_with_metadata_context(
            tokens,
            metadata.source_analysis_input()?.lexer_config(),
            self.registry.registry().facts(),
            metadata,
        )
    }

    fn point_config(&self, tokens: &CommandTokens) -> Option<LexerConfig> {
        Some(
            self.point_metadata(tokens)?
                .source_analysis_input()?
                .lexer_config(),
        )
    }

    /// Locate a whole original call word or its representative token. The
    /// reached-block set belongs to advisory contents, independently of SCCP's
    /// executable replacement projection.
    #[must_use]
    pub fn word_at(&self, span: Span) -> Option<(StatementId, usize)> {
        self.function.cfg.blocks.iter().find_map(|(&block, data)| {
            data.statements
                .iter()
                .enumerate()
                .find_map(|(index, statement)| {
                    if !matches!(statement, Statement::Call { .. }) {
                        return None;
                    }
                    let id = StatementId { block, index };
                    let tokens = self.point_tokens(SubstitutionHost::Statement(id))?;
                    let word = tokens
                        .words()
                        .iter()
                        .enumerate()
                        .find_map(|(word, original)| {
                            (self.function.abs_span(original.source().span) == span
                                || tokens
                                    .argv
                                    .get(word)
                                    .is_some_and(|&token| self.function.abs_span(token) == span))
                            .then_some(word)
                        })?;
                    Some((id, word))
                })
        })
    }

    /// Checked advisory contents at this original statement's read version.
    /// Earlier substitutions that may write a read keep the value unavailable.
    #[must_use]
    pub fn word_contents(&self, statement: StatementId, word: usize) -> Option<String> {
        let tokens = self.point_tokens(SubstitutionHost::Statement(statement))?;
        // The value is read while constructing the written argv. A dynamic
        // option can leave the subsequent handler's expression roles unknown
        // without changing this original argument's lexical substitutions.
        let calls = tcl_binding::word_subst::checked_original_argument_lifted_calls(
            tokens,
            self.registry.registry().facts(),
            self.point_metadata(tokens)?,
        )?;
        let (value, _) = super::proven_word_value_with_facts(
            self.function,
            statement,
            word,
            self.point_config(tokens)?,
            ProvenReadFacts::diagnostic(self.facts),
            Some((tokens, &calls)),
        )?;
        value.as_str().ok().map(str::to_owned)
    }

    /// Settled template advice from this authenticated Logical value producer.
    /// Every record still needs its reached original statement/vector. The
    /// consumer must separately join the effective operand and selected schema;
    /// these contents never alter execution-SCCP, Native stores or completion.
    #[must_use]
    pub fn template_plans(&self) -> Vec<&'a tcl_analysis::sccp::TemplatePlanRecord> {
        self.facts
            .template_plans()
            .iter()
            .filter(|record| self.word_at(self.function.abs_span(record.span)).is_some())
            .collect()
    }

    /// The retained calls substituted at `host`.
    #[must_use]
    pub fn substitution_calls(&self, host: SubstitutionHost) -> Option<Vec<LiftedCall>> {
        self.original_calls(self.point_tokens(host)?)
    }

    /// The proven contents of a substituted word.
    #[must_use]
    pub fn substituted_word_contents(
        &self,
        host: SubstitutionHost,
        calls: &[LiftedCall],
        address: (usize, usize),
    ) -> Option<String> {
        let parent = self.point_tokens(host)?;
        // Equal child spelling or offsets do not authenticate the inventory.
        (self.original_calls(parent)?.as_slice() == calls).then_some(())?;
        let child = calls.get(address.0)?.words.as_ref()?;
        let (value, _) = super::proven_substituted_word_value_with_facts(
            self.function,
            host,
            calls,
            address,
            self.point_config(child)?,
            ProvenReadFacts::diagnostic(self.facts),
        )?;
        value.as_str().ok().map(str::to_owned)
    }

    /// The original tokens of the `return` closing `block`.
    #[must_use]
    pub fn return_tokens(&self, block: BlockId) -> Option<CommandTokens> {
        matches!(
            self.function.cfg.blocks.get(&block)?.terminator,
            Some(tcl_binding::command_binding::cfg::Terminator::Return { .. })
        )
        .then_some(())?;
        Some(
            self.point_tokens(SubstitutionHost::Terminator(block))?
                .clone(),
        )
    }

    /// The proven contents of a `return` word.
    #[must_use]
    pub fn return_word_contents(
        &self,
        block: BlockId,
        tokens: &CommandTokens,
        word: usize,
    ) -> Option<String> {
        (self.return_tokens(block)?.eq(tokens)).then_some(())?;
        self.original_calls(tokens)?.is_empty().then_some(())?;
        let (value, _) = super::proven_return_word_value_with_facts(
            self.function,
            block,
            tokens,
            word,
            self.point_config(tokens)?,
            ProvenReadFacts::diagnostic(self.facts),
        )?;
        value.as_str().ok().map(str::to_owned)
    }
}
