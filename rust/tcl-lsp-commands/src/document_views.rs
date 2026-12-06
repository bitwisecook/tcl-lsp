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

use std::sync::Arc;

use serde_json::{Map, Value, json};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_dialect::DialectProfile;
use tcl_ide_views::tk_preview::{TkUiModel, analyse_tk_ui_with_analysis};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::CommandRegistry;

/// The requested version and raw source fingerprint for Tk preview.
pub struct TkPreviewOptions {
    /// The requested editor version, when the editor can supply one.
    pub version: Option<i32>,
    /// The case-normalised hexadecimal digest, when supplied by the editor.
    pub sha256: Option<String>,
}

impl TkPreviewOptions {
    /// Validate the snapshot options after the request's document URI is parsed.
    pub fn parse(request: &Map<String, Value>) -> Result<Self, &'static str> {
        let version = request
            .get("version")
            .map(|value| {
                value
                    .as_i64()
                    .and_then(|value| i32::try_from(value).ok())
                    .ok_or("Tk preview version must be a 32-bit integer")
            })
            .transpose()?;
        let sha256 = request
            .get("document_sha256")
            .map(|value| {
                let hash = value
                    .as_str()
                    .ok_or("Tk preview document_sha256 must be a string")?;
                if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return Err("Tk preview document_sha256 must be a SHA-256 hex digest");
                }
                Ok(hash.to_ascii_lowercase())
            })
            .transpose()?;
        Ok(Self { version, sha256 })
    }
}

/// Source and optional dialect accepted by both compiler explorer commands.
pub struct ExplorerSource<'a> {
    /// The source bytes supplied by the caller.
    pub source: &'a str,
    /// An explicit dialect, or `None` to use the session fallback.
    pub dialect: Option<&'a str>,
}

impl<'a> ExplorerSource<'a> {
    /// Read the shared positional arguments. Blank source cannot be compiled.
    #[must_use]
    pub fn parse(arguments: &'a [Value]) -> Option<Self> {
        let source = arguments.first().and_then(Value::as_str)?;
        if source.trim().is_empty() {
            return None;
        }
        Some(Self {
            source,
            dialect: arguments.get(1).and_then(Value::as_str),
        })
    }
}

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

/// The source context selected by the language-server session.
pub enum ExplorerContext {
    /// Retained analysis inputs for an open document.
    Document(Arc<ResolvedAnalysisInput>),
    /// Session registry for a standalone source request.
    Standalone(Arc<CommandRegistry>),
}

/// Serialise the compiler pipeline using the source context chosen by the host.
#[must_use]
pub fn compiler_explorer(source: &str, dialect: &str, context: &ExplorerContext) -> Value {
    let inputs = match context {
        ExplorerContext::Document(input) => {
            tcl_explorer::ExplorerInputs::for_document(dialect, input)
        }
        ExplorerContext::Standalone(registry) => {
            let profile = tcl_registry::model::resolve_environment(dialect).unit_profile();
            tcl_explorer::ExplorerInputs::new(dialect, registry.facts(), profile)
        }
    };
    let result = tcl_explorer::run_pipeline(source, &inputs);
    tcl_explorer::serialise_result(&result)
}

/// Render a compiler projection together with the source span of each line.
#[must_use]
pub fn compiler_explorer_view(
    source: &str,
    dialect: &str,
    context: &ExplorerContext,
    view: &str,
) -> Value {
    let data = compiler_explorer(source, dialect, context);
    let rendered = tcl_explorer::render::render_view_mapped(view, &data, false);
    json!({
        "view": view,
        "text": rendered.text,
        "lines": rendered.lines,
    })
}
