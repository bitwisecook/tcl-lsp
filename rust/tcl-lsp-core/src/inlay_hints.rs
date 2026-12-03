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

//! Compatibility entry points for inlay hints.

use crate::definition::{CallResolution, LspRange, program_forced_import_abstains};
use tcl_compiler::analyser::AnalysisResult;
pub use tcl_ide_assist::inlay_hints::{InlayHint, InlayHintKind};
use tcl_registry::facts::FactView;

/// Compute inlay hints for `range` in `source`.
///
/// `analysis` supplies the retained source/configuration and declaration facts;
/// missing analysis returns an empty vector. The retained registry supplies
/// selected built-in metadata and a checked compilation unit for type hints.
/// The compatibility arguments `dialect` and `registry` are retained for
/// callers. Inlay hints use the analysis's retained profile and registry.
///
/// `type_hints` gates the inferred-variable-type annotations and the
/// format-string specifier labels ([`InlayHintKind::Type`]);
/// `parameter_hints` gates the call-site parameter-name labels
/// ([`InlayHintKind::Parameter`]).  Each family is requested
/// independently so an editor can opt into one without the other.
#[must_use]
pub fn inlay_hints(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    range: LspRange,
    analysis: Option<&AnalysisResult>,
    registry: Option<FactView<'_>>,
    type_hints: bool,
    parameter_hints: bool,
) -> Vec<InlayHint> {
    inlay_hints_in_program(
        source,
        dialect,
        range,
        analysis,
        CallResolution {
            registry,
            program: None,
        },
        type_hints,
        parameter_hints,
    )
}

/// [`inlay_hints`] with the caller's whole-program export view attached — the
/// entry point a host with a workspace index should call.
///
/// The parameter-name hints are labelled from *the proc the call actually
/// reaches*, so a `namespace import -force` whose covering `namespace export`
/// lives in another file changes which parameter names are correct here.
/// Hinting the shadowed local proc's parameters over a
/// call that runs the imported one is a wrong answer, not a missing one.
///
/// The oracle in `resolution` supplies the program's export knowledge.
#[must_use]
pub fn inlay_hints_in_program(
    source: &str,
    _dialect: &'static tcl_dialect::DialectProfile,
    range: LspRange,
    analysis: Option<&AnalysisResult>,
    resolution: CallResolution<'_>,
    type_hints: bool,
    parameter_hints: bool,
) -> Vec<InlayHint> {
    let Some(analysis) = analysis else {
        return Vec::new();
    };
    let unit = if type_hints {
        let Some(registry) = analysis.resolved_registry() else {
            return Vec::new();
        };
        let Some(unit) =
            tcl_ide_model::original_invocation::source_compilation_unit(source, analysis, registry)
        else {
            return Vec::new();
        };
        Some(unit)
    } else {
        None
    };
    tcl_ide_assist::inlay_hints::inlay_hints(
        source,
        range,
        analysis,
        unit.as_ref(),
        parameter_hints,
        |offset| program_forced_import_abstains(analysis, resolution.program, offset),
    )
}

#[cfg(test)]
mod tests;
