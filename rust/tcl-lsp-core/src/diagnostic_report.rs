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

//! Policy-controlled source optimisation for host tools.

use tcl_registry::facts::FactView;

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_compiler::optimiser::{
    Optimisation, optimise_source_multipass_admitting_standalone_at,
    optimise_source_multipass_admitting_with_analysis_input,
};

use tcl_ide_diagnostics::diagnostic_policy::{Directives, Finding, Policy, apply};
pub use tcl_ide_diagnostics::diagnostic_report::{
    DocumentSource, FindingSource, SourcePass, brace_expr_hints, document_report,
    document_report_with_analysis, document_report_with_sources,
};

/// What [`optimise_under_policy`] produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimisedSource {
    /// The rewritten text.
    pub text: String,
    /// The rewrites applied, every pass in order — the shown findings'
    /// records, so a rewrite whose finding was suppressed is not here.
    pub applied: Vec<Optimisation>,
    /// One per pass attempted, including the final pass that found nothing.
    pub iterations: usize,
}

/// Iteratively optimise `source` until a fixpoint or `max_iterations` is
/// reached, applying on every pass only the rewrites `policy` shows — and a
/// grouped rewrite only with every member of its group.
///
/// The optimiser's rewrites are findings like any other: a `# noqa` on the
/// command, a file-wide `# tcl-lsp: disable=*`, a code the profile or a
/// configuration layer turned off — each means to a rewrite what it means to
/// a squiggle. The directives are the analyser's own map over the current
/// text, read afresh on every pass: an applied rewrite moves the lines the
/// next pass's directives attach to, and the analyser attributes a `# noqa`
/// to every line of the command it precedes, which is what the editor's
/// squiggles are decided under (#2119). A single-pass profile is
/// `max_iterations == 1`.
///
/// This explicit standalone facade serves `tcl opt` and the MCP `optimize`
/// tool. Current document callers use [`optimise_under_policy_from_analysis`].
/// The loop is the optimiser's ([`optimise_source_multipass_admitting_standalone_at`]), which re-runs the
/// optimiser over each pass's text; this function is what it admits on a
/// pass, so the multipass loop has one owner.
#[must_use]
pub fn optimise_under_policy(
    source: &str,
    registry: FactView<'_>,
    input: Option<&tcl_model::input::ResolvedAnalysisInput>,
    max_iterations: usize,
    policy: &Policy,
) -> OptimisedSource {
    optimise_under_policy_at(source, None, (registry, input), max_iterations, policy)
}

/// [`optimise_under_policy`] for the file at `file_path`: its stub sidecar
/// declares commands for the optimiser as it does for `tcl diag` (#2366).
#[must_use]
pub fn optimise_under_policy_at(
    source: &str,
    file_path: Option<&str>,
    (registry, input): (
        FactView<'_>,
        Option<&tcl_model::input::ResolvedAnalysisInput>,
    ),
    max_iterations: usize,
    policy: &Policy,
) -> OptimisedSource {
    let Some(input) = input.filter(|input| {
        tcl_compiler::registry_invocation::InvocationMetadataContext::for_source_input(
            registry,
            input,
            input.lexer_config(),
            Some(input.unit_profile()),
        )
        .is_some()
    }) else {
        return OptimisedSource {
            text: source.to_owned(),
            applied: Vec::new(),
            iterations: 0,
        };
    };
    let (text, applied, iterations) = optimise_source_multipass_admitting_standalone_at(
        source,
        file_path,
        (registry, Some(input)),
        max_iterations,
        |current, candidates| {
            let current_analysis = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(current, input.analyser_profile().name);
            let mut pass_policy = policy.clone();
            pass_policy.directives = Directives::from_analysis(&current_analysis, current);
            let report = apply(
                candidates.iter().cloned().map(Finding::from).collect(),
                &pass_policy,
            );
            // A group applies whole or not at all: a directive over one
            // member of an O127 pair keeps the other off too (#2149).
            report.applicable_items(candidates)
        },
    );
    OptimisedSource {
        text,
        applied,
        iterations,
    }
}

/// Apply policy to rewrites over a current document's complete input. The
/// input remains fixed while each changed text is analysed and lowered anew.
/// Unavailable, missing, stale or foreign source ownership returns unchanged.
#[must_use]
pub fn optimise_under_policy_from_analysis(
    source: &str,
    registry: FactView<'_>,
    analysis: &AnalysisResult,
    max_iterations: usize,
    policy: &Policy,
) -> OptimisedSource {
    let Some(input) =
        tcl_compiler::source_graph::current_analysis(source, analysis).and_then(|(_, config)| {
            analysis.resolved_input.as_ref().filter(|input| {
                tcl_compiler::registry_invocation::InvocationMetadataContext::for_source_input(
                    registry,
                    input,
                    config,
                    analysis.resolved_profile(),
                )
                .is_some()
            })
        })
    else {
        return OptimisedSource {
            text: source.to_owned(),
            applied: Vec::new(),
            iterations: 0,
        };
    };
    let (text, applied, iterations) = optimise_source_multipass_admitting_with_analysis_input(
        source,
        registry,
        Some(input),
        max_iterations,
        |current, candidates| {
            let current_analysis = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(current, input.analyser_profile().name);
            let mut pass_policy = policy.clone();
            pass_policy.directives = Directives::from_analysis(&current_analysis, current);
            apply(
                candidates.iter().cloned().map(Finding::from).collect(),
                &pass_policy,
            )
            .applicable_items(candidates)
        },
    );
    OptimisedSource {
        text,
        applied,
        iterations,
    }
}
