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

//! `textDocument/typeDefinition` — jump to the class that *types* the
//! symbol at the cursor.
//!
//! Two receiver shapes:
//!
//! - **Variable receiver** (`$obj`) — an actual retained object read identifies
//!   its original class allocation. Nominal type candidates cannot supply a
//!   local declaration; foreign source requires its own navigation target.
//! - **Method receiver** — an original member declaration or authentic
//!   lexical self selector identifies the method's owning class.
//!
//! Returns an empty vector when no class types the symbol.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::LineIndex;

use tcl_ide_model::positions::{LspRange, byte_offset_at, span_to_range};

/// Compute "go-to-type-definition" locations for the symbol at the
/// cursor.
#[must_use]
pub fn type_definition(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Vec<LspRange> {
    let Some(current) =
        tcl_ide_model::original_context::CurrentSourceContext::capture(source, analysis)
    else {
        return Vec::new();
    };
    let line_index = LineIndex::new(source);
    let cursor = byte_offset_at(&line_index, source, line, character);
    if !analysis.allows_lexical_declaration_advice() {
        let config = current.config();
        let image = tcl_lexer::SourceImage::document(source);
        if analysis
            .original_variable_root_in_source(&image, config, cursor)
            .is_some()
        {
            return tcl_ide_names::receiver_identity::class_at_read(analysis, source, cursor)
                .map_or_default(|class| vec![span_to_range(source, &line_index, class.name_span)]);
        }
        return match tcl_ide_names::method_symbol::local_candidate(
            source, analysis, line, character,
        ) {
            std::ops::ControlFlow::Break(Some(method)) => method
                .declaring_class_in(source, analysis)
                .map_or_default(|class| {
                    vec![span_to_range(
                        source,
                        &line_index,
                        class.name_input().span(),
                    )]
                }),
            std::ops::ControlFlow::Break(None) | std::ops::ControlFlow::Continue(()) => {
                declared_member_type(source, &line_index, analysis, cursor)
            }
        };
    }

    // The actual object read retains its original class allocation. A
    // singleton candidate type cannot supply a type-navigation declaration.
    if tcl_ide_names::variable_queries::substituting_var_at_position(
        source, analysis, line, character, cursor,
    )
    .is_some()
    {
        let cursor = byte_offset_at(&line_index, source, line, character);
        return tcl_ide_names::receiver_identity::class_at_read(analysis, source, cursor)
            .map_or_default(|class| vec![span_to_range(source, &line_index, class.name_span)]);
    }

    analysis
        .logical_source_member_type_at(
            &tcl_lexer::SourceImage::document(source),
            current.config(),
            cursor,
        )
        .map_or_else(
            || declared_member_type(source, &line_index, analysis, cursor),
            |class| vec![span_to_range(source, &line_index, class.name_span)],
        )
}

/// Display answer for a self-dispatch in a method body the analysis did not
/// enter: the declared class that provides the written member.
fn declared_member_type(
    source: &str,
    line_index: &LineIndex,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Vec<LspRange> {
    tcl_ide_names::object_dispatch::declared_self_dispatch_at(source, analysis, cursor)
        .filter(|(_, _, method)| {
            // The declaration record must still describe this source.
            method.name_span.end() <= method.body_span.start()
                && source.get(method.name_span.as_range()).is_some()
        })
        .map_or_default(|(_, provider, _)| {
            vec![span_to_range(source, line_index, provider.name_span)]
        })
}
