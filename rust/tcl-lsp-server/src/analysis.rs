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

//! Analyses of one document: query-database reads, fresh analysers and the registry they run under.

use super::documents::DocumentPathAdmission;
use std::sync::Arc;
use tcl_compiler::analyser::AnalysisResult;

mod analysers;
mod fresh;
mod queries;

pub(super) use fresh::FreshAnalysisDriver;

#[derive(Clone)]
pub(super) struct FreshAnalysisSeed {
    pub(super) path_admission: Arc<DocumentPathAdmission>,
    pub(super) analysis: Arc<AnalysisResult>,
    pub(super) analyser_inputs_epoch: u64,
    pub(super) class_factory_generation: u64,
}
