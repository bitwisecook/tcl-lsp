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

//! Document assistance contracts, independently of Registry implementations.

mod logical_body;
mod logical_lambda;
pub use logical_body::{OriginalDeclaredLogicalBodyContext, OriginalDeclaredSourceBodyFrame};
pub(crate) use logical_lambda::OriginalLogicalLambdaBody;

use super::{SourceAdviceNameInput, SourceInvocationBinding};
use crate::registry_invocation::EffectiveInvocationWord;
use std::sync::Arc;
use tcl_lexer::NativeWord;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_names::command::CommandAllocationSite;
use tcl_registry::model::DeclaredCommand;

/// Explicit source obligations; a document contract is never an implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalDeclaredSourceObligation {
    /// A document or workspace declaration supplies untrusted assistance only.
    DeclarationApplicability,
    /// The explicit Logical source domain supplies no Native naming recipe.
    LogicalSourceApplicability,
    /// Earlier source effects have unresolved runtime table alternatives.
    UnknownEarlierMutation,
    /// The genuine source body/frame recipe does not establish future entry.
    DeferredLogicalBodyApplicability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeclaredSourceSelection {
    site: CommandAllocationSite,
    original: Arc<[NativeWord]>,
    head: SourceAdviceNameInput,
    declaration: Arc<DeclaredCommand>,
    obligations: Vec<OriginalDeclaredSourceObligation>,
    logical_body: Option<Arc<OriginalDeclaredLogicalBodyContext>>,
}
impl DeclaredSourceSelection {
    pub(super) fn authored(
        site: CommandAllocationSite,
        original: &[NativeWord],
        head: SourceAdviceNameInput,
        declaration: Arc<DeclaredCommand>,
        unknown: bool,
    ) -> Option<Self> {
        // naming.source.original-declared-command-word-contract
        // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
        if original.is_empty() || original.iter().any(|word| word.group().expand) {
            return None;
        }
        let mut obligations = vec![OriginalDeclaredSourceObligation::DeclarationApplicability];
        if head.logical_input().is_some() {
            obligations.push(OriginalDeclaredSourceObligation::LogicalSourceApplicability);
        }
        if unknown {
            obligations.push(OriginalDeclaredSourceObligation::UnknownEarlierMutation);
        }
        Some(Self {
            site,
            original: Arc::from(original),
            head,
            declaration,
            obligations,
            logical_body: None,
        })
    }
    pub(super) const fn site(&self) -> &CommandAllocationSite {
        &self.site
    }

    pub(super) fn with_logical_body(
        mut self,
        body: Arc<OriginalDeclaredLogicalBodyContext>,
    ) -> Option<Self> {
        // naming.source.original-declared-command-word-contract
        // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
        self.head.logical_input()?;
        if !body.owns_words(&self.original) {
            return None;
        }
        self.obligations
            .push(OriginalDeclaredSourceObligation::DeferredLogicalBodyApplicability);
        self.logical_body = Some(body);
        Some(self)
    }

    pub(crate) fn original_words(&self) -> &[NativeWord] {
        &self.original
    }
}

/// Sealed source declaration and complete direct-written argv geometry.
/// No builtin traits, target, Native entry, body execution or Normal result
/// follows from this receipt. The retained declaration owns every role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalDeclaredCommandWords {
    selected: DeclaredSourceSelection,
    input: ResolvedAnalysisInput,
    arguments: Vec<EffectiveInvocationWord>,
}
impl OriginalDeclaredCommandWords {
    pub(crate) fn from_selected(
        selected: DeclaredSourceSelection,
        input: &ResolvedAnalysisInput,
    ) -> Option<Self> {
        // naming.source.original-declared-command-word-contract
        // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
        let first = selected.original.first()?;
        let image = first.image();
        let config = input.lexer_config();
        if selected.site.source.source_image() != image
            || selected
                .original
                .iter()
                .any(|word| word.image() != image || word.config() != config)
            || selected.head.original_word() != Some(first)
            || selected.logical_body.as_ref().is_some_and(|body| {
                !body.matches_input(input) || !body.owns_words(&selected.original)
            })
        {
            return None;
        }
        let protocol = selected
            .head
            .native_input()
            .map(|input| input.policy().string_protocol());
        let values = match protocol {
            Some(protocol) => Some(
                tcl_registry::native_compiler_words::NativeCompilerWords::capture(
                    &selected.original,
                    protocol,
                )
                .ok()?,
            ),
            None => None,
        };
        let arguments = selected
            .original
            .iter()
            .enumerate()
            .skip(1)
            .map(|(index, word)| {
                let bytes = match &values {
                    Some(values) => values.literal(index).map(Vec::from),
                    None => tcl_syntax::word_rules::original_static_word_ascii_presentation(word),
                };
                bytes.map_or(EffectiveInvocationWord::Dynamic, |bytes| {
                    EffectiveInvocationWord::ByteLiteral(Arc::from(bytes))
                })
            })
            .collect();
        Some(Self {
            selected,
            input: input.clone(),
            arguments,
        })
    }
    /// Genuine conditional Logical body, source namespace and frame recipe.
    /// This supplies no entered frame or runtime namespace identity.
    #[must_use]
    pub fn logical_body_context(&self) -> Option<&OriginalDeclaredLogicalBodyContext> {
        self.selected.logical_body.as_deref()
    }

    /// Immutable authored contract, including its full typed provenance.
    #[must_use]
    pub fn descriptor(&self) -> &DeclaredCommand {
        &self.selected.declaration
    }
    /// Genuine complete source invocation, including the whole original head.
    #[must_use]
    pub fn original_words(&self) -> &[NativeWord] {
        &self.selected.original
    }
    /// Naming input under its independently selected Native or Logical purpose.
    #[must_use]
    pub const fn original_head(&self) -> &SourceAdviceNameInput {
        &self.selected.head
    }
    /// Exact call occurrence; this is not an entered invocation or allocation.
    #[must_use]
    pub const fn site(&self) -> &CommandAllocationSite {
        &self.selected.site
    }
    /// Complete immutable source interpretation and actual Registry context.
    #[must_use]
    pub const fn resolved_input(&self) -> &ResolvedAnalysisInput {
        &self.input
    }
    /// Original post-head source values, with substitutions explicitly dynamic.
    #[must_use]
    pub fn arguments(&self) -> &[EffectiveInvocationWord] {
        &self.arguments
    }
    /// Exact original word for this direct-written post-head argument ordinal.
    #[must_use]
    pub fn argument_word(&self, argument: usize) -> Option<&NativeWord> {
        self.selected.original.get(argument.checked_add(1)?)
    }
    /// Effective post-head ordinal is the same written post-head ordinal.
    /// Expansion children and inserted alias operands cannot acquire this seal.
    #[must_use]
    pub fn written_argument(&self, argument: usize) -> Option<usize> {
        self.argument_word(argument).map(|_| argument)
    }
    /// Optional-slot roles come solely from the authored declaration owner.
    #[must_use]
    pub fn supplied_argument_roles(&self) -> Option<Vec<(usize, tcl_registry::ArgRole)>> {
        self.descriptor()
            .supplied_argument_roles(self.arguments.len())
    }
    /// Source Body geometry selected by this declaration's own supplied roles.
    /// Declarations without script timing yield Syntax only; requesting
    /// `PotentialEvaluation` cannot borrow builtin or entered-body semantics.
    #[must_use]
    pub fn source_script_bodies_for(
        &self,
        purpose: crate::registry_invocation::OriginalSourceScriptPurpose,
    ) -> Vec<crate::registry_invocation::OriginalDeclaredSourceScriptBody> {
        crate::registry_invocation::declared_source_script_bodies_for(self, purpose)
    }

    /// Argument-count contract from this declaration, without builtin inheritance.
    #[must_use]
    pub fn source_arity(&self) -> Option<tcl_registry::Arity> {
        self.descriptor().source_arity()
    }
    /// Retained conditional applicability; no runtime selection follows.
    #[must_use]
    pub fn obligations(&self) -> &[OriginalDeclaredSourceObligation] {
        &self.selected.obligations
    }
}

impl SourceInvocationBinding {
    pub(crate) fn original_declared_source_selection(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
        input: &ResolvedAnalysisInput,
        original: &[NativeWord],
    ) -> Option<DeclaredSourceSelection> {
        // naming.source.original-declared-command-word-contract
        // docs/design/analysis/name-resolution-proofs/source-original-declared-command-word-contract.md
        let config = self.original_lexer_config_for_tokens(tokens)?;
        let site = self.invocation_site()?;
        let first = original.first()?;
        if tokens.synthetic.is_some()
            || config != input.lexer_config()
            || site.source.source_image() != first.image()
            || !matches!(first.image().channel(), tcl_lexer::SourceChannel::Document)
        {
            return None;
        }
        let snapshot = self.lookup_state.as_ref()?;
        let state = &snapshot.state;
        if state.baseline.registry_snapshot.as_ref()
            != Some(
                &input
                    .context_registry()
                    .commands()
                    .facts()
                    .snapshot()
                    .semantic_key(),
            )
        {
            return None;
        }
        let name = self.original_written_name_input(tokens, 0)?;
        if name.original_word_key()?.original_word() != first {
            return None;
        }
        let candidate = state.original_declared_candidate_from_input(
            &self.lookup_namespace_key,
            &name,
            &state.baseline.declared_commands,
        )?;
        let context = input.context_registry();
        let surface = state
            .baseline
            .declared_surface
            .as_ref()?
            .document_surface(context.commands().facts());
        let declaration = surface.declared_command(&candidate.name)?;
        DeclaredSourceSelection::authored(
            site.clone(),
            original,
            SourceAdviceNameInput::Native(name),
            Arc::new(declaration.clone()),
            false,
        )
    }
}
