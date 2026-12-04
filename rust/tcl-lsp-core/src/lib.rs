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

//! Pure Rust LSP feature providers for tcl-lsp.
//!
//! This crate owns the algorithmic LSP feature surface — folding,
//! document symbols, hover, diagnostic projection, completion,
//! references, rename, and semantic tokens. It
//! contains no `pyo3` dependency and no binding-compat shims; the
//! binding crate wraps these providers for its callers, and
//! the `tcl-lsp-server` binary links against this crate
//! directly over the LSP protocol.

// Match the compiler crate for retained receipt auto-traits.
#![recursion_limit = "256"]
#![deny(missing_docs)]
#![forbid(unsafe_code)]
// Long linear fail-closed guard chains and scenario tests; splitting them is
// tracked as follow-up debt (Luna-41 notes) rather than done mid-merge.

#[cfg(test)]
const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<tcl_compiler::analyser::AnalysisResult>();
};

pub use tcl_ide_nav::call_hierarchy;
pub use tcl_ide_names::call_resolution;
pub(crate) use tcl_ide_names::caller_frame;
pub mod code_actions;
pub mod code_lens;
pub use tcl_ide_assist::completion;
pub use tcl_ide_names::declaration_outline;
pub use tcl_ide_nav::declaration;
pub mod definition;
pub mod diagnostic_report;
pub(crate) use tcl_ide_model::dispatch_regions;
pub use tcl_ide_model::document_floor;
pub mod document_links;
pub mod document_symbols;
pub(crate) use tcl_ide_model::executable_regions;
pub use tcl_ide_model::expr_context;
pub mod file_ops;
pub mod folding;
pub mod graphs;
pub mod hover;
pub use tcl_ide_model::inert_text;
pub use tcl_ide_nav::implementation;
pub mod inlay_hints;
pub mod irules_context;
pub mod linked_editing_range;
pub use tcl_ide_names::math_function_symbol;
pub mod method_symbol;
pub mod minify;
pub use tcl_ide_names::namespace_import;
pub mod namespace_rename;
pub use tcl_ide_names::namespace_symbol;
pub mod oo_body;
pub use tcl_ide_nav::original_call_hierarchy;
pub use tcl_ide_edit::original_command_rename;
pub(crate) use tcl_ide_model::original_context;
pub mod original_declaration;
pub(crate) use tcl_ide_model::original_invocation;
pub use tcl_ide_names::original_indexed_location;
/// Compatibility entry points for original member rename.
pub mod original_member_rename {
    pub use tcl_ide_edit::original_member_rename::{
        OriginalMemberRenameRefusal, original_member_prepare_span, original_member_prepare_span_in,
        original_member_rename_edits,
    };
    pub(crate) use tcl_ide_edit::original_member_rename::{
        original_member_family_spans, original_member_occurrence_census,
    };
}
pub use tcl_ide_names::original_name_edit;
pub(crate) use tcl_ide_names::original_oo;
pub mod package_resolver;
pub use tcl_ide_names::procedure_symbol;
pub(crate) use tcl_ide_names::receiver_identity;
pub mod refactor;
pub mod references;
pub(crate) use tcl_ide_names::registered_instance;
pub mod rename;
pub mod rename_safety;
pub mod selection_range;
pub mod semantic_tokens;
pub mod signature_help;
pub use tcl_ide_assist::snippets;
pub mod source_graph;
pub use source_structure::{
    SourceSyntaxCoverage, SourceSyntaxCoverageApplicability, SourceSyntaxRegion,
    SourceSyntaxStructure,
};
pub(crate) use tcl_ide_model::source_structure;
pub(crate) use tcl_ide_model::source_walk;
mod standalone_analysis;
pub mod tk_preview;
pub use tcl_ide_nav::type_definition;
pub use tcl_ide_nav::type_hierarchy;
pub mod variable_symbol;
pub use tcl_ide_names::vendor_declaration;
pub use tcl_ide_workspace::workspace_index;
pub use tcl_ide_workspace::workspace_symbols;

pub use tcl_ide_model::{profile_for_analysis, registry_for_analysis};
pub use tcl_registry::model::ingress::{
    optional_profile_for_dialect, profile_for_dialect, registry_for_dialect,
    registry_for_dialect_profile, resolve_environment as environment_for_dialect,
    stated_profile_for_dialect, static_context_for as context_for_dialect,
    static_context_for_profile as context_for_dialect_profile,
    static_document_context_for as document_context_for_dialect,
    static_document_context_for_profile as document_context_for_profile,
};

/// Crate version string.
///
/// ```
/// assert!(!tcl_lsp_core::VERSION.is_empty());
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The shared Tcl qualified-name canonicaliser, re-exported for LSP hosts that
/// must normalise command names before passing provider options into this
/// crate. The semantic owner remains `tcl-syntax::naming`.
pub use tcl_syntax::naming::normalise_qualified_name as normalise_qualified_command_name;

/// Exact retained source interpretation adapters for conditional readonly advice.
pub mod original_source_views;
