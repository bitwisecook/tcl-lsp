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

//! Source facts supplied by a semantic-token host.

use std::panic::RefUnwindSafe;

use rustc_hash::FxHashSet;
use tcl_binding::realm::CommandBindingRealm;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_dialect::DialectProfile;
use tcl_ide_model::original_context::CurrentSourceContext;
use tcl_lexer::{LexerConfig, Span};
use tcl_registry::facts::FactView;
use tcl_registry::resolved_invocation::ResolvedInvocation;

/// The source authority available to a document-wide object overlay.
pub enum ObjectTokenSource<'a> {
    /// A standalone request may discover objects from source and its registry.
    Standalone,
    /// A document request must discover objects from its validated analysis
    /// and unit. When the unit is absent, the analysis owns any reconstruction.
    Analysed {
        analysis: &'a AnalysisResult,
        unit: Option<&'a CompilationUnit>,
    },
}

/// The current source and the analysis-owned context for the token walk.
pub struct TokenDocument<'a> {
    pub source: &'a str,
    pub dialect: &'a DialectProfile,
    pub registry: FactView<'a>,
    pub config: LexerConfig,
    pub command_realm: &'a CommandBindingRealm,
    /// Absent in tiers that do not permit document-wide object discovery.
    pub object_source: Option<ObjectTokenSource<'a>>,
}

impl<'a> TokenDocument<'a> {
    pub(super) fn from_current(
        source: &'a str,
        current: &CurrentSourceContext<'a>,
        analysis: &'a AnalysisResult,
        object_source: Option<ObjectTokenSource<'a>>,
    ) -> Option<Self> {
        Some(Self {
            source,
            dialect: current.profile(),
            registry: current.registry(),
            config: current.config(),
            command_realm: analysis.retained_command_realm()?,
            object_source,
        })
    }
}

/// A host's source classifications. Results must be deterministic for the
/// supplied input so the host can memoise a token stream. The host may keep
/// the contributor across unwinds caused by Salsa query cancellation.
pub trait TokenContributor: Send + Sync + RefUnwindSafe {
    /// Command head offsets admitted as source declarations by the host.
    fn declaration_heads(&self, input: &TokenDocument<'_>) -> FxHashSet<u32>;

    /// Source extents eligible for an object overlay after the walk.
    fn document_tokens(&self, input: &TokenDocument<'_>) -> Vec<Span>;

    /// Argument ordinals to colour as objects when the written word is literal.
    fn object_operands(
        &self,
        dialect: &DialectProfile,
        invocation: &ResolvedInvocation<'_, '_>,
    ) -> Vec<usize>;

    /// Whether a literal event name has the host's event-name shape.
    fn is_event_name(&self, name: &str) -> bool;
}

/// The contributors selected by a semantic-token caller.
#[derive(Clone, Copy, Default)]
pub struct TokenHighlighter<'a> {
    pub(super) contributors: &'a [&'a dyn TokenContributor],
}

impl<'a> TokenHighlighter<'a> {
    #[must_use]
    pub const fn new(contributors: &'a [&'a dyn TokenContributor]) -> Self {
        Self { contributors }
    }
}
