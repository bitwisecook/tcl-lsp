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

//! Settling one document's calls against the workspace: which unresolved
//! call sites another document's proc or class answers, and the argument
//! counts the procs it settles on accept.
//!
//! The editor's diagnostics and navigation and `tcl diag` over several
//! files all read this one settlement, so a call another file defines is
//! neither unknown in one and resolved in the other, nor checked against a
//! different signature (#2613).

use std::cell::LazyCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tcl_compiler::analyser::{AnalysisResult, DiagnosticSubject};
use tcl_compiler::compiler_checks::DiagCode;
use tcl_registry::CommandRegistry;

use crate::workspace_index::Program;

/// Settle one call site against the whole workspace: the first of its
/// `resolution_candidates` that names a command the workspace actually has,
/// or `None` when none of them do.
///
/// **This is the cross-document command lookup — there is one, and both
/// navigation and diagnostics call it.**  Two lookups cost precision directly:
/// `textDocument/definition` settling `libtest` against the workspace index
/// while `publishDiagnostics` consults a different, bare-tail name set makes
/// the same server both resolve the command and call it unknown. With one, a
/// refinement to how a call is settled — a new indirection kind, a new
/// visibility rule — lands in one place and both consumers move together.
///
/// The rules it applies, in order:
///
/// * A live `namespace import -force` has *replaced* the importing namespace's
///   own command of this name, so **no** candidate may settle the call — it
///   reaches the import's source instead, which the caller's wildcard tier
///   handles.
/// * A candidate naming a real registry builtin counts a proc definition only
///   when that definition is not itself nested inside another proc's or
///   class's body: the "rename the builtin away, install a same-named shadow,
///   restore it" idiom must not make the shadow permanently outrank the
///   builtin.
/// * A name this document gains only from a `rename` / `interp alias` written
///   *after* the call is not a command there yet (tclsh: `invalid command
///   name`), so a workspace link cannot settle it.
/// * Otherwise the candidate settles if this document defines it, or the
///   workspace does ([`workspace_command_exists_for_call`](crate::workspace_index::WorkspaceIndex::workspace_command_exists_for_call)).
///
/// Candidates are tried in `Tcl_FindCommand` priority order — the order
/// `finalise_invocation_resolutions` recorded them in — so the answer is the
/// command the call would actually reach, not merely one that shares its tail.
pub fn settle_call_against_workspace<'a>(
    index: &crate::workspace_index::WorkspaceIndex,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
    inv: &'a tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    exports: &dyn crate::namespace_import::NamespaceExportOracle,
    call_off: u32,
) -> Option<&'a str> {
    settle_call_in(
        analysis,
        registry,
        uri,
        inv,
        exports,
        call_off,
        |name, has_builtin| index.workspace_command_exists_for_call(name, has_builtin),
    )
}

/// [`settle_call_against_workspace`] over a caller-chosen existence check:
/// `exists(candidate, has_builtin)` answers whether the index defines it.
fn settle_call_in<'a>(
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
    inv: &'a tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    exports: &dyn crate::namespace_import::NamespaceExportOracle,
    call_off: u32,
    exists: impl Fn(&str, bool) -> bool,
) -> Option<&'a str> {
    if crate::definition::forced_import_shadows_call(
        analysis,
        crate::definition::CallResolution::document_only().in_program(
            crate::definition::ProgramExports {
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
        .find(|cand| {
            let has_builtin = registry.get(cand.trim_start_matches("::")).is_some();
            if crate::definition::indirection_pending_at(analysis, cand, call_off) {
                return false;
            }
            // The index is the single command-existence oracle.  In
            // particular, its live-definition view knows when this document
            // later renamed or destroyed a definition; consulting
            // `all_procs` / `all_classes` here would resurrect that vacated
            // name only for its own document.
            exists(cand, has_builtin)
        })
}

/// One accepted argument-count range of a proc: `(min, max)`, `None` for an
/// unbounded `args` tail.
pub type ProcArityRange = (u32, Option<u32>);
/// The ranges of every proc sharing one qualified name.
pub type ProcArityUnion = Vec<ProcArityRange>;

/// One document's unresolved call sites, settled against the workspace by
/// [`settle_call_against_workspace`].
#[derive(Debug, Default)]
pub struct CrossFileCalls {
    /// Spans of call sites the workspace *does* resolve. Keyed exactly as a
    /// diagnostic's own span is — the analyser raises W123 at the invocation's
    /// range — so a W123 is matched by span, never by re-parsing its message.
    pub resolved: HashSet<(u32, u32)>,
    /// For a site that settles on workspace **procs**, the individual
    /// `(min, max)` ranges of every proc sharing the settled qualified name.
    /// Keeping the ranges separate matters when their union is disjoint:
    /// exact-one plus exact-three does not admit two arguments. Absent
    /// when the site settles on something with no fixed signature (a class,
    /// an `interp alias`, an ensemble, a `namespace import` link) or on
    /// nothing at all — those resolve the command but must never draw an
    /// arity error.
    pub arity: HashMap<(u32, u32), ProcArityUnion>,
    /// Spans of the W002 sites ([`AnalysisResult::disabled_command_sites`])
    /// whose call another document's definition answers: the call reaches
    /// that definition, not the builtin the active dialect lacks.
    pub disabled_resolved: HashSet<(u32, u32)>,
}

/// Settle every unresolved call site in `analysis` against the workspace
/// index, recording which ones resolve and — where the resolution is a proc —
/// what arity it accepts.
///
/// Driven off [`AnalysisResult::unresolved_command_sites`], which the analyser
/// records only when it has actually attempted resolution. That single choice
/// inherits every abstention the analyser already makes, at no cost and with
/// no duplicated rules: the sites list is left **empty** when the document has
/// any `package require`, when `has_dynamic_providers` is set (a `load`, an
/// `auto_path` mutation, a `namespace unknown` handler, a dynamic `namespace
/// import` pattern, a dynamic `rename`), or when a user `proc unknown` has a
/// dynamic dispatch shape. In all of those the command set is unknowable, so
/// this returns nothing and both the W123 suppression and the arity check
/// abstain together — which is the correct answer, not a missing feature.
///
/// The W002 sites ([`AnalysisResult::disabled_command_sites`]) are settled
/// the same way into [`CrossFileCalls::disabled_resolved`].
pub fn settle_cross_file_calls(
    index: &crate::workspace_index::WorkspaceIndex,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
) -> CrossFileCalls {
    let mut out = CrossFileCalls::default();
    settle_miscounted_builtins(index, analysis, uri, &mut out);
    if analysis.unresolved_command_sites.is_empty() && analysis.disabled_command_sites.is_empty() {
        return out;
    }
    let unresolved: HashSet<(u32, u32)> = analysis
        .unresolved_command_sites
        .iter()
        .map(|(span, _)| (span.start(), span.end()))
        .collect();
    let exports = index.export_snapshot();
    let program = LazyCell::new(|| index.program_of(uri));
    let retired = crate::definition::calls_decided_here(analysis);
    for inv in &analysis.command_invocations {
        let key = (inv.range.start(), inv.range.end());
        if !unresolved.contains(&key)
            || inv.resolution_candidates.is_empty()
            || retired.contains(&key.0)
        {
            continue;
        }
        // The analyser has already judged this document's own definitions
        // at the call's position, while the index holds each document's
        // final command table. A definition this document deletes, or only
        // recreates after the call, must not answer for it here (#973).
        let Some(settled) = settle_call_in(
            analysis,
            registry,
            uri,
            inv,
            exports.as_ref(),
            inv.range.start(),
            |name, has_builtin| index.foreign_command_exists_for_call(name, has_builtin, uri),
        ) else {
            continue;
        };
        out.resolved.insert(key);
        if let Some(ranges) = workspace_proc_arities(index, settled, uri, &program) {
            out.arity.insert(key, ranges);
        }
    }
    settle_disabled_command_sites(index, analysis, registry, uri, exports.as_ref(), &mut out);
    out
}

/// Hand each call with a wrong argument count for a built-in to the procedure
/// of its namespace that another file defines: its own count decides.
fn settle_miscounted_builtins(
    index: &crate::workspace_index::WorkspaceIndex,
    analysis: &AnalysisResult,
    uri: &str,
    out: &mut CrossFileCalls,
) {
    let program = LazyCell::new(|| index.program_of(uri));
    for diag in &analysis.diagnostics {
        let Some(name) = namespace_command(diag)
            .filter(|_| matches!(diag.code, DiagCode::E002 | DiagCode::E003 | DiagCode::E005))
            .filter(|name| !index.proc_definitions_qualified(name, uri).is_empty())
        else {
            continue;
        };
        let call = (analysis.command_invocations.iter())
            .filter(|inv| inv.range.start() <= diag.span.start())
            .filter(|inv| name.rsplit("::").next() == Some(inv.name.as_str()))
            .max_by_key(|inv| inv.range.start());
        if let Some(inv) = call
            && let Some(ranges) = workspace_proc_arities(index, name, uri, &program)
        {
            out.arity
                .insert((inv.range.start(), inv.range.end()), ranges);
        }
    }
}

/// Settle each [`AnalysisResult::disabled_command_sites`] entry through
/// [`settle_call_against_workspace`], recording the W002 spans whose call
/// reaches a definition another document contributes.
///
/// The settled candidate must be defined *outside* this document: the
/// analyser has already judged this document's own definitions in source
/// order, so a `proc dict` written after a top-level `dict` call does not
/// answer it here either. Only the `Tcl_FindCommand` candidates count; a
/// bare-tail match is never a reason to drop a W002.
fn settle_disabled_command_sites(
    index: &crate::workspace_index::WorkspaceIndex,
    analysis: &AnalysisResult,
    registry: &CommandRegistry,
    uri: &str,
    exports: &dyn crate::namespace_import::NamespaceExportOracle,
    out: &mut CrossFileCalls,
) {
    for (span, _) in &analysis.disabled_command_sites {
        let Some(inv) = analysis
            .command_invocations
            .iter()
            .find(|inv| inv.range.start() == span.start() && !inv.resolution_candidates.is_empty())
        else {
            continue;
        };
        let Some(settled) = settle_call_against_workspace(
            index,
            analysis,
            registry,
            uri,
            inv,
            exports,
            inv.range.start(),
        ) else {
            continue;
        };
        let has_builtin = registry.get(settled.trim_start_matches("::")).is_some();
        if index.foreign_command_exists_for_call(settled, has_builtin, uri) {
            out.disabled_resolved.insert((span.start(), span.end()));
        }
    }
}

/// Drop every W002 whose call [`settle_cross_file_calls`] settled on another
/// document's definition ([`CrossFileCalls::disabled_resolved`]).
///
/// The analyser's W002 flush consults only this document's definitions, so a
/// `proc ::tcltest::cleanupTests` in a sibling file left every call to it
/// "disabled in the active dialect profile" under Jim. Like tiers 1 and 2 of
/// [`refine_workspace_index_w123`] this is always on: the match runs the
/// call's own `Tcl_FindCommand` candidates, so whatever it drops,
/// go-to-definition would have navigated.
#[must_use]
pub fn refine_workspace_index_w002(
    mut diags: Vec<tcl_compiler::analyser::Diagnostic>,
    settled: &CrossFileCalls,
) -> Vec<tcl_compiler::analyser::Diagnostic> {
    if !settled.disabled_resolved.is_empty() {
        diags.retain(|d| {
            d.code != DiagCode::W002
                || !settled
                    .disabled_resolved
                    .contains(&(d.span.start(), d.span.end()))
        });
    }
    diags
}

/// Whether [`refine_workspace_index_results`] has something to check.
#[must_use]
pub fn needs_workspace_index_results(diags: &[tcl_compiler::analyser::Diagnostic]) -> bool {
    diags
        .iter()
        .any(|d| !result_procedures(d).is_empty() || namespace_command(d).is_some())
}

fn namespace_command(diag: &tcl_compiler::analyser::Diagnostic) -> Option<&str> {
    match &diag.subject {
        Some(DiagnosticSubject::NamespaceCommand(name)) => Some(name),
        _ => None,
    }
}

fn result_procedures(diag: &tcl_compiler::analyser::Diagnostic) -> &[Box<str>] {
    match &diag.subject {
        Some(DiagnosticSubject::ProcedureResult(names)) => names,
        _ => &[],
    }
}

/// Drop every diagnostic about a method call on the object that a procedure
/// returned (W308, E002, E003), where another file of the program defines this
/// procedure too. The last definition to run decides the class, and the
/// document alone doesn't show which one it is.
///
/// Drop also every verdict on a registry command (E003, W001) whose call
/// reaches a procedure of its namespace that another file defines.
#[must_use]
pub fn refine_workspace_index_results(
    mut diags: Vec<tcl_compiler::analyser::Diagnostic>,
    index: &crate::workspace_index::WorkspaceIndex,
    uri: &str,
) -> Vec<tcl_compiler::analyser::Diagnostic> {
    if !needs_workspace_index_results(&diags) {
        return diags;
    }
    diags.retain(|diag| {
        namespace_command(diag)
            .is_none_or(|name| index.proc_definitions_qualified(name, uri).is_empty())
    });
    let Some(program) = index.program_of(uri) else {
        return diags;
    };
    diags.retain(|diag| {
        !result_procedures(diag).iter().any(|name| {
            let definitions = index.proc_definitions_qualified(name, uri);
            definitions
                .iter()
                .any(|p| index.in_program(&program, &p.uri))
        })
    });
    diags
}

/// The argument-range union of the workspace procs named exactly
/// `qualified_name`, or `None` when that name is **not** answerable as a proc
/// signature.
///
/// `None` — abstain — in four distinct situations, all of which resolve the
/// command but none of which pin a signature:
///
/// * no proc carries the name (it settled on a class, an ensemble, or an
///   `interp alias` / `rename` / `namespace import` link);
/// * a class *also* carries it, so the call may dispatch to the arity-less
///   class command;
/// * a link introduces it, so the call may be re-pointed at a different
///   command with a different signature — and an `interp alias` may bind
///   leading arguments, which shifts the count the callee sees;
/// * the procs are all in files that never run with `uri`, whose own program
///   is known ([`crate::workspace_index::Program`], #3628).
///
/// Where several procs share the name (the same file re-analysed under two
/// `source`-site namespace seeds, or a genuine redefinition), an argument
/// count that fits *any* range is not an error. The ranges are not collapsed
/// to their outer envelope: doing so would fill gaps the definitions do not
/// accept.
fn workspace_proc_arities(
    index: &crate::workspace_index::WorkspaceIndex,
    qualified_name: &str,
    uri: &str,
    program: &LazyCell<Option<Program>, impl FnOnce() -> Option<Program>>,
) -> Option<ProcArityUnion> {
    let target = qualified_name.trim_start_matches("::");
    let same = |q: &str| q.trim_start_matches("::") == target;
    if index.live_classes().any(|c| same(&c.qualified_name)) {
        return None;
    }
    // A name an `interp alias` / `rename` / `namespace import` introduces
    // chases to a *different* command, so the procs carrying this name (if
    // any) are not what the call reaches — and an alias may bind leading
    // arguments, shifting the count the callee sees. `resolve_command_target`
    // returns the name unchanged when it is not linked, which is the test.
    if index
        .resolve_command_target(target)
        .trim_start_matches("::")
        != target
    {
        return None;
    }
    let mut procs: Vec<_> = index
        .live_procs()
        .filter(|p| same(&p.qualified_name))
        .collect();
    if !index.keep_evidence(uri, program.as_ref(), &mut procs, |p| &p.uri) {
        return None;
    }
    let mut ranges: Vec<(u32, Option<u32>)> = procs
        .into_iter()
        .map(|p| p.arity)
        .map(|arity| {
            (
                u32::from(arity.min),
                (!arity.is_unlimited()).then(|| u32::from(arity.max)),
            )
        })
        .collect();
    ranges.sort_unstable();
    ranges.dedup();
    (!ranges.is_empty()).then_some(ranges)
}

/// Render a compact argument-count union for the E005 gap verdict.
fn display_arity_ranges(ranges: &[ProcArityRange]) -> String {
    ranges
        .iter()
        .map(|&(min, max)| match max {
            Some(max) if min == max => min.to_string(),
            Some(max) => format!("{min}..={max}"),
            None => format!("at least {min}"),
        })
        .collect::<Vec<_>>()
        .join(" or ")
}

/// The cross-file wrong-argument-count diagnostics for `calls` — `E002` (too
/// few) / `E003` (too many), the analyser's **own** arity codes, message shape
/// and `Severity::Error`, so a cross-file arity problem is classified, linked,
/// and disabled exactly like a same-file one.
///
/// Emitted only for a call whose argument count is *known*: `argc` is `None`
/// for a `{*}`-expanded call (the true count is a runtime fact) and for a
/// command-prefix callback head, and both are skipped. A count inside the
/// resolved proc's envelope is silence, which is what makes an `args`-tailed
/// or defaulted signature abstain — one of its ranges accepts the count. A
/// count in a gap between disjoint ranges reports E005 (wrong count shape),
/// rather than being mislabelled as globally too few or too many.
pub fn cross_file_arity_diagnostics(
    analysis: &AnalysisResult,
    calls: &CrossFileCalls,
    is_disabled: impl Fn(&str) -> bool,
) -> Vec<tcl_compiler::analyser::Diagnostic> {
    use tcl_compiler::analyser::types::Severity;
    let mut out = Vec::new();
    for inv in &analysis.command_invocations {
        let key = (inv.range.start(), inv.range.end());
        let (Some(ranges), Some(argc)) = (calls.arity.get(&key), inv.argc) else {
            continue;
        };
        let argc = u32::try_from(argc).unwrap_or(u32::MAX);
        if ranges
            .iter()
            .any(|&(min, max)| argc >= min && max.is_none_or(|max| argc <= max))
        {
            continue;
        }
        let min = ranges.iter().map(|&(min, _)| min).min().unwrap_or(0);
        let max = ranges
            .iter()
            .filter_map(|&(_, max)| max)
            .max()
            .filter(|_| ranges.iter().all(|&(_, max)| max.is_some()));
        let (code, message) = if argc < min {
            (
                DiagCode::E002,
                format!(
                    "Too few arguments for '{}': expected at least {min}, got {argc}",
                    inv.name
                ),
            )
        } else if max.is_some_and(|max| argc > max) {
            (
                DiagCode::E003,
                format!(
                    "Too many arguments for '{}': expected at most {}, got {argc}",
                    inv.name,
                    max.unwrap_or(argc)
                ),
            )
        } else {
            (
                DiagCode::E005,
                format!(
                    "Wrong argument-count shape for '{}': expected {}, got {argc}",
                    inv.name,
                    display_arity_ranges(ranges),
                ),
            )
        };
        if is_disabled(code.as_str()) {
            continue;
        }
        out.push(tcl_compiler::analyser::Diagnostic::new(
            code,
            inv.range,
            message,
            Severity::Error,
        ));
    }
    out
}

/// Drop every W123 whose command the **workspace index** defines — a proc or
/// class in a sibling document — in two tiers with very different confidence.
///
/// The analyser's own known-name set (`build_w123_known_names`) is
/// single-document by construction, so a command whose `proc` lives in another
/// file is "unknown" to it however plainly the workspace defines it.  That put
/// two subsystems of the same server in flat contradiction: go-to-definition
/// and find-references resolved `Pi()` to `::tcl::mathfunc::Pi` in the sibling
/// file while the diagnostic called it unknown *and* offered a quick-fix that
/// would have rewritten it to the unrelated `ni` operator, breaking working
/// code.
///
/// # Tier 1 — the interpreter-global tier, always on
///
/// An `expr` math-function application (`Pi()`) does not dispatch through the
/// caller's own namespace the way an ordinary bareword does: it dispatches
/// through `::tcl::mathfunc::<name>`, a single slot the *language* owns, one
/// per interpreter.  A workspace that injects `::tcl::mathfunc::Pi` anywhere
/// therefore defines the one and only `Pi` every `expr` in that workspace can
/// call — there is no project-scoped second meaning of expr function `Pi` the
/// way every project has its own `helper`.  Suppressing the W123 for such a
/// call is a statement about the language, not a cross-file guess, so it needs
/// no opt-in.
///
/// The match runs the call's **own** `resolution_candidates` — the
/// `Tcl_FindCommand` priority order `finalise_invocation_resolutions` already
/// settled for that exact site, recorded precisely so "a cross-document
/// consumer can re-settle this call against a workspace-wide existence check"
/// — against the index's names.  Every candidate is fully qualified by
/// `command_resolution_candidates`' own contract, so this can only ever match
/// the index's *qualified* entries; the bare tails
/// [`insert_qualified_and_tail`](tcl_compiler::analyser::utils::insert_qualified_and_tail)
/// also puts in `names` are unreachable from here.
///
/// # Tier 2 — the settled cross-file tier, always on
///
/// A W123 whose call site [`settle_call_against_workspace`] resolves — the
/// *same* lookup `textDocument/definition` uses, run over the same candidates
/// in the same `Tcl_FindCommand` priority order.  Without it a `proc libtest`
/// in `deflib.tcl` and a bare `libtest 1 2` in `plaincaller.tcl` yield a
/// resolving definition and an "Unknown command" hint from the same server,
/// because navigation consults the index and diagnostics do not.
///
/// It is always on for the reason tier 1 is: it makes no cross-file *guess*.
/// A bare `current_class` called from `::foo` has candidates `::foo::current_class`
/// and `::current_class`; a `proc ::clay::define::current_class` defined
/// elsewhere matches neither, so this tier leaves that W123 standing — the
/// unjustified suppression that keeps tier 3 opt-in.
/// Whatever this tier suppresses, go-to-definition would have navigated.
///
/// # Tier 3 — the project tier, opt-in via `crossFileResolution`
///
/// Any W123 whose bare name the workspace index carries in *any* of its three
/// name forms.  This is the genuine cross-file inference — it treats the whole
/// workspace as one program — and it is deliberately lossy: matching a bare
/// tail resolves nothing, so a `proc ::clay::define::current_class` in one file
/// silences a bare `current_class` call that Tcl would never route there.
/// Measured over tcllib 2.0 (790 files, 450 W123s) that tail match silences 396
/// of them, 197 of which no `Tcl_FindCommand` candidate of the call site
/// justifies — which is why it stays behind the toggle while tier 1 does not.
///
/// Cost is one hash lookup per surviving W123 plus, only when the document has
/// math-function call sites at all, one pass over them: `names` is the
/// generation-keyed memo, so nothing is walked or rebuilt here.  Callers decide
/// whether to demand that memo at all — see [`needs_workspace_command_names`].
pub fn refine_workspace_index_w123<S: std::hash::BuildHasher>(
    diags: Vec<tcl_compiler::analyser::Diagnostic>,
    analysis: &AnalysisResult,
    names: Option<&HashSet<String, S>>,
    settled: &CrossFileCalls,
    project_tier: bool,
) -> Vec<tcl_compiler::analyser::Diagnostic> {
    if !diags.iter().any(|d| d.code == DiagCode::W123) {
        return diags;
    }
    // Tier 1: the spans of every math-function call site the workspace does
    // define, keyed the way a diagnostic's own span is (the analyser raises the
    // W123 at exactly the invocation's range). Needs the name memo; tier 2 does
    // not, so an absent memo must not skip the whole refinement.
    let mathfunc_spans: HashSet<(u32, u32)> =
        names.filter(|n| !n.is_empty()).map_or_default(|names| {
            analysis
                .command_invocations
                .iter()
                .filter(|inv| {
                    inv.is_mathfunc_call
                        && inv
                            .resolution_candidates
                            .iter()
                            .any(|candidate| names.contains(candidate.as_str()))
                })
                .map(|inv| (inv.range.start(), inv.range.end()))
                .collect()
        });
    diags
        .into_iter()
        .filter(|d| {
            if d.code != DiagCode::W123 {
                return true;
            }
            let span = (d.span.start(), d.span.end());
            // Tiers 1 and 2 — both always on, both span-keyed.
            if mathfunc_spans.contains(&span) || settled.resolved.contains(&span) {
                return false;
            }
            // Tier 3 — the opt-in bare-tail match over the whole workspace.
            !(project_tier
                && names.is_some_and(|names| {
                    d.subject
                        .as_ref()
                        .is_some_and(|subject| names.contains(subject.name()))
                }))
        })
        .collect()
}

/// One document's place in a workspace a host without the salsa database
/// built itself — `tcl diag` over several files, or over one that `source`s
/// others (#2613).
///
/// The same three cross-file steps the editor applies, in the same order:
/// the analyser reads the classes other documents write
/// ([`Self::class_defs`]), then a W123 whose call the workspace settles is
/// dropped and a settled proc call is checked against its arity
/// ([`Self::refine_diagnostics`]).
#[derive(Debug, Clone, Copy)]
pub struct WorkspaceView<'a> {
    /// The workspace, every member indexed from its own analysis.
    pub index: &'a crate::workspace_index::WorkspaceIndex,
    /// This document's key in [`Self::index`].
    pub uri: &'a str,
    /// On-disk snapshots of admitted, literal absolute `source` targets.
    pub source_binding_files: Option<&'a tcl_compiler::command_binding::SourceBindingFiles>,
}

impl WorkspaceView<'_> {
    /// The class records other documents write that this one can meet, for
    /// [`tcl_compiler::analyser::Analyser::with_workspace_class_defs`].
    #[must_use]
    pub fn class_defs(&self) -> Option<Arc<tcl_compiler::analyser::WorkspaceClassDefs>> {
        self.index.foreign_class_defs(self.uri).map(Arc::new)
    }

    /// `diags` with every W123 and W002 the workspace settles dropped (the
    /// always-on tiers of [`refine_workspace_index_w123`] and
    /// [`refine_workspace_index_w002`]), every diagnostic that
    /// [`refine_workspace_index_results`] drops, and the cross-file arity
    /// errors added ([`cross_file_arity_diagnostics`]), as the editor's
    /// publish path applies them.
    #[must_use]
    pub fn refine_diagnostics(
        &self,
        diags: Vec<tcl_compiler::analyser::Diagnostic>,
        analysis: &AnalysisResult,
        registry: &CommandRegistry,
        is_disabled: impl Fn(&str) -> bool,
    ) -> Vec<tcl_compiler::analyser::Diagnostic> {
        let settled = settle_cross_file_calls(self.index, analysis, registry, self.uri);
        let names = analysis
            .command_invocations
            .iter()
            .any(|inv| inv.is_mathfunc_call)
            .then(|| self.index.command_names());
        let diags = refine_workspace_index_w002(diags, &settled);
        let diags = refine_workspace_index_results(diags, self.index, self.uri);
        let mut out =
            refine_workspace_index_w123(diags, analysis, names.as_deref(), &settled, false);
        out.extend(cross_file_arity_diagnostics(
            analysis,
            &settled,
            is_disabled,
        ));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::{Diagnostic, Severity};

    fn analyse(source: &str) -> AnalysisResult {
        tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6")
    }

    fn w123(start: u32, message: &str, subject: Option<&str>) -> Diagnostic {
        let diagnostic = Diagnostic::new(
            DiagCode::W123,
            tcl_lexer::Span::new(start, start + 1),
            message,
            Severity::Hint,
        );
        match subject {
            Some(name) => {
                diagnostic.with_subject(DiagnosticSubject::UnresolvedCommand(name.into()))
            }
            None => diagnostic,
        }
    }

    /// #3111: a document that deletes another document's command and then
    /// calls it raises `invalid command name` (tclsh 8.4.20 to 9.1.0), unless
    /// something in between may define it again.
    #[test]
    fn a_call_after_its_own_deletion_settles_nowhere_3111() {
        let lib = analyse("proc helper {} {}\nproc setup {} {}\n");
        let registry = crate::registry_for_dialect("tcl8.6");
        for (src, settles) in [
            ("helper\n", true),
            ("rename helper {}\nhelper\n", false),
            ("rename helper {}\nputs x\nhelper\n", false),
            ("rename helper {}\nsetup\nhelper\n", true),
            ("rename helper {}\nsource other.tcl\nhelper\n", true),
            ("rename helper {}\nproc go {} {helper}\n", true),
            ("proc go {} {rename helper {}}\nhelper\n", true),
        ] {
            let app = analyse(src);
            let index = crate::workspace_index::WorkspaceIndex::from_documents([
                ("file:///lib.tcl", &lib),
                ("file:///app.tcl", &app),
            ]);
            let calls = settle_cross_file_calls(&index, &app, registry, "file:///app.tcl");
            let call = u32::try_from(src.rfind("helper").unwrap()).unwrap();
            assert_eq!(calls.resolved.contains(&(call, call + 6)), settles, "{src}");
        }
    }

    /// The arity and class verdicts `WorkspaceView` gives `uri`.
    fn cross_file_codes(docs: &[(&str, &str)], uri: &str) -> Vec<DiagCode> {
        let documents: Vec<_> = docs.iter().map(|&(doc, src)| (doc, analyse(src))).collect();
        let index = crate::workspace_index::WorkspaceIndex::from_documents(
            documents.iter().map(|(doc, analysis)| (*doc, analysis)),
        );
        let view = WorkspaceView {
            index: &index,
            uri,
            source_binding_files: None,
        };
        let source = docs.iter().find(|(doc, _)| *doc == uri).unwrap().1;
        let analysis = tcl_compiler::analyser::Analyser::new()
            .with_workspace_class_defs(view.class_defs())
            .analyse(source, "tcl8.6")
            .clone();
        view.refine_diagnostics(
            analysis.diagnostics.clone(),
            &analysis,
            crate::registry_for_dialect("tcl8.6"),
            |_| false,
        )
        .iter()
        .map(|d| d.code)
        .filter(|code| {
            matches!(
                code,
                DiagCode::E002
                    | DiagCode::E003
                    | DiagCode::W001
                    | DiagCode::W123
                    | DiagCode::W127
                    | DiagCode::W210
                    | DiagCode::W308
            )
        })
        .collect()
    }

    /// The file that defines a procedure last decides what it returns.
    #[test]
    fn a_procedure_that_a_neighbour_defines_too_gives_no_class() {
        let first = "file:///first.tcl";
        let classes = "oo::class create A {method onlya {} {}; method both {} {}}\n\
            oo::class create B {method both {x} {}}\n\
            proc mk {} {B new}\n";
        for (call, code) in [
            ("set o [mk]; $o onlya", DiagCode::W308),
            ("[mk] onlya", DiagCode::W308),
            ("set o [mk]; $o both", DiagCode::E002),
        ] {
            for (main, codes) in [
                ("source first.tcl; source second.tcl", &[][..]),
                ("source first.tcl", &[code]),
            ] {
                let first_source = format!("{classes}proc go {{}} {{{call}}}\n");
                let docs = [
                    ("file:///main.tcl", main),
                    (first, &first_source),
                    ("file:///second.tcl", "proc mk {} {A new}\n"),
                ];
                assert_eq!(cross_file_codes(&docs, first), codes, "{call}: {main}");
            }
        }
    }

    /// The `close` of `::ws` takes a code, and may stand in another file.
    #[test]
    fn a_command_of_the_namespace_in_another_file_takes_its_own_values() {
        let app = "file:///app.tcl";
        let call = "namespace eval ws {proc bye s {close $s 1001}}\n";
        for (load, other, codes) in [
            ("", "proc ::ws::close {s code} {}", &[][..]),
            ("source other.tcl\n", "proc ::ws::close {s code} {}", &[]),
            ("", "proc ::tcp::close {s code} {}", &[DiagCode::W127]),
            ("", "puts x", &[DiagCode::W127]),
        ] {
            let source = format!("{load}{call}");
            let docs = [(app, source.as_str()), ("file:///other.tcl", other)];
            assert_eq!(cross_file_codes(&docs, app), codes, "{load}{other}");
        }
    }

    /// #3821: the arguments of a built-in don't count for such a command.
    #[test]
    fn a_command_of_the_namespace_in_another_file_has_its_own_arguments_3821() {
        let app = "file:///app.tcl";
        let own = "proc ::ws::close {s code why} {}\nproc ::ws::string {s} {}\n";
        for (call, other, codes) in [
            ("close $s read 2", own, &[][..]),
            ("close $s read 2", "", &[DiagCode::E003]),
            ("::close $s read 2", own, &[DiagCode::E003]),
            ("close $s read 2 3", own, &[DiagCode::E003]),
            ("string foo", own, &[]),
            ("string foo", "", &[DiagCode::W001]),
        ] {
            let source = format!("namespace eval ws {{proc bye {{s}} {{{call}}}}}\n");
            let docs = [(app, source.as_str()), ("file:///other.tcl", other)];
            assert_eq!(cross_file_codes(&docs, app), codes, "{call} {other}");
        }
    }

    const OTHER: &str = "proc helper {a b} {}\n\
        oo::class create Store {method put {k} {}}\n";

    /// #3628: a definition is evidence for an error only in a file it can
    /// run with, or in a file that says nothing about its program (#1331).
    #[test]
    fn an_unrelated_file_gives_no_errors_3628() {
        let app = "file:///app.tcl";
        for (load, codes) in [
            ("", &[DiagCode::E002][..]),
            ("source $env(LIB)/other.tcl\n", &[DiagCode::E002]),
            ("source $env(LIB)/part.tcl\n", &[]),
            ("source [lindex $argv 0]\n", &[]),
        ] {
            let source = format!("{load}helper 1\n");
            let docs = [
                (app, source.as_str()),
                ("file:///other.tcl", OTHER),
                ("file:///part.tcl", "puts part\n"),
            ];
            assert_eq!(cross_file_codes(&docs, app), codes, "{load}");
        }
    }

    /// #3628: the definition the program loads decides, not a second one.
    #[test]
    fn a_loaded_definition_outranks_an_unrelated_one_3628() {
        let app = "file:///app.tcl";
        let docs = [
            (app, "source $env(LIB)/part.tcl\nhelper 1 2\n"),
            ("file:///other.tcl", OTHER),
            ("file:///part.tcl", "proc helper {a} {}\n"),
        ];
        assert_eq!(cross_file_codes(&docs, app), [DiagCode::E003]);
    }

    #[test]
    fn an_unrelated_class_gives_no_verdicts_3628() {
        let app = "file:///app.tcl";
        for (load, codes) in [
            ("", &[DiagCode::W308, DiagCode::E002][..]),
            (
                "source $env(LIB)/other.tcl\n",
                &[DiagCode::W308, DiagCode::E002],
            ),
            ("source $env(LIB)/part.tcl\n", &[]),
            (
                "source other.tcl\nsource [lindex $argv 0]\n",
                &[DiagCode::E002],
            ),
        ] {
            let source = format!("{load}set s [Store new]\n$s nosuch\n$s put\n");
            let docs = [
                (app, source.as_str()),
                ("file:///other.tcl", OTHER),
                ("file:///part.tcl", "puts part\n"),
            ];
            assert_eq!(cross_file_codes(&docs, app), codes, "{load}");
        }
    }

    /// #3628: tclsh stops with `can't read "n"` whatever an unrelated file
    /// calls its own class; an `oo::define` on the class still counts.
    #[test]
    fn an_unrelated_class_of_the_same_name_hides_nothing_3628() {
        let app = "file:///app.tcl";
        let own = "oo::class create B {variable n; method g {} {return $n}}\n[B new] g\n";
        for (other, codes) in [
            (
                "oo::class create B {variable n; constructor {} {set n 1}}\n",
                &[DiagCode::W210][..],
            ),
            ("oo::define B {constructor {} {set n 1}}\n", &[]),
        ] {
            let docs = [(app, own), ("file:///b.tcl", other)];
            assert_eq!(cross_file_codes(&docs, app), codes, "{other}");
        }
    }

    /// #2426: the project tier decides on the parsed subject. Identical
    /// messages with different subjects keep different outcomes, and a
    /// diagnostic without a subject is never matched from its text.
    #[test]
    fn project_tier_reads_the_subject_not_the_message_2426() {
        let names: HashSet<String> = ["it".to_owned(), "it's".to_owned()].into();
        let diags = vec![
            w123(0, "Unknown command 'it's'", Some("it's")),
            w123(10, "Unknown command 'it's'", Some("its")),
            w123(20, "Unknown command 'it'", None),
            w123(30, "renamed wording", Some("it")),
        ];
        let kept = refine_workspace_index_w123(
            diags,
            &AnalysisResult::default(),
            Some(&names),
            &CrossFileCalls::default(),
            true,
        );
        let starts: Vec<u32> = kept.iter().map(|d| d.span.start()).collect();
        assert_eq!(starts, [10, 20]);
    }

    /// The W002 spans `WorkspaceView::refine_diagnostics` keeps for `uri`
    /// in a workspace of `docs`, every document analysed under `dialect`.
    fn refined_w002(dialect: &str, docs: &[(&str, &str)], uri: &str) -> Vec<u32> {
        let analyses: Vec<(&str, AnalysisResult)> = docs
            .iter()
            .map(|&(doc, src)| {
                let analysis = tcl_compiler::analyser::Analyser::new()
                    .analyse(src, dialect)
                    .clone();
                (doc, analysis)
            })
            .collect();
        let index = crate::workspace_index::WorkspaceIndex::from_documents(
            analyses.iter().map(|(doc, analysis)| (*doc, analysis)),
        );
        let caller = &analyses.iter().find(|(doc, _)| *doc == uri).unwrap().1;
        let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
        WorkspaceView {
            index: &index,
            uri,
            source_binding_files: None,
        }
        .refine_diagnostics(caller.diagnostics.clone(), caller, registry, |_| false)
        .iter()
        .filter(|d| d.code == DiagCode::W002)
        .map(|d| d.span.start())
        .collect()
    }

    const CALLER: &str = "file:///proj/caller.tcl";
    const LIBRARY: &str = "file:///proj/compat.tcl";

    /// TP: a command the active dialect lacks (`dict` under Tcl 8.4), which
    /// nothing in the workspace defines, keeps its W002.
    #[test]
    fn w002_stays_without_a_workspace_definition() {
        let docs = [
            (CALLER, "dict create a 1\n"),
            (LIBRARY, "proc helper {} {}\n"),
        ];
        assert_eq!(refined_w002("tcl8.4", &docs, CALLER), [0]);
    }

    /// FP: another document's `proc dict` answers the call, so it reaches
    /// that proc, not the builtin Tcl 8.4 lacks (tclsh 8.4 sourcing both runs
    /// cleanly).
    #[test]
    fn w002_goes_when_another_document_defines_the_proc() {
        let docs = [
            (CALLER, "dict create a 1\n"),
            (LIBRARY, "proc dict {args} {}\n"),
        ];
        assert_eq!(refined_w002("tcl8.4", &docs, CALLER), Vec::<u32>::new());
    }

    /// A same-document `proc dict` written after a top-level `dict` call does
    /// not answer it (tclsh 8.4: `invalid command name "dict"`); the
    /// workspace holding that same document is no reason to drop the W002.
    #[test]
    fn w002_stays_for_a_later_same_document_definition() {
        let docs = [(CALLER, "dict create a 1\nproc dict {args} {}\n")];
        assert_eq!(refined_w002("tcl8.4", &docs, CALLER), [0]);
    }
}
