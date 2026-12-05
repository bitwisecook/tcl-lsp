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

//! Host wiring for document analysis.

use std::sync::Arc;

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lsp_documents::fresh_analysis;
use tcl_lsp_documents::path_admission::DocumentPathAdmission;
use tower_lsp_server::ls_types::Uri;

use super::super::Backend;
use super::super::documents::DocumentSourceResult;
use crate::{FreshAnalysisDriver, FreshAnalysisSeed};

impl Backend {
    pub(in super::super) async fn analysis_for(
        &self,
        uri: &Uri,
        text: Arc<str>,
        dialect: String,
    ) -> DocumentSourceResult<Arc<AnalysisResult>> {
        fresh_analysis::analysis_for(
            &self.session,
            &self.source_path_admissions,
            &self.diag_inputs_epoch,
            self.analysis_cooperation.as_ref(),
            uri,
            text,
            dialect,
        )
        .await
        .map_err(Into::into)
    }

    pub(in super::super) async fn fresh_analysis_for(
        &self,
        uri: &Uri,
        text: Arc<str>,
        dialect: String,
    ) -> DocumentSourceResult<Arc<AnalysisResult>> {
        Ok(self.fresh_analysis_seed(uri, text, dialect).await?.analysis)
    }

    pub(in super::super) async fn fresh_analysis_seed(
        &self,
        uri: &Uri,
        text: Arc<str>,
        dialect: String,
    ) -> DocumentSourceResult<FreshAnalysisSeed> {
        fresh_analysis::fresh_analysis_seed(
            &self.session,
            &self.source_path_admissions,
            &self.diag_inputs_epoch,
            self.analysis_cooperation.as_ref(),
            uri,
            text,
            dialect,
        )
        .await
        .map_err(Into::into)
    }

    pub(in super::super) async fn fresh_analysis_driver(
        &self,
        path_admission: Arc<DocumentPathAdmission>,
    ) -> Box<FreshAnalysisDriver> {
        fresh_analysis::fresh_analysis_driver(
            &self.session,
            &self.diag_inputs_epoch,
            path_admission,
        )
        .await
    }

    pub(in super::super) async fn fresh_index_generation_is_current(
        &self,
        seed: &FreshAnalysisSeed,
    ) -> bool {
        fresh_analysis::fresh_seed_inputs_are_current(&self.session, &self.diag_inputs_epoch, seed)
            .await
    }
}
