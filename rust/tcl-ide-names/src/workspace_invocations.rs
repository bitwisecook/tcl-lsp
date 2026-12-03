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

//! Workspace command invocation records from one document's retained analysis.

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::Span;

/// One command-invocation (call) site recorded in the index.
///
/// Tagged with the defining document so cross-document references
/// / rename / call-hierarchy can walk every call site of a symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceInvocation {
    /// Selected source domain, independent of whether a lookup was available.
    /// Missing input does not authorize report-name settlement.
    logical_source_domain: Option<bool>,
    /// Original naming producer. Reporting names cannot recreate its bytes,
    /// source channel or independently selected dialect policy.
    pub original_name_input: Option<tcl_compiler::signature_scan::scope::SignatureSourceNameInput>,
    /// Positioned original lookup geometry, separate from declaration advice
    /// and from a successfully selected command implementation.
    pub original_lookup: Option<tcl_compiler::command_binding::OriginalCommandLookup>,
    /// Lookup purpose retained independently of the source edit span.
    pub lookup: tcl_compiler::signature_scan::types::SignatureCommandLookup,
    /// Document the call site is in.
    pub uri: String,
    /// Command head as written at the call site (no namespace
    /// resolution).
    pub name: String,
    /// The full ordered command-resolution candidate list for this call
    /// (caller namespace, then each `namespace path` entry, then global — Tcl's
    /// real priority order).  Run through the workspace-wide existence oracle to
    /// settle which definition the call names, wherever it lives — see
    /// `WorkspaceIndex::invocations_of`.
    pub resolution_candidates: Vec<String>,
    /// The analyser proved that [`Self::resolution_candidates`]'s selected
    /// target is a proc/class definition in this same document and live for
    /// this call's execution position.  Unlike the workspace's final
    /// live-name set, this remains true for a call which provably ran before
    /// a later load-level deletion.
    pub resolved_user_definition: Option<String>,
    /// Actual source implementation selected at this call, independent of its
    /// current slot and the document-final declaration inventory.
    pub resolved_definition: Option<tcl_compiler::command_binding::SourceCommandDefinition>,
    /// Complete called-slot navigation receipt. A known non-definition cannot
    /// borrow a same-named procedure or class from workspace assistance.
    pub resolved_command_reference: Option<tcl_compiler::command_binding::SourceCommandReference>,
    /// Byte span of the command-head token in `uri`'s source.
    pub range: Span,
    /// The span does not carry the written command name (an indirect site —
    /// a constant `$cmd` head): references may report it, but the
    /// cross-document rename path must not rewrite it.
    pub indirect: bool,
    /// `false` when renaming this invocation's resolved command cannot be
    /// completed soundly from source edits (an indirect site with at least
    /// one contributing constant that has no exact writable source span) —
    /// the rename providers must abstain for the whole symbol rather than
    /// leave the site dispatching the old name.
    pub rename_safe: bool,
    /// `Some(provenance)` when this site is the **subcommand word** of an
    /// `<ensemble> <sub> …` dispatch, mirroring
    /// [`tcl_compiler::signature_scan::types::SignatureCommandInvocation::ensemble_dispatch`]
    /// so the cross-document rename path applies the same gate
    /// the in-document one does: a `-map` key is an arbitrary name, so it
    /// must survive a rename of its target unchanged; a `-subcommands` entry
    /// is the target's tail and must follow it.  References report the site
    /// either way.
    pub ensemble_dispatch:
        Option<tcl_compiler::signature_scan::types::EnsembleSubcommandProvenance>,
    /// Span of the innermost proc/class **body** containing this call site,
    /// within [`Self::uri`]; `None` when the call sits at load level.
    ///
    /// The call-side twin of [`crate::workspace_records::WorkspaceGlobImport::enclosing_body`], and for
    /// the same reason: ordering an import edge's events against a call is
    /// [`tcl_compiler::analyser::indirection::in_effect_within`], not an
    /// offset compare, because the whole file loads before any body runs.
    /// Carried per row so `WorkspaceIndex::invocation_resolves_to` — which
    /// has no calling-document `AnalysisResult` in hand — can build a complete
    /// `CallSite`.
    ///
    /// The naive per-row lookup would be `O(procs × invocations)`;
    /// `enclosing_body_spans` computes the whole column in
    /// one stack sweep instead, `O((P + I) log (P + I))` per document.
    pub enclosing_body: Option<Span>,
}

impl WorkspaceInvocation {
    /// Whether the source domain permits considering lexical settlement.
    /// Original input and lookup availability remain independent facts.
    #[must_use]
    pub const fn has_lexical_source_domain(&self) -> bool {
        matches!(self.logical_source_domain, Some(false))
    }
}

/// Project this document's call-site records and their retained lexical bodies.
#[must_use]
pub fn workspace_invocations<'a>(
    uri: &'a str,
    analysis: &'a AnalysisResult,
) -> impl Iterator<Item = WorkspaceInvocation> + 'a {
    let bodies = enclosing_body_spans(
        analysis,
        &analysis
            .command_invocations
            .iter()
            .map(|inv| inv.range.start())
            .collect::<Vec<_>>(),
    );
    analysis
        .command_invocations
        .iter()
        .zip(bodies)
        .map(move |(inv, enclosing_body)| WorkspaceInvocation {
            logical_source_domain: analysis
                .resolved_input
                .as_ref()
                .map(tcl_model::input::ResolvedAnalysisInput::has_logical_source_name_context),
            original_name_input: inv.original_name_input.clone(),
            original_lookup: inv.original_lookup.clone(),
            lookup: inv.lookup,
            uri: uri.to_owned(),
            name: inv.name.clone(),
            resolution_candidates: inv.resolution_candidates.clone(),
            resolved_user_definition: resolved_user_definition(inv),
            resolved_definition: inv.resolved_definition.clone(),
            resolved_command_reference: inv.resolved_command_reference.clone(),
            range: inv.range,
            indirect: inv.indirect,
            rename_safe: inv.rename_safe,
            ensemble_dispatch: inv.ensemble_dispatch,
            enclosing_body,
        })
}

fn resolved_user_definition(
    inv: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
) -> Option<String> {
    if inv.resolved_user_definition {
        inv.resolved_qualified_name.clone()
    } else {
        None
    }
}

/// [`tcl_compiler::analyser::AnalysisResult::innermost_definition_body_span`]
/// for a whole column of offsets at once, in the order they were given.
///
/// That single-offset lookup scans every recorded proc and class body, so
/// calling it once per invocation is `O(procs × invocations)` — far too
/// dear to run once per indexed call site.
/// It is not the cost the answer actually needs: definition bodies are
/// syntactic, so they **nest properly** — no two of them partially overlap
/// — which means one pass over the bodies in start order, keeping the
/// currently-open chain on a stack, yields the innermost body of every
/// offset in increasing order. Sorting both sides makes the whole column
/// `O((P + I) log (P + I))` instead, small beside the analysis that
/// produced them.
///
/// Ties in `start` are ordered by *longer first*, so a body sharing its
/// start with a nested one is pushed before its child and the stack top
/// stays the innermost.
fn enclosing_body_spans(analysis: &AnalysisResult, offsets: &[u32]) -> Vec<Option<Span>> {
    let mut bodies: Vec<Span> = analysis
        .all_procs
        .values()
        .map(|p| p.body_span)
        .chain(analysis.all_classes.values().map(|c| c.body_span))
        .collect();
    if bodies.is_empty() {
        return vec![None; offsets.len()];
    }
    bodies.sort_unstable_by_key(|s| (s.start(), std::cmp::Reverse(s.end())));
    let mut order: Vec<usize> = (0..offsets.len()).collect();
    order.sort_unstable_by_key(|&i| offsets[i]);
    let mut out = vec![None; offsets.len()];
    let mut open: Vec<Span> = Vec::new();
    let mut next = 0usize;
    for i in order {
        let off = offsets[i];
        while next < bodies.len() && bodies[next].start() <= off {
            open.push(bodies[next]);
            next += 1;
        }
        while open.last().is_some_and(|b| b.end() <= off) {
            open.pop();
        }
        out[i] = open.last().copied();
    }
    out
}
