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

//! Variable declaration and cross-document coordinate adapters.

use tcl_compiler::analyser::AnalysisResult;

use crate::original_context::CurrentSourcePosition;

pub(crate) use tcl_ide_names::variable_queries::{
    ParamListPosition, SourceScopeBodySpans, global_vars_needing_qualification,
    lookup_var_in_scope_chain, lookup_var_read_at, offset_is_in_parameter_list,
    parameter_list_position_at, scope_body_spans_at, source_frame_extent,
    substituting_var_at_position, var_def_at_declaration_offset, visible_variable_names,
};
pub use tcl_ide_names::variable_queries::{
    original_variable_cursor_retained, original_variable_occurrence_at,
};

/// Current original source occurrences related to the actual declaration.
/// Conditional aliases remain readonly source candidates, with no successful
/// link, physical cell or editable-reference-set claim. Missing provenance is
/// definitive; reporting names and shared declaration spans are not identities.
#[must_use]
pub(crate) fn linked_var_reference_spans(
    source: &str,
    analysis: &AnalysisResult,
    var_def: &tcl_model::scope::VarDef,
    cursor: u32,
) -> Option<Vec<tcl_lexer::Span>> {
    let declaration =
        tcl_ide_names::variable_symbol::declaration_at_cursor(source, analysis, var_def, cursor)?;
    Some(
        tcl_ide_names::variable_symbol::alias_template_reference_spans(
            source,
            analysis,
            declaration.symbol(),
            true,
        )
        .into_iter()
        .filter(|span| *span != declaration.declaration_span())
        .collect(),
    )
}

/// Logical namespace-variable coordinate for the cross-document tier.
/// Relative qualified occurrences require the same checked source namespace
/// as the in-document lookup; unknown callers supply no namespace.
/// Bare declarations use their independently retained declaration table.
#[must_use]
pub fn qualified_variable_cell_at(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> Option<String> {
    if !analysis.allows_lexical_declaration_advice()
        || !std::ptr::eq(analysis.resolved_profile()?, dialect)
    {
        return None;
    }
    let cursor_off = CurrentSourcePosition::capture(source, analysis, line, character)?.offset();
    let scope = analysis.logical_variable_scope_advice(
        &tcl_lexer::SourceImage::document(source),
        analysis.body_lexer_config?,
        cursor_off,
    )?;
    if let Some(name) = substituting_var_at_position(source, analysis, line, character, cursor_off)
    {
        let base = name.as_str();
        if !tcl_syntax::naming::is_qualified(base.as_bytes()) {
            return None;
        }
        return scope.namespace_variable_coordinate(base);
    }
    var_def_at_declaration_offset(&analysis.global_scope, cursor_off)
        .and_then(|variable| {
            tcl_ide_names::variable_symbol::declaration_at_cursor(
                source, analysis, variable, cursor_off,
            )
        })
        .and_then(|declaration| declaration.symbol().checked_c_namespace_key())
        .or_else(|| logical_variable_write_coordinate(source, analysis, cursor_off, &scope))
}

fn logical_variable_write_coordinate(
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
    scope: &tcl_compiler::analyser::scope::LogicalVariableScopeAdvice<'_>,
) -> Option<String> {
    let context = analysis.resolved_input.as_ref()?.context_registry();
    let mut coordinate = None;
    for advice in &analysis.original_variable_write_advice {
        let span = advice.span();
        if !(span.start() <= cursor
            && cursor < span.end()
            && advice.matches_context(&context)
            && crate::original_name_edit::original_input_matches_source(
                source,
                analysis,
                advice.original_name_input(),
                span,
            ))
        {
            continue;
        }
        let input = advice.original_name_input();
        let protocol = input.policy().recipe();
        let selected = match advice.receiver_form().input_form(protocol, input.bytes())? {
            tcl_syntax::naming::NativeVariableInputForm::Combined(bytes) => {
                protocol.combined_variable_input(bytes)
            }
            tcl_syntax::naming::NativeVariableInputForm::Separate { root, element } => {
                protocol.separate_variable_input(root, element)
            }
        };
        let written = std::str::from_utf8(selected.root().selected()).ok()?;
        let current = scope.namespace_variable_coordinate(written)?;
        if coordinate
            .as_ref()
            .is_some_and(|previous| previous != &current)
        {
            return None;
        }
        coordinate = Some(current);
    }
    coordinate
}
