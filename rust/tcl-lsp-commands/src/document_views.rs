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

//! Read-only projections of supplied Tcl source and retained analysis.

use serde_json::{Value, json};
use tcl_compiler::analyser::AnalysisResult;
use tcl_dialect::DialectProfile;
use tcl_ide_views::tk_preview::{TkUiModel, analyse_tk_ui_with_analysis};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;

/// Project Tk widget facts and stamp them with the snapshot the editor requested.
#[must_use]
pub fn tk_preview(
    source: &str,
    analysis: &AnalysisResult,
    uri: String,
    version: Option<i32>,
    sha256: String,
) -> TkUiModel {
    let mut model = analyse_tk_ui_with_analysis(source, analysis);
    model.document_uri = Some(uri);
    model.document_version = version;
    model.document_sha256 = Some(sha256);
    model
}

/// Project an iRule's events and procedures using the selected iRules registry.
#[must_use]
pub fn irule_diagram(
    source: &str,
    registry: &CommandRegistry,
    profile: &'static DialectProfile,
) -> Value {
    tcl_diagram::diagram_data_for_dialect(source, registry, profile)
}

/// Serialise the compiler pipeline, using the exact analysis input when the
/// source belongs to an open document.
#[must_use]
pub fn compiler_explorer(
    source: &str,
    dialect: &str,
    input: Option<&ResolvedAnalysisInput>,
) -> Value {
    let result = match input {
        Some(input) => tcl_explorer::run_pipeline_with_analysis_input(source, dialect, input),
        None => tcl_explorer::run_pipeline(source, dialect),
    };
    tcl_explorer::serialise_result(&result)
}

/// Render a compiler projection together with the source span of each line.
#[must_use]
pub fn compiler_explorer_view(
    source: &str,
    dialect: &str,
    input: Option<&ResolvedAnalysisInput>,
    view: &str,
) -> Value {
    let data = compiler_explorer(source, dialect, input);
    let rendered = tcl_explorer::render::render_view_mapped(view, &data, false);
    json!({
        "view": view,
        "text": rendered.text,
        "lines": rendered.lines,
    })
}
