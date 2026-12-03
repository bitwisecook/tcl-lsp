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

//! Procedure records: `ProcDef` and its parameter traits, `DefinedSymbol`, the pending arity checks and the `unknown` handler's dispatch shape.

use super::original_constructor_call::OriginalConstructorArityCall;
use super::original_member_context::OriginalLexicalNextCall;
use tcl_lexer::Span;

/// One statically recorded `namespace ensemble` subcommand: the command it
/// dispatches to, plus **how** the ensemble bound the two together.
///
/// The value half of
/// [`AnalysisResult::ensemble_subcommand_targets`]'s inner map. Navigation
/// (`definition` / `hover` / `references`) only wants [`Self::target`]; a
/// source-rewriting consumer (rename) has to read [`Self::provenance`] as
/// well, because the subcommand word is the target's own tail under
/// `-subcommands` and an arbitrary key under `-map`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EnsembleSubcommandTarget {
    /// The resolved, qualified command name the subcommand dispatches to
    /// (`::app::widget::Show`). For a `-map` target that is a command
    /// *prefix* (`-map {go {string length}}`) this is the prefix's head —
    /// the command actually invoked.
    pub target: String,
    /// Which option declared the mapping.
    pub provenance: crate::signature_scan::types::EnsembleSubcommandProvenance,
}

/// A diagnostic request position and reporting label, not a selected target.
/// Post-walk user arity advice reborrows its genuine original call/header/argv;
/// these fields cannot supply namespace identity, captured arguments or edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingUserCallArity {
    /// Presentation only, including literal sigil bytes as originally reported.
    pub cmd_name: String,
    /// Original command-head request position; the shared source issuer must
    /// independently authenticate the complete current source/input at this site.
    pub call_off: u32,
}

/// Queued genuine source factory/call signature, with no runtime receiver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCtorArity {
    /// Complete source-call issuer and independent source-order requirement.
    pub original: std::sync::Arc<OriginalConstructorArityCall>,
    /// Reporting label, never a class/provider selection key.
    pub display_name: String,
}

/// A queued readonly next-chain signature question with exact source identity.
/// Declaration context and Registry source shape supply no entered receiver,
/// installed method, current dispatch or successful completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingNextArity {
    /// Retained declaration/body and complete selected source invocation.
    pub original: std::sync::Arc<OriginalLexicalNextCall>,
    /// Reporting label used only in the eventual diagnostic.
    pub display_name: String,
}

/// Proc definition record, with binding's receipts.
pub type ProcDef = tcl_model::procedure::ProcDef<crate::signature_scan::receipts::BindingReceipts>;

/// A lightweight *named definition* introduced by a registry
/// symbol-definer command (a `tcltest::test NAME …` case, …).
///
/// Unlike [`ProcDef`] / [`ClassDef`] these carry no parameter list or member
/// table — just enough to list the name in the document / workspace outline and
/// jump to it.  The analyser records one per call to a command whose registry
/// spec declares a [`tcl_registry::SymbolDef`]; the argument index and category
/// come from that descriptor, so no command name is hardcoded here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinedSymbol {
    /// Independently produced original name under positioned Registry advice.
    /// None belongs only to explicitly logical declaration reporting; this is
    /// neither a command publication nor an editable computed name.
    pub original_name_input: Option<crate::signature_scan::scope::SignatureSourceNameInput>,
    /// Definition name as resolved (constant-propagated from the name
    /// argument).  For a test this is the test-case label (`foo-1.1`).
    pub name: String,
    /// Fully-qualified name with leading ``::`` (the enclosing namespace
    /// applied), for workspace-symbol container grouping.
    pub qualified_name: String,
    /// The outline category, straight from the registry descriptor.
    pub kind: tcl_registry::DefinedSymbolKind,
    /// Source span of the name argument's token — the outline selection range.
    pub name_span: Span,
    /// Source span covering the whole call (name token through the last
    /// argument), used as the outline entry's fold range.
    pub full_span: Span,
    /// Short description harvested from the descriptor's detail argument when
    /// it resolves to a constant, else `None`.
    pub detail: Option<String>,
}

/// Analysis result from a user-defined ``unknown`` proc.
///
/// Populated when the analyser encounters ``proc unknown {cmd args}
/// { ... }``: the body is lowered to IR and inspected for
/// dispatch shapes (switch arms, ``exec``, ``auto_load``,
/// chains to a saved ``_original_unknown``, case-folding
/// dispatch).  The result gates the W123 (unresolved command)
/// emitter so commands handled by ``unknown`` aren't false-
/// positived.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
// `chains_original` / `empty_stub` / `case_insensitive` /
// `has_pattern_dispatch` / `has_exec` / `has_auto_load` are
// orthogonal facts detected about the body of an ``unknown``
// proc, each consumed independently by the W123 suppression
// logic, so they stay as separate bools rather than a bitflags set.
#[allow(clippy::struct_excessive_bools)]
pub struct UnknownProcInfo {
    /// Command names explicitly dispatched (e.g. switch arm
    /// labels).
    pub dispatch_targets: std::collections::BTreeSet<String>,
    /// Canonical possible source bodies with their option-selection and
    /// no-match residuals. These describe advisory syntax, independently of
    /// selected effects, current command occupancy or Native execution.
    pub case_body_residuals: Vec<tcl_registry::case_bodies::CaseBodyOperands>,
    /// Calls a renamed original ``unknown`` (e.g.
    /// ``_original_unknown``).
    pub chains_original: bool,
    /// Body is empty — nothing resolves at all.
    pub empty_stub: bool,
    /// Normalises case before dispatch (all known commands are
    /// valid).
    pub case_insensitive: bool,
    /// Uses glob or regexp switch dispatch — opaque match
    /// semantics.
    pub has_pattern_dispatch: bool,
    /// Calls ``exec`` — opaque external dispatch.
    pub has_exec: bool,
    /// Calls ``auto_load`` — dynamic package loading.
    pub has_auto_load: bool,
}
