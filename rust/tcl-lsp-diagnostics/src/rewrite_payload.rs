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

//! Shape verified optimiser rewrite groups for LSP diagnostic data.

use std::collections::HashMap;

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_diagnostics::{diagnostic_policy as core_policy, diagnostic_report as core_report};
use tcl_ide_edit::code_actions as core_code_actions;

/// Serialize only a complete independently issued worker group for this source.
/// The JSON is presentation data. Existing action/transform owners remain the
/// only consumers that can grant an edit after their own currentness checks.
pub(crate) fn original_rewrite_payloads(
    doc: &core_report::DocumentSource<'_>,
    report: &core_policy::Report,
    analysis: Option<&AnalysisResult>,
    association: impl FnOnce(&AnalysisResult) -> Option<serde_json::Value>,
) -> HashMap<*const core_policy::Finding, serde_json::Value> {
    let mut payloads = HashMap::new();
    let Some(analysis) = analysis else {
        return payloads;
    };
    let Some(guard) =
        core_code_actions::DiagnosticEditSource::for_analysis(doc.analysis_text, analysis)
    else {
        return payloads;
    };
    let Some(association) = association(analysis) else {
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
