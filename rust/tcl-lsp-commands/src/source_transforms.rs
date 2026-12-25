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

//! Compute and render source transforms for workspace commands.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_diagnostics::diagnostic_policy::{Directives, Policy};
use tcl_ide_diagnostics::diagnostic_report::admit_optimisations;
use tcl_ide_edit::rename::TextEdit;
use tcl_ide_format::minify::{self, MinifyOptions, MinifyTier};
use tcl_optimiser::{Optimisation, optimise_source_multipass_admitting_at};

/// Minify the admitted source with its retained analysis and requested options.
#[must_use]
pub fn minify_document(
    source: &str,
    analysis: &AnalysisResult,
    options: MinifyOptions,
) -> serde_json::Value {
    let result = minify::minify_with_analysis(source, analysis, options, &DocumentMinifyHost);
    let refusals: Vec<_> = result
        .refusals
        .iter()
        .map(|refusal| serde_json::json!({ "code": refusal.code(), "reason": refusal.reason() }))
        .collect();
    let mut value = serde_json::json!({
        "source": result.source,
        "originalLength": result.original_length,
        "minifiedLength": result.minified_length(),
        "refusals": refusals,
    });
    if options.tier != MinifyTier::Default {
        value["symbolMap"] = serde_json::json!(result.symbol_map.format());
    }
    if options.tier == MinifyTier::Aggressive {
        value["optimisationsApplied"] = serde_json::json!(result.optimisations_applied);
    }
    value
}

/// Apply the optimisations admitted by the resolved policy and report their
/// UTF-16 positions in the source supplied to the optimiser. `file_path` finds
/// the stub sidecar that declares the document's commands.
#[must_use]
pub fn optimise_document(
    source: &str,
    file_path: Option<&str>,
    analysis: &AnalysisResult,
    policy: &Policy,
) -> serde_json::Value {
    let (rewrite, opts) = optimise_document_source(source, file_path, analysis, policy);
    let line_index = tcl_lexer::LineIndex::new_lsp(source);
    let items: Vec<serde_json::Value> = opts
        .iter()
        .map(|o| {
            let start = line_index.position_at_utf16(o.span.start(), source);
            let end = line_index.position_at_utf16(o.span.end(), source);
            serde_json::json!({
                "code": o.code.as_str(),
                "message": o.message,
                "startLine": start.line,
                "startCharacter": start.character.get(),
                "endLine": end.line,
                "endCharacter": end.character.get(),
                "replacement": o.replacement,
                "group": o.group,
                "hintOnly": o.hint_only,
            })
        })
        .collect();
    serde_json::json!({
        "source": rewrite,
        "optimisations": items,
    })
}

/// Translate an error using the command's positional arguments:
/// error message, symbol map, and optional minified and original source.
/// When both supplied sources are non-empty, remap the line references.
#[must_use]
pub fn unminify_error(args: &[serde_json::Value]) -> Option<serde_json::Value> {
    let error_message = args.first().and_then(serde_json::Value::as_str)?;
    let symbol_map_text = args
        .get(1)
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let symbol_map = minify::SymbolMap::parse(symbol_map_text);
    let mut translated = minify::unminify_error(error_message, &symbol_map);
    // When both the minified and original sources are supplied,
    // remap minified line references to approximate original lines.
    let minified = args.get(2).and_then(serde_json::Value::as_str);
    let original = args.get(3).and_then(serde_json::Value::as_str);
    if let (Some(minified), Some(original)) = (minified, original)
        && !minified.is_empty()
        && !original.is_empty()
    {
        translated = minify::remap_line_references(&translated, minified, original);
    }
    Some(serde_json::json!({
        "originalError": error_message,
        "translatedError": translated,
        "changed": translated != error_message,
    }))
}

fn optimise_document_source(
    source: &str,
    file_path: Option<&str>,
    analysis: &AnalysisResult,
    policy: &Policy,
) -> (String, Vec<Optimisation>) {
    let current_input = || {
        let (_, config) =
            tcl_binding::command_binding::body_report::current_analysis(source, analysis)?;
        let input = analysis.resolved_input.as_ref()?;
        let registry = analysis.resolved_registry()?;
        tcl_binding::registry_invocation::InvocationMetadataContext::for_source_input(
            registry,
            input,
            config,
            analysis.resolved_profile(),
        )?;
        Some((registry, input))
    };
    let Some((registry, input)) = current_input() else {
        return (source.to_owned(), Vec::new());
    };

    let (text, applied, _) = optimise_source_multipass_admitting_at(
        source,
        file_path,
        (registry, Some(input)),
        policy.optimiser.profile.max_iterations(),
        |current, candidates| {
            let directives = if current == source {
                Directives::from_analysis(analysis, current)
            } else {
                // A rewrite can move the command a directive covers.
                let afterimage = tcl_irules::analyser()
                    .with_resolved_input(input.clone())
                    .analyse(current, input.analyser_profile().name);
                Directives::from_analysis(&afterimage, current)
            };
            admit_optimisations(candidates, policy, directives)
        },
    );
    (text, applied)
}

struct DocumentMinifyHost;

impl minify::MinifyHost for DocumentMinifyHost {
    fn lexical_profile_context(
        &self,
        profile: &tcl_dialect::DialectProfile,
    ) -> &tcl_registry::model::ContextRegistry {
        tcl_registry::model::static_context_for_profile(profile)
    }

    fn analyse(
        &self,
        source: &str,
        input: &tcl_model::input::ResolvedAnalysisInput,
    ) -> AnalysisResult {
        tcl_irules::analyser()
            .with_resolved_input(input.clone())
            .analyse(source, input.analyser_profile().name)
    }

    fn optimisation_edits(
        &self,
        source: &str,
        registry: tcl_registry::facts::FactView<'_>,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Vec<tcl_lexer::SourceEdit> {
        tcl_optimiser::optimise_with_dialect(source, registry, Some(profile))
            .iter()
            .filter(|optimisation| !optimisation.hint_only)
            .map(|optimisation| tcl_lexer::SourceEdit {
                span: optimisation.span.as_range(),
                text: optimisation.replacement.clone(),
            })
            .collect()
    }

    fn invocation_references_proc(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
        procedure: &tcl_binding::declarations::ProcDef,
    ) -> bool {
        tcl_ide_nav::references::invocation_references_proc(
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
        symbol: &tcl_binding::signature_scan::variable_symbol::SignatureSourceVariableSymbol,
        new_tail: &str,
    ) -> Option<Vec<TextEdit>> {
        tcl_ide_edit::variable_rename::original_variable_rename_edits(
            source,
            analysis,
            symbol,
            new_tail,
            &|text, input| self.analyse(text, input),
        )
        .ok()
    }
}
