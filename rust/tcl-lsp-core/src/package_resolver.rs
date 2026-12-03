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

//! Workspace package resolution with the core loader analysis provider.

pub use tcl_ide_workspace::package_resolver::{
    AutoIndexEntry, OriginalIndexFilenameInvalidLayout, OriginalIndexFilenameNoContribution,
    OriginalIndexFilenameSurvey, OriginalPackageFileCandidate, OriginalPackageFileCandidateKind,
    OriginalPackageInfo, PackageInfo, PackagePrefer, PackageRequirementAdvice,
    PackageRequirementAdviceKey, auto_qualify, package_prefer_at, package_requires_in,
    parse_pkg_index, parse_tcl_index, reachability, render_tcl_index_entry,
    survey_original_index_filename,
};

/// Package resolver using core's loader analysis.
pub type PackageResolver =
    tcl_ide_workspace::package_resolver::PackageResolver<CoreLoaderIndexAnalysis>;

#[doc(hidden)]
#[derive(Debug)]
pub struct CoreLoaderIndexAnalysis;

impl tcl_ide_workspace::package_resolver::LoaderIndexAnalysis for CoreLoaderIndexAnalysis {
    fn analyse_index(
        source: &str,
        input: tcl_model::input::ResolvedAnalysisInput,
        structure_only: bool,
    ) -> tcl_compiler::analyser::AnalysisResult {
        crate::standalone_analysis::analyse_loader_index(source, input, structure_only)
    }
}
