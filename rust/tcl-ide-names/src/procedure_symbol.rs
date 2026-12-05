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

//! Current source declaration queries for tools without an execution position.
//!
//! These queries retain every source declaration. They do not select a live
//! procedure, resolve aliases, or choose among redefinitions by document order.

use tcl_binding::declarations::ProcDef;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::SourceImage;

/// Original procedure metadata from this complete current source and grammar.
/// Equal displayed names and repeated publications remain separate records.
/// `None` means the original inventory is unavailable, not an empty document.
#[must_use]
pub fn declarations<'a>(source: &str, analysis: &'a AnalysisResult) -> Option<Vec<&'a ProcDef>> {
    let config = analysis.body_lexer_config?;
    let image = SourceImage::document(source);
    if !analysis.matches_original_source_image(&image, config) {
        return None;
    }
    let mut declarations = if analysis.allows_lexical_declaration_advice() {
        analysis
            .checked_logical_source_procedure_declarations(&image, config)?
            .into_iter()
            .map(tcl_binding::declarations::LogicalSourceProcedureDeclaration::metadata)
            .collect::<Vec<_>>()
    } else {
        let mut declarations = Vec::new();
        for row in analysis.original_procedure_declarations() {
            if row.name_input().source_image() != &image
                || row.name_input().lexer_config() != config
                || row.name_input().policy() != row.name().policy()
            {
                return None;
            }
            declarations.push(row.metadata());
        }
        declarations
    };
    for row in analysis.original_vendor_procedure_declarations() {
        if !row.name_input().matches_source(&image, config) {
            return None;
        }
        declarations.push(row.metadata());
    }
    declarations.sort_by_key(|proc| (proc.name_span.start(), proc.name_span.end()));
    Some(declarations)
}

/// Source declarations named by an API's literal command-name value at global
/// scope. The request is Unicode document-channel text, not Tcl script syntax;
/// backslash escapes are not evaluated. Each declaration's selected name recipe
/// projects the value. Missing scope never enables a same-tail namespace guess.
///
/// Hosted source inputs have a separate header-only purpose: supported literal
/// declaration spelling is matched exactly, without global qualification. An
/// owned unavailable value withdraws this query's completeness.
///
/// All matching declarations are returned, so the consumer must handle
/// ambiguity explicitly. Matching supplies no publication or dispatch proof.
#[must_use]
pub fn for_literal_name<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    name: &str,
) -> Option<Vec<&'a ProcDef>> {
    declarations(source, analysis)?;
    if analysis.allows_lexical_declaration_advice() {
        let config = analysis.body_lexer_config?;
        let image = SourceImage::document(source);
        let declarations =
            analysis.checked_logical_source_procedure_declarations(&image, config)?;
        let mut matching = Vec::new();
        for declaration in declarations {
            if declaration.matches_literal_global_source_name(name)? {
                matching.push(declaration.metadata());
            }
        }
        return Some(matching);
    }
    if analysis.has_original_vendor_source_names() {
        // Hosted source headers have no global command publication protocol.
        // Match only their literal declaration spelling, without qualification
        // normalisation, tail matching or runtime name-resolution claims.
        let mut matching = Vec::new();
        for row in analysis.original_vendor_procedure_declarations() {
            let units = row.name_input().literal_units(row.purpose())?;
            if units == name.as_bytes() {
                matching.push(row.metadata());
            }
        }
        return Some(matching);
    }
    let mut matching = Vec::new();
    for row in analysis.original_procedure_declarations() {
        let selected = crate::declarations::literal_name_matches_publication(name, row.name())?;
        if selected {
            matching.push(row.metadata());
        }
    }
    Some(matching)
}
