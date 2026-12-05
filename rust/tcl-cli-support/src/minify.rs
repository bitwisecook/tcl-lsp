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

//! Standalone minification for native command hosts.

use std::sync::Arc;
use tcl_binding::declarations::ProcDef;
use tcl_binding::signature_scan::types::SignatureCommandInvocation;
use tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableSymbol;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_edit::variable_rename::original_variable_rename_edits;
use tcl_ide_format::minify::{
    self, MinifyHost, MinifyOptions, MinifyResult, MinifyTier, SymbolMap,
};
use tcl_ide_model::positions::TextEdit;
use tcl_ide_nav::references::invocation_references_proc;
use tcl_lexer::{LexerConfig, SourceEdit};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;
use tcl_registry::model::ContextRegistry;

/// Minify under explicit driver profile/store inputs. Native output changes
/// only lexical separators and comments, keeping whole original words.
/// Use [`minify_with_profile`] to retain refusals.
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
/// Use [`minify_with_profile`] to retain refusals.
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
/// retained-analysis planner.
#[must_use]
pub fn minify_with_profile(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    options: MinifyOptions,
) -> MinifyResult {
    let generation = tcl_registry::model::ingress::static_context_for_profile(dialect);
    let context = Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(
        dialect,
        dialect,
        context,
        LexerConfig::for_profile(Some(dialect)),
    );
    let analysis = crate::environment::analyse_with_input(source, &input);
    minify_with_analysis(source, &analysis, options)
}

/// Minify source with its existing analysis and resolved command store.
#[must_use]
pub fn minify_with_analysis(
    source: &str,
    analysis: &AnalysisResult,
    options: MinifyOptions,
) -> MinifyResult {
    minify::minify_with_analysis(source, analysis, options, &CliMinifyHost)
}

struct CliMinifyHost;

impl MinifyHost for CliMinifyHost {
    fn lexical_profile_context(&self, profile: &tcl_dialect::DialectProfile) -> &ContextRegistry {
        tcl_registry::model::ingress::static_context_for_profile(profile)
    }

    fn analyse(&self, source: &str, input: &ResolvedAnalysisInput) -> AnalysisResult {
        crate::environment::analyse_with_input(source, input)
    }

    fn optimisation_edits(
        &self,
        source: &str,
        registry: FactView<'_>,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Vec<SourceEdit> {
        tcl_compiler::optimiser::optimise_with_dialect(source, registry, Some(profile))
            .into_iter()
            .filter(|optimisation| !optimisation.hint_only)
            .map(|optimisation| SourceEdit {
                span: optimisation.span.as_range(),
                text: optimisation.replacement,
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
        invocation_references_proc(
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
        original_variable_rename_edits(
            source,
            analysis,
            symbol,
            new_tail,
            &crate::environment::analyse_with_input,
        )
        .ok()
    }
}
