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

//! Retained minification for the editor and compatibility ingress for standalone callers.

use std::sync::Arc;
use tcl_compiler::analyser::{Analyser, AnalysisResult, ProcDef};
use tcl_compiler::signature_scan::types::SignatureCommandInvocation;
use tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSymbol;
use tcl_ide_format::minify::{self, MinifyHost};
use tcl_ide_model::positions::TextEdit;
use tcl_lexer::{LexerConfig, SourceEdit};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;
use tcl_registry::model::ContextRegistry;

pub use tcl_ide_format::minify::{
    MinifyOptions, MinifyRefusal, MinifyResult, MinifyTier, ScopedSymbolMapLabel, SymbolMap,
    SymbolMapReportError, remap_line_references, unminify_error,
};

/// Minify under explicit driver profile/store inputs. Native output changes
/// only lexical separators and comments, keeping whole original words.
/// Use [`minify_with_profile`] or [`minify_with_analysis`] to retain refusals.
#[must_use]
pub fn minify_tcl(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
) -> String {
    minify_with_profile(source, dialect, registry, MinifyOptions::default()).source
}

/// Request aggressive minification under explicit driver profile/store inputs.
/// Unavailable naming, semantic, keyword and alias-insertion contracts are
/// reported in [`MinifyResult::refusals`].
#[must_use]
pub fn minify_tcl_aggressive(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    isolated: bool,
    registry: FactView<'_>,
) -> MinifyResult {
    minify_tcl_aggressive_with(source, dialect, isolated, registry, true)
}

/// [`minify_tcl_aggressive`] with the keyword-abbreviation phase
/// switchable.
///
/// `abbreviations = false` is the CLI's `--no-abbreviations`: abbreviated
/// output is correct but harder to eyeball-diff, so the emitter can be turned
/// off without giving up the rest of the tier.
#[must_use]
pub fn minify_tcl_aggressive_with(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    isolated: bool,
    registry: FactView<'_>,
    abbreviations: bool,
) -> MinifyResult {
    minify_with_profile(
        source,
        dialect,
        registry,
        MinifyOptions {
            tier: MinifyTier::Aggressive,
            isolated,
            abbreviations,
        },
    )
}

/// Request name compaction under explicit driver profile/store inputs.
/// Variable renames require independent coverage and observer contracts.
/// Use [`minify_with_profile`] or [`minify_with_analysis`] to retain refusals.
#[must_use]
pub fn minify_tcl_compact(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    isolated: bool,
    registry: FactView<'_>,
) -> (String, SymbolMap) {
    let result = minify_with_profile(
        source,
        dialect,
        registry,
        MinifyOptions {
            tier: MinifyTier::Compact,
            isolated,
            ..MinifyOptions::default()
        },
    );
    (result.source, result.symbol_map)
}

/// Analyse an explicitly supplied profile and command store once, then use the
/// retained-analysis planner. Custom editor inputs should call
/// [`minify_with_analysis`] directly. The display label is not re-resolved.
#[must_use]
pub fn minify_with_profile(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    options: MinifyOptions,
) -> MinifyResult {
    let generation = crate::context_for_dialect_profile(dialect);
    let context = Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(
        dialect,
        dialect,
        context,
        LexerConfig::for_profile(Some(dialect)),
    );
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, dialect.name);
    minify_with_analysis(source, &analysis, options)
}

/// Minify the complete source using its retained analysis and command generation.
#[must_use]
pub fn minify_with_analysis(
    source: &str,
    analysis: &AnalysisResult,
    options: MinifyOptions,
) -> MinifyResult {
    minify::minify_with_analysis(source, analysis, options, &CoreMinifyHost)
}

struct CoreMinifyHost;

impl MinifyHost for CoreMinifyHost {
    fn lexical_profile_context(&self, profile: &tcl_dialect::DialectProfile) -> &ContextRegistry {
        crate::context_for_dialect_profile(profile)
    }

    fn analyse(&self, source: &str, input: &ResolvedAnalysisInput) -> AnalysisResult {
        Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, input.analyser_profile().name)
    }

    fn optimisation_edits(
        &self,
        source: &str,
        registry: FactView<'_>,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Vec<SourceEdit> {
        tcl_compiler::optimiser::optimise_with_dialect(source, registry, Some(profile))
            .iter()
            .filter(|optimisation| !optimisation.hint_only)
            .map(|optimisation| SourceEdit {
                span: optimisation.span.as_range(),
                text: optimisation.replacement.clone(),
            })
            .collect()
    }

    fn invocation_references_proc(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        invocation: &SignatureCommandInvocation,
        procedure: &ProcDef,
    ) -> bool {
        crate::references::invocation_references_proc(
            analysis,
            invocation,
            &procedure.qualified_name,
            procedure,
            source,
        )
    }

    fn original_variable_rename_edits(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        symbol: &SignatureSourceVariableSymbol,
        new_tail: &str,
    ) -> Option<Vec<TextEdit>> {
        crate::variable_symbol::original_variable_rename_edits(source, analysis, symbol, new_tail)
            .ok()
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod authored_compact_candidate_tests;

#[cfg(test)]
mod original_alias_phase_tests;
