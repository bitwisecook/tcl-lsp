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

//! Final conditional procedure source slots keep their original declarations.

use super::{
    AdviceCell, AdviceGraph, AdviceInvocationContext, OriginalSourceCommandTransition,
    OriginalSourceCommandTransitionAdvice, OriginalSourceTransitionAdviceTape,
    SourceAdviceNameInput, SourceCommandTransitionObligation,
};
use crate::command_binding::BodyReport;
use crate::declarations::ProcDef;
use crate::signature_scan::original_name::SourceDeclarationMetadata;
use crate::signature_scan::scope::SignatureSourceCommand;
use std::sync::Arc;
use tcl_core_types::ByteCommandSlot;
use tcl_lexer::{LexerConfig, NativeWord, SourceImage};
use tcl_registry::model::{ContextRegistry, ResolvedContext};
use tcl_syntax::naming::NamePolicyProtocol;

/// An original root procedure declaration surviving the conditional source graph.
/// Its current source slot is distinct from its canonical declaration name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceProcedurePublication {
    procedure: Arc<super::source_procedure::OriginalSourceProcedureBody>,
    policy: NamePolicyProtocol,
    obligations: Vec<SourceCommandTransitionObligation>,
    uncertain_operations: Vec<Arc<[NativeWord]>>,
}
impl OriginalSourceProcedurePublication {
    /// Original selected procedure definer and complete source operands.
    #[must_use]
    pub fn declaration(&self) -> &OriginalSourceCommandTransitionAdvice {
        &self.procedure.declaration
    }
    /// Canonical original naming operand, independent of current source spelling.
    #[must_use]
    pub fn declaration_name_input(&self) -> &SourceAdviceNameInput {
        &self.procedure.name
    }
    /// Authentic original body, without procedure entry or an execution frame.
    #[must_use]
    pub fn body(&self) -> &crate::registry_invocation::OriginalSourceScriptBody {
        &self.procedure.body
    }
    /// Conditional current source slot, with no installed command claim.
    #[must_use]
    pub fn source_slot(&self) -> &ByteCommandSlot {
        &self.procedure.slot
    }
    /// Independently selected source naming policy.
    #[must_use]
    pub const fn policy(&self) -> NamePolicyProtocol {
        self.policy
    }
    /// Original definer and move lineage; no held alias target is followed.
    #[must_use]
    pub fn lineage(&self) -> &[Arc<OriginalSourceCommandTransition>] {
        &self.procedure.lineage
    }
    /// Unresolved declaration, transition and earlier mutation premises.
    #[must_use]
    pub fn obligations(&self) -> &[SourceCommandTransitionObligation] {
        &self.obligations
    }
    /// Exact original source operations whose mutation effects remain unknown.
    #[must_use]
    pub fn uncertain_operations(&self) -> &[Arc<[NativeWord]>] {
        &self.uncertain_operations
    }
    /// Canonical retained declaration joined without a report-name lookup.
    #[must_use]
    pub fn source_procedure<'a>(
        &self,
        analysis: &'a dyn BodyReport,
    ) -> Option<&'a SourceDeclarationMetadata<ProcDef>> {
        self.procedure.source_procedure(analysis)
    }
    /// Readonly source publication metadata, without runtime publication authority.
    #[must_use]
    pub fn source_name(&self) -> SignatureSourceCommand {
        SignatureSourceCommand::procedure_from_original_source_publication(self)
    }
}

/// One source suggestion and the independent publication receipt, when present.
/// An unrepresented declaration remains a source card, not a current slot fact.
#[derive(Debug, Clone, Copy)]
pub struct OriginalSourceProcedureCandidate<'a> {
    declaration: &'a SourceDeclarationMetadata<ProcDef>,
    publication: Option<&'a OriginalSourceProcedurePublication>,
}
impl<'a> OriginalSourceProcedureCandidate<'a> {
    /// Original canonical declaration metadata.
    #[must_use]
    pub const fn declaration(&self) -> &'a SourceDeclarationMetadata<ProcDef> {
        self.declaration
    }
    /// Conditional source publication, absent for an unrepresented source card.
    #[must_use]
    pub const fn publication(&self) -> Option<&'a OriginalSourceProcedurePublication> {
        self.publication
    }
    /// Current conditional slot or the independent declaration card's original slot.
    #[must_use]
    pub fn source_slot(&self) -> &'a ByteCommandSlot {
        self.publication.map_or_else(
            || self.declaration.name().slot(),
            OriginalSourceProcedurePublication::source_slot,
        )
    }
    /// Genuine declaration naming policy, distinct from an engine activation.
    #[must_use]
    pub fn policy(&self) -> NamePolicyProtocol {
        self.declaration.name().policy()
    }
    /// Purpose-specific readonly source publication metadata.
    #[must_use]
    pub fn source_name(&self) -> SignatureSourceCommand {
        self.publication.map_or_else(
            || self.declaration.name().clone(),
            OriginalSourceProcedurePublication::source_name,
        )
    }
}

/// Authentic final root source graph and its represented procedure headers.
/// Known terminal cells withdraw represented suggestions; this does not prove
/// absence from a running interpreter or publish speculative body effects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceProcedurePublications {
    declarations: Vec<Arc<super::source_procedure::OriginalSourceProcedureBody>>,
    publications: Vec<OriginalSourceProcedurePublication>,
    image: SourceImage,
    config: LexerConfig,
    context: ResolvedContext,
    registry: tcl_registry::RegistrySemanticKey,
    policy: NamePolicyProtocol,
}
fn matches_declaration(
    procedure: &super::source_procedure::OriginalSourceProcedureBody,
    record: &SourceDeclarationMetadata<ProcDef>,
) -> bool {
    record.declaration_site() == procedure.declaration.site()
        && procedure
            .name
            .original_word()
            .is_some_and(|word| record.name_input().original_word() == word)
        && record.metadata().source_name.as_ref() == Some(record.name())
}
impl OriginalSourceProcedurePublications {
    pub(super) fn original_declarations(
        &self,
    ) -> &[Arc<super::source_procedure::OriginalSourceProcedureBody>] {
        &self.declarations
    }
    /// Surviving direct procedure cells, independent of aliases and runtime state.
    #[must_use]
    pub fn publications(&self) -> &[OriginalSourceProcedurePublication] {
        &self.publications
    }
    /// Full original image, lexical configuration and Registry context agree.
    #[must_use]
    pub fn matches_source_context(
        &self,
        image: &SourceImage,
        config: LexerConfig,
        context: &ContextRegistry,
    ) -> bool {
        self.image == *image
            && self.config == config
            && self.context == *context.context()
            && self.registry == context.commands().facts().snapshot().semantic_key()
    }
    /// Shared readonly candidates. Represented headers use current source cells;
    /// known deletion/replacement does not fall back to their original spelling.
    /// Other genuine declarations retain their separate source-card purpose.
    #[must_use]
    pub fn candidates<'a>(
        &'a self,
        records: impl IntoIterator<Item = &'a SourceDeclarationMetadata<ProcDef>>,
    ) -> Vec<OriginalSourceProcedureCandidate<'a>> {
        // naming.source.original-procedure-publications
        // docs/design/analysis/name-resolution-proofs/source-original-procedure-publications.md
        let mut candidates = Vec::new();
        for record in records {
            if record.name_input().source_image() != &self.image
                || record.name_input().lexer_config() != self.config
                || record.name().policy() != self.policy
                || record.name_input().policy() != self.policy
                || record.metadata().source_name.as_ref() != Some(record.name())
            {
                continue;
            }
            if self
                .declarations
                .iter()
                .any(|procedure| matches_declaration(procedure, record))
            {
                candidates.extend(self.publications.iter().filter_map(|publication| {
                    matches_declaration(&publication.procedure, record).then_some(
                        OriginalSourceProcedureCandidate {
                            declaration: record,
                            publication: Some(publication),
                        },
                    )
                }));
            } else {
                candidates.push(OriginalSourceProcedureCandidate {
                    declaration: record,
                    publication: None,
                });
            }
        }
        candidates
    }
}
impl AdviceInvocationContext<'_> {
    pub(super) fn retain_final_original_procedure_publications(
        &self,
        tape: &mut OriginalSourceTransitionAdviceTape,
        graph: &AdviceGraph,
    ) {
        let Some(policy) = self.policy.native() else {
            return;
        };
        let mut publications = graph
            .cells
            .iter()
            .filter_map(|(slot, cell)| {
                let AdviceCell::SourceProcedure(procedure) = cell else {
                    return None;
                };
                if slot != &procedure.slot {
                    return None;
                }
                let mut obligations = procedure.declaration.obligations().to_vec();
                if !obligations
                    .contains(&SourceCommandTransitionObligation::WrittenTransitionApplicability)
                {
                    obligations
                        .push(SourceCommandTransitionObligation::WrittenTransitionApplicability);
                }
                if !graph.uncertain_operations.is_empty()
                    && !obligations
                        .contains(&SourceCommandTransitionObligation::UnknownEarlierMutation)
                {
                    obligations.push(SourceCommandTransitionObligation::UnknownEarlierMutation);
                }
                Some(OriginalSourceProcedurePublication {
                    procedure: Arc::clone(procedure),
                    policy,
                    obligations,
                    uncertain_operations: graph.uncertain_operations.clone(),
                })
            })
            .collect::<Vec<_>>();
        publications.sort_by_key(|publication| {
            tcl_syntax::naming::native_command_full_name_bytes(publication.source_slot())
        });
        tape.procedure_publications = Some(OriginalSourceProcedurePublications {
            declarations: graph.procedure_declarations.clone(),
            publications,
            image: self.origin.source_image().clone(),
            config: self.config,
            context: self.context.context().clone(),
            registry: self.context.commands().facts().snapshot().semantic_key(),
            policy,
        });
    }
}
impl OriginalSourceTransitionAdviceTape {
    pub(crate) fn procedure_publications(&self) -> Option<&OriginalSourceProcedurePublications> {
        self.procedure_publications.as_ref()
    }
}
