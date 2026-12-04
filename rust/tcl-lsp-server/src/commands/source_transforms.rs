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

//! Minify, optimise and unminify.

use std::sync::Arc;

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_compiler::optimiser::{
    Optimisation, optimise_source_multipass_admitting_with_analysis_input,
};
use tcl_ide_diagnostics::diagnostic_policy::{Directives, Policy};
use tcl_ide_diagnostics::diagnostic_report::admit_optimisations;
use tcl_ide_format::minify::{self, MinifyOptions, MinifyTier};
use tower_lsp_server::jsonrpc;

use crate::Backend;

use crate::document_transform;

impl Backend {
    /// Handle the `tcl-lsp.minifyDocument` workspace command.
    ///
    /// Arguments (positional, matching the editor extensions):
    /// `[uri-or-source-snapshot, compact: bool, aggressive: bool, isolated: bool]`.
    /// A snapshot `{uri, version, source}` also receives an original result
    /// receipt for post-dialog validation. Legacy URI-only results are unbound.
    /// Returns a JSON object with `source`, `originalLength`,
    /// `minifiedLength`, and — for the compact / aggressive tiers —
    /// `symbolMap` (and `optimisationsApplied` for aggressive).
    pub(in super::super) async fn minify_document_command(
        &self,
        args: &[serde_json::Value],
    ) -> jsonrpc::Result<Option<serde_json::Value>> {
        let Some(request) = document_transform::TransformRequest::parse(args.first()) else {
            return Ok(None);
        };
        let uri = request.uri().clone();
        let Some(doc) = self.read_local_document(&uri).await? else {
            return Ok(None);
        };
        let source_receipt = self.capture_transform_source(&request, &doc).await?;
        let compact = args
            .get(1)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let aggressive = args
            .get(2)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let isolated = args
            .get(3)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        // Keep the same source/configuration/Registry analysis used by the
        // document's other consumers. Presentation dialect labels cannot
        // reconstruct its naming policy or command store.
        let text = doc.text.clone();
        let analysis = self
            .analysis_for(&uri, Arc::clone(&doc.text), doc.dialect.clone())
            .await?;
        let worker = document_transform::TransformWorkerSource::for_document(
            &doc.text,
            &analysis,
            source_receipt.as_deref(),
        );
        let value = crate::rt::spawn_blocking(move || {
            let tier = if aggressive {
                MinifyTier::Aggressive
            } else if compact {
                MinifyTier::Compact
            } else {
                MinifyTier::Default
            };
            let result = minify::minify_with_analysis(
                &text,
                &analysis,
                MinifyOptions {
                    tier,
                    isolated,
                    ..MinifyOptions::default()
                },
                &DocumentMinifyHost,
            );
            let refusals: Vec<_> = result
                .refusals
                .iter()
                .map(|refusal| {
                    serde_json::json!({ "code": refusal.code(), "reason": refusal.reason() })
                })
                .collect();
            let mut value = serde_json::json!({
                "source": result.source,
                "originalLength": result.original_length,
                "minifiedLength": result.minified_length(),
                "refusals": refusals,
            });
            if compact || aggressive {
                value["symbolMap"] = serde_json::json!(result.symbol_map.format());
            }
            if aggressive {
                value["optimisationsApplied"] = serde_json::json!(result.optimisations_applied);
            }
            value
        })
        .await
        .map_err(|err| jsonrpc::Error {
            code: jsonrpc::ErrorCode::InternalError,
            message: format!("minify worker panicked: {err}").into(),
            data: None,
        })?;
        self.finish_document_transform(source_receipt, worker.into_iter().collect(), value)
            .await
    }

    /// Handle the `tcl-lsp.optimiseDocument` workspace command.
    ///
    /// Arguments: `[uri-or-source-snapshot, profile?]`. Snapshot requests retain
    /// an original result receipt; URI-only results remain legacy and unbound.
    /// Runs the optimiser over the document
    /// for the profile in force's passes (multi-pass for `aggressive`,
    /// single-pass otherwise), applies the rewrites the document's policy
    /// shows, and returns `{source, optimisations}` — the optimised text
    /// plus the list of applied optimisation suggestions.
    ///
    /// This command is the batch form of the optimiser code actions, so it
    /// owes the user the policy the published O-code diagnostics apply
    /// (#2119): the `tclLsp.optimiser.enabled` master switch, the profile's
    /// category set with the per-code overrides, the inline suppression
    /// directives, and a group's edits all or none (#2149) — one shared
    /// rewrite loop under the folder's layers.
    ///
    /// The `profile` argument, when it names an `OptimisationProfile` — the
    /// vocabulary `tcl opt --profile` parses — is the profile in force, over
    /// the editor's setting and the project and global files
    /// ([`core_policy::PolicyBuilder::requested_profile`]): `optimiseDocument
    /// uri "full"` asks for the full profile, and answering it with a
    /// configured one (`readability` by default, where constant folding is
    /// opt-in) would refuse what it asked for. An unrecognised or absent name
    /// names none, so the configured profile decides. Either way the switch
    /// and the per-code overrides are the layers', and the pass count is the
    /// profile in force's, as it is for `tcl opt` and the MCP `optimize`
    /// tool.
    pub(in super::super) async fn optimise_document_command(
        &self,
        args: &[serde_json::Value],
    ) -> jsonrpc::Result<Option<serde_json::Value>> {
        use tcl_compiler::optimiser::profiles::OptimisationProfile;

        let Some(request) = document_transform::TransformRequest::parse(args.first()) else {
            return Ok(None);
        };
        let uri = request.uri().clone();
        let Some(doc) = self.read_local_document(&uri).await? else {
            return Ok(None);
        };
        let source_receipt = self.capture_transform_source(&request, &doc).await?;
        let requested = args
            .get(1)
            .and_then(serde_json::Value::as_str)
            .and_then(|name| {
                OptimisationProfile::ALL
                    .into_iter()
                    .find(|profile| profile.name() == name)
            });
        let analysis_text = tcl_lexer::normalise_lone_cr(&doc.text);
        let analysis = self
            .analysis_for(&uri, Arc::from(analysis_text.as_ref()), doc.dialect.clone())
            .await?;
        let layers = self.resolved_policy_layers(&uri).await;
        let text = analysis_text.into_owned();
        let dialect = doc.dialect.clone();
        let worker = document_transform::TransformWorkerSource::for_document(
            &doc.text,
            &analysis,
            source_receipt.as_deref(),
        );
        let value = crate::rt::spawn_blocking(move || {
            // A command the user invoked reads no whole-document gate:
            // `features.diagnostics` turns off the published squiggles, not
            // the rewrite asked for — `tcl opt`'s rule.
            let policy = layers
                .builder()
                .reporting(true)
                .requested_profile(requested)
                .dialect(
                    tcl_registry::model::ingress::profile_for_dialect(&dialect),
                    tcl_ide_sslictcl::FINDING_SOURCES,
                )
                .build();
            let (source, opts) = optimise_document_source(&text, &analysis, &policy);
            let line_index = tcl_lexer::LineIndex::new_lsp(&text);
            let items: Vec<serde_json::Value> = opts
                .iter()
                .map(|o| {
                    let start = line_index.position_at_utf16(o.span.start(), &text);
                    let end = line_index.position_at_utf16(o.span.end(), &text);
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
                "source": source,
                "optimisations": items,
            })
        })
        .await
        .map_err(|err| jsonrpc::Error {
            code: jsonrpc::ErrorCode::InternalError,
            message: format!("optimise worker panicked: {err}").into(),
            data: None,
        })?;
        self.finish_document_transform(source_receipt, worker.into_iter().collect(), value)
            .await
    }

    /// Handle the `tcl-lsp.unminifyError` workspace command.
    ///
    /// Arguments: `[errorMessage, symbolMapText, minifiedSource?,
    /// originalSource?]`.  Translates compacted names in the error
    /// message back to originals via the symbol map and returns
    /// `{originalError, translatedError, changed}`.  Source-
    /// correlated line remapping (the `minified` / `original`
    /// arguments) is not implemented.
    pub(in super::super) fn unminify_error_command(
        args: &[serde_json::Value],
    ) -> Option<serde_json::Value> {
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
}

fn optimise_document_source(
    source: &str,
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

    let (text, applied, _) = optimise_source_multipass_admitting_with_analysis_input(
        source,
        registry,
        Some(input),
        policy.optimiser.profile.max_iterations(),
        |current, candidates| {
            let directives = if current == source {
                Directives::from_analysis(analysis, current)
            } else {
                // A rewrite can move the command a directive covers.
                let afterimage = Analyser::new()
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
        Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, input.analyser_profile().name)
    }

    fn optimisation_edits(
        &self,
        source: &str,
        registry: tcl_registry::facts::FactView<'_>,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Vec<tcl_lexer::SourceEdit> {
        tcl_compiler::optimiser::optimise_with_dialect(source, registry, Some(profile))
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
    ) -> Option<Vec<tcl_ide_model::positions::TextEdit>> {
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
