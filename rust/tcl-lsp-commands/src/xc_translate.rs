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

//! F5 Distributed Cloud translation of standalone and analysed iRules.

use f5_xc::{DEFAULT_LB_NAME, DEFAULT_NAMESPACE, OutputFormat, XCTranslationResult};
use serde_json::Value;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_diagnostics::diagnostic_policy::Finding;
use tcl_registry::facts::FactView;

/// Translate standalone source with the selected iRules command facts.
#[must_use]
pub fn translate_source(
    source: &str,
    registry: FactView<'_>,
    output_format: Option<&str>,
) -> Value {
    let result = f5_xc::translate_irule_with_registry(source, registry);
    render(&result, output_format)
}

/// Translate source using the document's retained analysis and its compilation unit.
#[must_use]
pub fn translate_document(
    source: &str,
    unit: &CompilationUnit,
    analysis: &AnalysisResult,
    output_format: Option<&str>,
) -> Option<Value> {
    let result = f5_xc::translate_irule_for_document(source, unit, analysis)?;
    Some(render(&result, output_format))
}

/// Produce XC translatability findings for the document's retained analysis.
#[must_use]
pub fn document_findings(
    source: &str,
    unit: &CompilationUnit,
    analysis: &AnalysisResult,
) -> Vec<Finding> {
    f5_xc::get_xc_diagnostics_for_document(source, unit, analysis)
        .unwrap_or_default()
        .into_iter()
        .map(Finding::from)
        .collect()
}

fn render(result: &XCTranslationResult, output_format: Option<&str>) -> Value {
    f5_xc::translation_payload(
        result,
        DEFAULT_NAMESPACE,
        DEFAULT_LB_NAME,
        OutputFormat::from_arg(output_format),
    )
}
