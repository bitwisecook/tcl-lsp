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

//! Readonly source reporting with the host's complete member census.

use super::OriginalDeclarationIdentity;
use crate::original_member_rename::original_member_occurrence_census;
use tcl_compiler::analyser::AnalysisResult;

pub use tcl_ide_nav::references::{
    ReadonlyReferenceCoverage, ReadonlyReferenceReport, reference_spans,
};

/// Add conditional source occurrences and report their coverage.
#[must_use]
pub fn readonly_reference_report(
    identity: &OriginalDeclarationIdentity,
    source: &str,
    analysis: &AnalysisResult,
    follow_links: bool,
) -> Option<ReadonlyReferenceReport> {
    tcl_ide_nav::references::readonly_reference_report(
        identity,
        source,
        analysis,
        follow_links,
        Some(original_member_occurrence_census),
    )
}
