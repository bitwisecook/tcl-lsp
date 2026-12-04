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

//! Compatibility entry points for source declaration reference lenses.

use tcl_compiler::analyser::AnalysisResult;
use tcl_dialect::DialectProfile;

use crate::original_member_rename::original_member_occurrence_census;
use crate::workspace_index::WorkspaceIndex;

pub use tcl_ide_nav::code_lens::{
    CodeLens, LogicalLensIdentity, LogicalLensReferenceAdvice, LogicalSourceLens,
    lens_qname_exists, logical_lens_reference_advice, logical_source_lenses,
    readonly_reference_count_title, reference_count_title,
};

/// Compute lenses with the legacy host's complete member occurrence census.
#[must_use]
pub fn code_lenses(
    source: &str,
    _dialect: &'static DialectProfile,
    analysis: Option<&AnalysisResult>,
    workspace: Option<&WorkspaceIndex>,
    current_uri: &str,
) -> Vec<CodeLens> {
    tcl_ide_nav::code_lens::code_lenses(
        source,
        analysis,
        workspace,
        current_uri,
        Some(original_member_occurrence_census),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_lenses_when_analysis_is_none() {
        assert_eq!(
            code_lenses(
                "proc foo {} {}\n",
                tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
                None,
                None,
                ""
            ),
            [] as [CodeLens; 0]
        );
    }
}
