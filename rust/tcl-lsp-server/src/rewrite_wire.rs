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

use super::{AnalysisResult, Arc, DiagnosticPass, Uri, core_report};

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
    pub(super) fn association(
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
                    || tcl_binding::command_binding::body_report::current_analysis(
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
