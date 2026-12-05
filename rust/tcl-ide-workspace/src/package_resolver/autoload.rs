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

//! Package-resolver adapter for original autoload requests.

use super::{LoaderIndexAnalysis, PackageResolver};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_names::call_resolution::{OriginalAutoloadHead, original_autoload_head_at};

/// Original C loader advice at one complete current command head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalAutoloadRequest(OriginalAutoloadHead);

impl OriginalAutoloadRequest {
    /// Byte offset of the original invocation head.
    #[must_use]
    pub fn head_offset(&self) -> u32 {
        self.0.head_offset()
    }

    /// Files selected by genuine `auto_index` entries and the retained caller scope.
    #[must_use]
    pub fn files<Host: LoaderIndexAnalysis>(
        &self,
        resolver: &PackageResolver<Host>,
    ) -> Vec<std::path::PathBuf> {
        let (name, invocation) = self.0.command_input();
        resolver.resolve_original_auto_command(name, invocation)
    }

    /// Select readonly source candidates from the implementations of the
    /// caller's required packages. The authentic positioned lookup supplies
    /// name policy and search order, independently of loading or dispatch.
    #[must_use]
    pub const fn unresolved_source_lookup(
        &self,
    ) -> Option<&tcl_binding::command_binding::OriginalCommandLookup> {
        self.0.unresolved_source_lookup()
    }
}

/// Select original autoload advice only at the retained complete invocation head.
#[must_use]
pub fn original_autoload_request_at(
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<OriginalAutoloadRequest> {
    original_autoload_head_at(source, analysis, line, character).map(OriginalAutoloadRequest)
}
