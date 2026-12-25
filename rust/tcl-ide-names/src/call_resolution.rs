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

//! Shared call resolution for document and workspace queries.

use crate::namespace_import::NamespaceExportOracle;

mod called_procedure;
mod command_heads;
mod import_slot_events;
mod namespace_imports;

pub use called_procedure::{
    object_may_answer_first, renamed_procedure_called, resolve_called_proc,
    resolve_class_target_at, resolve_proc_target_at, resolved_command_name,
};
pub use command_heads::{
    OriginalAutoloadHead, command_head_and_namespace_at, command_indirection,
    ensemble_called_procedure, ensemble_subcommand_target, indirection_pending_at,
    invocation_head_at, offset_is_command_head, original_autoload_head_at, proc_declaration_at,
    resolved_indirect_head_proc, resolved_indirect_head_target,
};
pub use namespace_imports::{
    forced_import_shadows, forced_import_shadows_call, import_chain_target,
    program_forced_import_abstains,
};

/// Common URI for points in a document-only query. Sharing the key lets
/// [`crate::source_graph::RunOrder`] apply the single-document order.
pub const IN_DOCUMENT_URI: &str = "";

/// Whole-program export knowledge, paired with the URI of the document being
/// resolved.
///
/// The two travel together because neither is usable alone: the oracle ranks
/// the workspace's `namespace export` events against the *importing* statement,
/// and that statement is a byte offset in a named document. Handed the wrong
/// URI — or the placeholder one the document-only tier uses — an export
/// written **after** the import in this very file becomes unrankable, which
/// [`crate::namespace_import::exported_at_import_site`] reads as "in effect",
/// silently reversing the per-import-site export rule. Pairing them
/// structurally makes that unrepresentable.
#[derive(Clone, Copy)]
pub struct ProgramExports<'a> {
    /// The document being resolved, spelled as the workspace index knows it.
    pub uri: &'a str,
    /// The workspace's export-record oracle.
    pub oracle: &'a dyn NamespaceExportOracle,
}

/// Request-local compatibility context for resolving a call.
/// The optional Registry protects builtin bindings. Without a program export
/// oracle, in-document export records decide; absence is evidence only when
/// this document records an export for that namespace.
#[derive(Clone, Copy, Default)]
pub struct CallResolution<'a> {
    /// The dialect's command registry, when the caller has one.
    pub registry: Option<tcl_registry::facts::FactView<'a>>,
    /// Whole-program export knowledge, when the caller has a workspace index.
    pub program: Option<ProgramExports<'a>>,
}

impl<'a> CallResolution<'a> {
    /// The document-only context: no registry, no oracle.
    #[must_use]
    pub const fn document_only() -> Self {
        Self {
            registry: None,
            program: None,
        }
    }

    /// This context with `registry` installed — how the providers add the
    /// builtin gate to whatever whole-program view their caller handed them.
    #[must_use]
    pub const fn with_registry(self, registry: tcl_registry::facts::FactView<'a>) -> Self {
        Self {
            registry: Some(registry),
            ..self
        }
    }

    /// This context with whole-program export knowledge installed.
    #[must_use]
    pub const fn in_program(self, program: ProgramExports<'a>) -> Self {
        Self {
            program: Some(program),
            ..self
        }
    }

    /// The URI to stamp on this document's own run points — the real one when
    /// a workspace view is attached, else the placeholder
    /// [`IN_DOCUMENT_URI`].
    #[must_use]
    pub const fn uri(self) -> &'a str {
        match self.program {
            Some(p) => p.uri,
            None => IN_DOCUMENT_URI,
        }
    }
}

/// Namespace an unqualified command invoked at `byte_offset` resolves
/// against (without the leading `::`), or `""` at global scope.  Used to
/// attribute an unqualified call to the proc in its own namespace when the
/// analyser's resolution falls back to the global guess.
///
/// Thin wrapper over [`tcl_diagnostics::analyser::command_resolution_namespace_at`]
/// — the single canonical implementation of Tcl's command-resolution
/// namespace rule, shared with the analyser's own `resolved_qualified_name`
/// computation (`Analyser::command_resolution_namespace`) so the two can
/// never disagree.  Correctly accumulates through every enclosing
/// `namespace eval` (however deeply nested — a non-accumulating "just the
/// innermost segment" reading misidentifies a 2+-level nested namespace, e.g.
/// `::a::b` read back as just `b`) and resets to a
/// proc's/method's own defining namespace inside its body, even when that
/// proc was declared with a fully-qualified name with no enclosing
/// `namespace eval` at all.
///
/// `overrides` is checked *first*: a runtime-context
/// namespace pin (`apply {{params} body ns}` runs `body` in `ns`, not its
/// lexical home) that the ordinary span-containment walk above can never
/// see, since `handle_apply_command` roots that `Scope` subtree under
/// fresh, `body_span`-less namespace wrapper nodes. On multiple containing
/// entries (nested `apply` calls), the smallest span wins — innermost,
/// mirroring the lexical walk's own innermost-scope preference. Pass `&[]`
/// to opt out (e.g. variable lookups, which the override deliberately does
/// not cover — see `lookup_var_in_scope_chain`).
#[must_use]
pub fn innermost_namespace_at(
    scope: &tcl_diagnostics::analyser::Scope,
    byte_offset: u32,
    overrides: &[(tcl_lexer::Span, String)],
) -> String {
    let pinned = overrides
        .iter()
        .filter(|(span, _)| span.start() <= byte_offset && byte_offset < span.end())
        .min_by_key(|(span, _)| span.end() - span.start());
    if let Some((_, ns)) = pinned {
        return tcl_syntax::naming::unroot_rooted_key(ns)
            .unwrap_or(ns)
            .to_owned();
    }
    let namespace = tcl_diagnostics::analyser::command_resolution_namespace_at(scope, byte_offset);
    tcl_syntax::naming::unroot_rooted_key(&namespace)
        .unwrap_or(&namespace)
        .to_owned()
}

/// The `::`-prefixed namespace context at `byte_offset` (`"::"` at global
/// scope), in the shape [`tcl_syntax::naming::bareword_resolution_candidates`]
/// expects.  Built on [`innermost_namespace_at`] so call attribution here
/// agrees with the reference / rename gates
/// (`references::invocation_references_proc`).
#[must_use]
pub fn namespace_context_at(
    scope: &tcl_diagnostics::analyser::Scope,
    byte_offset: u32,
    overrides: &[(tcl_lexer::Span, String)],
) -> String {
    let ns = innermost_namespace_at(scope, byte_offset, overrides);
    tcl_syntax::naming::root_unrooted_key(&ns)
}
