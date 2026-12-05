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

//! Navigation computation over captured Tcl source and analysis.

// Blocking providers retain the compiler's nested source-evidence graph.
#![recursion_limit = "256"]
#![forbid(unsafe_code)]

pub mod code_actions;
pub mod document_features;
pub mod document_ranges;
pub mod logical_calls;
pub mod responses;
pub mod semantic_tokens;
pub mod source_views;
pub mod workspace_calls;

use std::ops::ControlFlow;

use ls_types::Position;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_dialect::DialectProfile;
use tcl_ide_assist::hover::{self as core_hover, Hover};
use tcl_ide_names::call_resolution::CallResolution;
use tcl_lexer::LineIndex;
use tcl_lsp_session::factory_sources::FactoryHoverAnalysis;
use tcl_lsp_session::positions::line_col_to_byte_offset_indexed;

/// Compute the local hover and decide whether a miss can continue to workspace lookup.
/// A resolved member route that supplied no hover still allows the local provider
/// to answer, but a local miss then ends the request.
pub fn hover_in_document(
    source: &str,
    pos: Position,
    analysis: &AnalysisResult,
    profile: &'static DialectProfile,
    resolution: CallResolution<'_>,
    member_route_declined: bool,
) -> ControlFlow<Option<Hover>> {
    match core_hover::hover_in_program(
        source,
        pos.line,
        pos.character,
        analysis,
        resolution.registry,
        profile,
        resolution.program,
    ) {
        Some(hover) => ControlFlow::Break(Some(hover)),
        None if member_route_declined => ControlFlow::Break(None),
        None => ControlFlow::Continue(()),
    }
}

/// Render conditional hover from the admitted caller and its project headers.
#[must_use]
pub fn conditional_factory_hover(analysis: &FactoryHoverAnalysis, pos: Position) -> Option<Hover> {
    core_hover::conditional_foreign_factory_hover(
        &analysis.source,
        pos.line,
        pos.character,
        &analysis.analysis,
        analysis.caller_document,
        &analysis.headers,
    )
}

/// Gate workspace command lookup on a current, complete original command
/// head and an exact LSP cursor. Source geometry grants no binding or dispatch.
#[must_use]
pub fn position_is_command_head(
    source: &str,
    pos: Position,
    analysis: &AnalysisResult,
    index: &LineIndex,
) -> bool {
    let Some((image, config)) =
        tcl_binding::command_binding::body_report::current_analysis(source, analysis)
    else {
        return false;
    };
    let current_index = LineIndex::new_lsp(source);
    if index.line_count() != current_index.line_count()
        || (0..current_index.line_count()).any(|line| {
            let line = u32::try_from(line).expect("source line count fits u32");
            index.line_start(line) != current_index.line_start(line)
        })
    {
        return false;
    }
    let Some(offset) = line_col_to_byte_offset_indexed(index, source, pos.line, pos.character)
    else {
        return false;
    };
    let offset = u32::try_from(offset).expect("source offset fits u32");
    let actual_position = index.position_at_utf16(offset, source);
    if actual_position.line != pos.line || actual_position.character.get() != pos.character {
        return false;
    }
    let Some(commands) =
        tcl_ide_model::source_structure::SourceSyntaxStructure::capture_commands(source, analysis)
    else {
        return false;
    };
    let map = tcl_lexer::SourceMap::from_image(&image);
    commands.iter().any(|command| {
        let extent = command.execution_span(source);
        if command.is_partial
            || !command.word_views_aligned()
            || offset < extent.start()
            || extent.end() <= offset
        {
            return false;
        }
        let Some(first) = command.argv.first() else {
            return false;
        };
        let tokens =
            tcl_binding::command_binding::ir::CommandTokens::from_segmented(&map, config, command);
        let Some(words) = tcl_binding::registry_invocation::original_native_compiler_words(
            &image,
            tokens.words(),
            first.span.start(),
            tokens.native_lexer_config(config),
        ) else {
            return false;
        };
        let Some(head) = words.first() else {
            return false;
        };
        let span = head.span();
        !head.group().expand
            && span.start() <= offset
            && offset < span.end()
            && analysis.command_invocations.iter().any(|invocation| {
                invocation.lookup.is_execution_site()
                    && span.start() <= invocation.range.start()
                    && invocation.range.start() < invocation.range.end()
                    && invocation.range.end() <= span.end()
            })
    })
}
