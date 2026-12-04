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

//! Compatibility analysis of documents and Tcl loader indexes.

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_model::input::ResolvedAnalysisInput;

/// Analyse source under the complete supplied input and its optional entry frame.
#[must_use]
pub(crate) fn analyse_with_input(
    source: &str,
    input: ResolvedAnalysisInput,
    structure_only: bool,
) -> AnalysisResult {
    let profile = input.analyser_profile();
    let analyser = Analyser::new().with_resolved_input(input);
    let mut analyser = if structure_only {
        analyser.structure_only()
    } else {
        analyser
    };
    analyser.analyse(source, profile.name)
}
