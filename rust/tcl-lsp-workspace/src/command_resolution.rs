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

//! Checked Logical workspace command lookup for LSP features.

use std::collections::{HashMap, HashSet};

use tcl_compiler::analyser::AnalysisResult;
use tcl_ide_workspace::workspace_index as core_workspace_index;
use tcl_registry::CommandRegistry;

/// Borrow the complete checked Logical reporting owner. Immutable structural
/// store currency is separate from its retained availability and lexer; a
/// nominal profile supplies neither original input nor Native source advice.
#[must_use]
pub fn workspace_reporting_context<'a>(
    analysis: &'a AnalysisResult,
    registry: &CommandRegistry,
) -> Option<&'a tcl_registry::model::ContextRegistry> {
    if !analysis.allows_lexical_declaration_advice() {
        return None;
    }
    let input = analysis.resolved_input.as_ref()?;
    let context = input.borrowed_context_registry();
    let image = analysis.retained_command_realm()?.original_source_image()?;
    let config = analysis.body_lexer_config?;
    if context.commands().snapshot().semantic_key() != registry.snapshot().semantic_key()
        || !analysis.matches_original_source_image(image, config)
    {
        return None;
    }
    Some(context)
}

/// Existing workspace-symbol selection uses its complete source-owned
/// reporting context and checked source graph. W123 diagnostic settlement
/// below uses the stronger typed candidate request instead.
#[must_use]
pub fn settle_call_against_workspace<'a>(
    index: &core_workspace_index::WorkspaceIndex,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
    inv: &'a tcl_binding::signature_scan::types::SignatureCommandInvocation,
    exports: &dyn tcl_ide_names::namespace_import::NamespaceExportOracle,
    call_off: u32,
) -> Option<&'a str> {
    let context = workspace_reporting_context(analysis, registry)?;
    if tcl_ide_names::call_resolution::forced_import_shadows_call(
        analysis,
        tcl_ide_names::call_resolution::CallResolution::document_only().in_program(
            tcl_ide_names::call_resolution::ProgramExports {
                uri,
                oracle: exports,
            },
        ),
        &inv.name,
        &inv.resolution_candidates,
        call_off,
    ) {
        return None;
    }
    inv.resolution_candidates
        .iter()
        .map(String::as_str)
        .find(|candidate| {
            let has_builtin = context.resolve_command(candidate).is_some();
            if tcl_ide_names::call_resolution::indirection_pending_at(analysis, candidate, call_off)
            {
                return false;
            }
            index.workspace_command_exists_for_call(candidate, has_builtin)
        })
}

/// Workspace command-header read horizon returned by the actual diagnostic
/// producers. `NoRead` says only that those producers made no command-header
/// query; it says nothing about executable bodies or runtime command absence.
#[derive(Clone, Copy, Debug, Default)]
pub enum WorkspaceCommandQueries {
    /// The producer consulted no workspace command headers.
    #[default]
    NoRead,
    /// The producer consulted a roster or has no retained finite query receipt.
    Broad,
}

impl WorkspaceCommandQueries {
    /// Combine the workspace header queries from separate producers.
    #[must_use]
    pub fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::NoRead, Self::NoRead) => Self::NoRead,
            _ => Self::Broad,
        }
    }
}

/// Settled Logical calls and the workspace command-header queries used to settle them.
#[derive(Debug, Default)]
pub struct CrossFileCalls {
    source_candidates: Vec<core_workspace_index::LogicalWorkspaceCommandCandidate>,
    command_queries: WorkspaceCommandQueries,
    resolved: HashSet<(u32, u32)>,
    arity: HashMap<(u32, u32), ProcArityUnion>,
}

impl CrossFileCalls {
    /// Source candidates that must remain current for publication.
    #[must_use]
    pub fn source_candidates(&self) -> &[core_workspace_index::LogicalWorkspaceCommandCandidate] {
        &self.source_candidates
    }

    /// The workspace source-header queries made by the diagnostic producer.
    #[must_use]
    pub fn command_queries(&self) -> WorkspaceCommandQueries {
        self.command_queries
    }

    /// Whether workspace source evidence settled the invocation at this span.
    #[must_use]
    pub fn is_resolved(&self, span: (u32, u32)) -> bool {
        self.resolved.contains(&span)
    }

    /// Accepted arity ranges for declarations reached by this invocation.
    #[must_use]
    pub fn arity_ranges(&self, span: (u32, u32)) -> Option<&[ProcArityRange]> {
        self.arity.get(&span).map(Vec::as_slice)
    }
}

/// Minimum and optional maximum accepted argument counts.
pub type ProcArityRange = (u32, Option<u32>);

type ProcArityUnion = Vec<ProcArityRange>;

/// Retain reporting settlement only for exact Logical source requests and
/// current external source declarations. Diagnostic names and workspace-wide
/// report-name sets do not supply lookup candidates.
#[must_use]
pub fn settle_cross_file_calls(
    index: &core_workspace_index::WorkspaceIndex,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
) -> CrossFileCalls {
    let mut out = CrossFileCalls::default();
    if workspace_reporting_context(analysis, registry).is_none() {
        return out;
    }
    let Some(source) = analysis
        .retained_command_realm()
        .and_then(|realm| realm.original_source_image())
        .and_then(|image| image.try_text().ok())
    else {
        return out;
    };
    let unresolved = analysis
        .unresolved_command_sites
        .iter()
        .map(|(span, _)| (span.start(), span.end()))
        .collect::<HashSet<_>>();
    out.command_queries = WorkspaceCommandQueries::Broad;
    for invocation in &analysis.command_invocations {
        let key = (invocation.range.start(), invocation.range.end());
        if invocation.is_mathfunc_call {
            let Some(occurrence) = tcl_binding::command_binding::logical_math_function_at(
                analysis,
                source,
                invocation.range.start(),
            ) else {
                continue;
            };
            let Some(candidates) = index.logical_math_source_cards(&occurrence, analysis, uri)
            else {
                continue;
            };
            if !candidates.is_empty() {
                out.resolved.insert(key);
                out.source_candidates.extend(candidates);
            }
            continue;
        }
        if !unresolved.contains(&key) {
            continue;
        }
        let Some(request) =
            tcl_binding::registry_invocation::source_structure::source_logical_command_candidates_at(
                source,
                analysis,
                invocation.range.start(),
            )
        else {
            continue;
        };
        if request.has_earlier_unknown_mutations() || request.has_lookup_operand_effects() {
            continue;
        }
        let candidates = index
            .logical_command_candidates(&request, uri)
            .into_iter()
            .filter(|candidate| index.logical_command_candidate_is_current(candidate))
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            continue;
        }
        out.resolved.insert(key);
        out.source_candidates.extend(candidates.iter().cloned());
        if candidates
            .iter()
            .all(|candidate| candidate.procedure_declaration().is_some())
        {
            let ranges = candidates
                .iter()
                .map(|candidate| {
                    let projection = candidate
                        .procedure_declaration()?
                        .formal_count_projection()?;
                    Some(projection.arity())
                })
                .collect::<Option<Vec<_>>>();
            if let Some(ranges) = ranges {
                let mut ranges = ranges
                    .into_iter()
                    .map(|arity| {
                        (
                            u32::from(arity.min),
                            (arity.max != tcl_registry::Arity::UNLIMITED)
                                .then(|| u32::from(arity.max)),
                        )
                    })
                    .collect::<Vec<_>>();
                ranges.sort_unstable();
                ranges.dedup();
                out.arity.insert(key, ranges);
            }
        }
    }
    out
}
