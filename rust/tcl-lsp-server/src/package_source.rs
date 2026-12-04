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

//! Explicit, current source-bound package declaration authoring.
use super::{Arc, Backend, core_code_actions, document_transform, jsonrpc};
pub(crate) type PackageResolver =
    tcl_ide_workspace::package_resolver::PackageResolver<LoaderIndexAnalyser>;

#[derive(Debug)]
pub(crate) struct LoaderIndexAnalyser;

impl tcl_ide_workspace::package_resolver::LoaderIndexAnalysis for LoaderIndexAnalyser {
    fn analyse_index(
        source: &str,
        input: tcl_model::input::ResolvedAnalysisInput,
        structure_only: bool,
    ) -> tcl_compiler::analyser::AnalysisResult {
        let profile = input.analyser_profile();
        let analyser = tcl_compiler::analyser::Analyser::new().with_resolved_input(input);
        let mut analyser = if structure_only {
            analyser.structure_only()
        } else {
            analyser
        };
        analyser.analyse(source, profile.name)
    }
}

impl Backend {
    pub(super) async fn insert_package_require_command(
        &self,
        args: &[serde_json::Value],
    ) -> jsonrpc::Result<Option<serde_json::Value>> {
        let Some(request) = document_transform::TransformRequest::parse(args.first()) else {
            return Ok(None);
        };
        let Some(package) = args.get(1).and_then(serde_json::Value::as_str) else {
            return Ok(None);
        };
        let uri = request.uri().clone();
        let Some(doc) = self.read_local_document(&uri).await? else {
            return Ok(None);
        };
        let Some(source) = self.capture_transform_source(&request, &doc).await? else {
            return Ok(None);
        };
        let analysis = self
            .analysis_for(&uri, Arc::clone(&doc.text), doc.dialect.clone())
            .await?;
        let Some(worker) = document_transform::TransformWorkerSource::for_document(
            &doc.text,
            &analysis,
            Some(&source),
        ) else {
            return Ok(None);
        };
        let Some(proposal) =
            core_code_actions::package_require_source(&doc.text, &analysis, package)
        else {
            return Ok(None);
        };
        self.finish_document_transform(Some(source), vec![worker], serde_json::json!({ "source": proposal.source, "alreadyRequired": proposal.already_required })).await
    }
}
