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

//! Source positions and editor session values shared by IDE features.

pub mod call_hierarchy;
pub mod dispatch_regions;
pub mod document_floor;
pub mod executable_regions;
pub mod expr_context;
pub mod format_template;
pub mod hover;
pub mod inert_text;
pub mod oo_body;
pub mod original_context;
pub mod original_invocation;
pub mod pattern_components;
pub mod positions;
pub mod publication;
pub mod source_command;
pub mod source_declaration;
pub mod source_structure;
pub mod source_walk;
pub mod wire_session;
pub use source_structure::{SourceSyntaxCoverage, SourceSyntaxCoverageApplicability};

/// Cap on [`tcl_diagnostics::analyser::Scope`]-tree walking depth shared by
/// every LSP feature provider that recurses over `scope.children`
/// (document symbols, go-to-definition, the symbol graph, inlay hints,
/// the inline-variable refactor). Mirrors the compiler analyser's own
/// `MAX_BODY_DEPTH`: since a `Scope` node is created only for a
/// `namespace`/`proc`/`method` body, and the analyser already caps body
/// nesting at that same value, the tree these walkers see can never
/// exceed it in practice — this cap is defence-in-depth against a scope
/// tree built or received some other way, and keeps every consumer from
/// needing its own copy of the same constant. See
/// `docs/design/compiler/recursive-descent-depth-limits.md`.
pub const MAX_SCOPE_WALK_DEPTH: tcl_core_types::RecursionLimit =
    tcl_core_types::RecursionLimit(256);

use tcl_registry::model::ingress::{profile_for_dialect, registry_for_dialect};

/// Retained analysis profile, with name assistance for legacy records that
/// carry no editing input. A display label cannot replace an actual profile.
#[must_use]
pub fn profile_for_analysis(
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
) -> &'static tcl_dialect::DialectProfile {
    analysis
        .resolved_profile()
        .unwrap_or_else(|| profile_for_dialect(&analysis.dialect))
}

/// Retained editing store, with legacy name assistance only when absent.
/// Native handler and execution proofs remain separate queries.
#[must_use]
pub fn registry_for_analysis(
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
) -> tcl_registry::facts::FactView<'_> {
    analysis
        .resolved_registry()
        .unwrap_or_else(|| registry_for_dialect(&analysis.dialect).facts())
}
