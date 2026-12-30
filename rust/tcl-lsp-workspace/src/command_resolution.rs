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

//! Workspace command lookup for LSP features: checked Logical requests, and
//! the calls that only a name can settle.

use std::collections::{HashMap, HashSet};

use tcl_binding::signature_scan::types::SignatureCommandInvocation;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_workspace::workspace_index as core_workspace_index;
use tcl_lsp_session::source_inputs::workspace_reporting_context;
use tcl_registry::CommandRegistry;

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

/// Whether [`settle_cross_file_calls`] can find anything to settle: a call
/// proved missing or absent from the dialect, or calls after a `source` that
/// ended the proof.
#[must_use]
pub fn needs_cross_file_settlement(analysis: &AnalysisResult) -> bool {
    !analysis.unresolved_command_sites.is_empty()
        || !analysis.source_targets.is_empty()
        || analysis.disabled_command_sites().next().is_some()
}

/// Settle `analysis`'s calls against the other documents of the workspace:
/// first the exact Logical source requests, then the rest by name.
#[must_use]
pub fn settle_cross_file_calls(
    index: &core_workspace_index::WorkspaceIndex,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
) -> CrossFileCalls {
    let mut out = CrossFileCalls::default();
    let unresolved = analysis
        .unresolved_command_sites
        .iter()
        .map(|(span, _)| (span.start(), span.end()))
        .collect::<HashSet<_>>();
    settle_logical_calls(index, analysis, registry, uri, &unresolved, &mut out);
    settle_calls_by_name(index, analysis, registry, uri, &unresolved, &mut out);
    out
}

/// Settle the calls that the proof leaves open by the names they can mean, as
/// go to definition does. A `source` ends the proof for the rest of the file.
///
/// A name that this document or the registry also provides is left alone. So
/// is every call that is not proved missing or absent from the dialect once a
/// package, a `load` or an `unknown` handler can add commands the workspace
/// does not hold.
fn settle_calls_by_name(
    index: &core_workspace_index::WorkspaceIndex,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
    unresolved: &HashSet<(u32, u32)>,
    out: &mut CrossFileCalls,
) {
    if analysis.has_original_vendor_source_names() {
        return;
    }
    let versioned = !analysis.allows_lexical_declaration_advice();
    let reads_unproved = !analysis.source_targets.is_empty()
        && !analysis.has_dynamic_providers
        && analysis.package_requires.is_empty();
    let disabled: HashSet<_> = analysis
        .disabled_command_sites()
        .map(|span| (span.start(), span.end()))
        .collect();
    // One site stands for all the calls of a missing name.
    let missing: Vec<_> = analysis
        .command_invocations
        .iter()
        .filter(|call| unresolved.contains(&(call.range.start(), call.range.end())))
        .collect();
    let is_missing = |call: &SignatureCommandInvocation| {
        missing.iter().any(|known| {
            known.name == call.name && known.resolution_candidates == call.resolution_candidates
        })
    };
    let is_open = |call: &&SignatureCommandInvocation| {
        let key = (call.range.start(), call.range.end());
        !call.is_mathfunc_call
            && !call.resolved_user_definition
            && !out.resolved.contains(&key)
            && (reads_unproved || disabled.contains(&key) || is_missing(call))
    };
    let open: Vec<_> = analysis
        .command_invocations
        .iter()
        .filter(is_open)
        .collect();
    if open.is_empty() {
        return;
    }
    // A name that no document declares yet is a question to the workspace too.
    out.command_queries = WorkspaceCommandQueries::Broad;
    let calls: Vec<_> = open
        .into_iter()
        .filter(|call| {
            call.resolution_candidates
                .iter()
                .any(|name| index.workspace_command_exists(name))
        })
        .collect();
    if calls.is_empty() {
        return;
    }
    let by_name;
    let view = if versioned {
        by_name = analysis.for_name_advice();
        &by_name
    } else {
        analysis
    };
    let Some(context) = workspace_reporting_context(view, registry) else {
        return;
    };
    let exports = index.export_snapshot();
    for call in calls {
        let provided_here = |name: &String| {
            context.resolve_command(name).is_some() || index.command_exists_in_document(name, uri)
        };
        if call.resolution_candidates.iter().any(provided_here) {
            continue;
        }
        let Some(settled) = settle_call_against_workspace(
            |name, _| index.workspace_command_exists(name),
            view,
            registry,
            uri,
            call,
            exports.as_ref(),
            call.range.start(),
        ) else {
            continue;
        };
        let key = (call.range.start(), call.range.end());
        out.resolved.insert(key);
        if let Some(ranges) = workspace_procedure_arities(index, settled) {
            out.arity.insert(key, ranges);
        }
    }
}

/// The argument counts that the procedures named `name` accept, or `None`
/// when a class, an alias or an import of that name can answer the call.
fn workspace_procedure_arities(
    index: &core_workspace_index::WorkspaceIndex,
    name: &str,
) -> Option<ProcArityUnion> {
    let rooted = tcl_registry::rooted_command_descriptor_label(name);
    if index
        .live_classes()
        .any(|class| class.qualified_name == rooted)
        || index.resolve_command_target(name) != rooted
    {
        return None;
    }
    let mut ranges: Vec<_> = index
        .live_procs()
        .filter(|procedure| procedure.qualified_name == rooted)
        .map(|procedure| arity_range(procedure.arity))
        .collect();
    ranges.sort_unstable();
    ranges.dedup();
    (!ranges.is_empty()).then_some(ranges)
}

fn arity_range(arity: tcl_registry::Arity) -> ProcArityRange {
    (
        u32::from(arity.min),
        (arity.max != tcl_registry::Arity::UNLIMITED).then(|| u32::from(arity.max)),
    )
}

fn settle_logical_calls(
    index: &core_workspace_index::WorkspaceIndex,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
    unresolved: &HashSet<(u32, u32)>,
    out: &mut CrossFileCalls,
) {
    if workspace_reporting_context(analysis, registry).is_none() {
        return;
    }
    let Some(source) = analysis
        .retained_command_realm()
        .and_then(|realm| realm.original_source_image())
        .and_then(|image| image.try_text().ok())
    else {
        return;
    };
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
                let mut ranges = ranges.into_iter().map(arity_range).collect::<Vec<_>>();
                ranges.sort_unstable();
                ranges.dedup();
                out.arity.insert(key, ranges);
            }
        }
    }
}

/// Select a workspace command candidate for navigation through the current
/// Logical reporting context and the caller's workspace index read.
#[must_use]
pub fn settle_call_against_workspace<'a>(
    command_exists: impl Fn(&str, bool) -> bool,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
    inv: &'a SignatureCommandInvocation,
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
    let certain = if tcl_ide_names::call_resolution::object_may_answer_first(analysis, inv) {
        1
    } else {
        inv.resolution_candidates.len()
    };
    inv.resolution_candidates
        .iter()
        .take(certain)
        .map(String::as_str)
        .find(|candidate| {
            let has_builtin = context.resolve_command(candidate).is_some();
            if tcl_ide_names::call_resolution::indirection_pending_at(analysis, candidate, call_off)
            {
                return false;
            }
            command_exists(candidate, has_builtin)
        })
}
