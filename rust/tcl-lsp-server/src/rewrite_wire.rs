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

//! Original optimiser report/source association for diagnostic presentation.

use super::{
    AnalysisResult, Arc, DiagnosticPass, HashMap, Uri, core_code_actions, core_policy, core_report,
};

/// The actual report producer's source purpose, never decoded from wire data.
#[derive(Clone)]
pub(super) enum RewriteWireSource {
    Document(Arc<DiagnosticPass>),
    Proposal {
        uri: Uri,
        version: i32,
        original_source: Arc<str>,
        proposal: Arc<str>,
        revision: u64,
        inputs_epoch: u64,
    },
}

impl RewriteWireSource {
    fn association(
        &self,
        doc: &core_report::DocumentSource<'_>,
        analysis: &AnalysisResult,
    ) -> Option<serde_json::Value> {
        if tcl_lexer::normalise_lone_cr(doc.text).as_ref() != doc.analysis_text {
            return None;
        }
        match self {
            Self::Document(pass) => pass.rewrite_source_association(doc.text, analysis),
            Self::Proposal {
                uri,
                version,
                original_source,
                proposal,
                revision,
                inputs_epoch,
            } => {
                if proposal.as_ref() != doc.text
                    || tcl_compiler::command_binding::body_report::current_analysis(
                        doc.analysis_text,
                        analysis,
                    )
                    .is_none()
                {
                    return None;
                }
                Some(serde_json::json!({
                    "schema": 1,
                    "purpose": "proposed-source-optimiser-rewrite",
                    "uri": uri,
                    "version": version,
                    "originalSource": original_source.as_ref(),
                    "source": doc.text,
                    "analysisSource": doc.analysis_text,
                    "revision": revision.to_string(),
                    "inputsEpoch": inputs_epoch.to_string(),
                    "dialectId": analysis.resolved_input.as_ref()?.unit_profile().name,
                }))
            }
        }
    }
}

/// Serialize only a complete independently issued worker group for this source.
/// The JSON is presentation data. Existing action/transform owners remain the
/// only consumers that can grant an edit after their own currentness checks.
pub(super) fn original_rewrite_payloads(
    doc: &core_report::DocumentSource<'_>,
    report: &core_policy::Report,
    analysis: Option<&AnalysisResult>,
    source: Option<&RewriteWireSource>,
) -> HashMap<*const core_policy::Finding, serde_json::Value> {
    let mut payloads = HashMap::new();
    let Some((analysis, source)) = analysis.zip(source) else {
        return payloads;
    };
    let Some(guard) =
        core_code_actions::DiagnosticEditSource::for_analysis(doc.analysis_text, analysis)
    else {
        return payloads;
    };
    let Some(association) = source.association(doc, analysis) else {
        return payloads;
    };
    for rewrite in report.applicable_rewrites() {
        if !guard.matches_optimiser_rewrite_group(&rewrite.members) {
            continue;
        }
        let edits = rewrite
            .members
            .iter()
            .map(|finding| {
                let (replacement, _, _) = finding.rewrite_payload()?;
                Some(serde_json::json!({
                    "replacement": replacement,
                    "startOffset": finding.span.start(),
                    "endOffset": finding.span.end(),
                }))
            })
            .collect::<Option<Vec<_>>>();
        let Some(edits) = edits else { continue };
        let payload = if let Some(group) = rewrite.group {
            serde_json::json!({
                "group": group,
                "edits": edits,
                "sourceAssociation": association,
            })
        } else {
            let [edit] = edits.as_slice() else { continue };
            let mut edit = edit.clone();
            edit["sourceAssociation"] = association.clone();
            edit
        };
        payloads.extend(
            rewrite
                .members
                .iter()
                .map(|finding| (std::ptr::from_ref(*finding), payload.clone())),
        );
    }
    payloads
}
