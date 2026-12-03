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

//! Readonly current-source command selection over the shared body geometry.

use tcl_compiler::analyser::AnalysisResult;
use tcl_source::segment::SegmentedCommand;

/// Select the innermost command in the authentic original source structure.
/// Body and lambda extents come from the shared source-role owner. This
/// geometry supplies no execution, frame, store, motion or edit permission.
#[must_use]
pub fn find_original_command_at(
    source: &str,
    cursor: u32,
    analysis: &AnalysisResult,
) -> Option<SegmentedCommand> {
    let walk = super::FrameWalk::new(source, analysis)?;
    let config = analysis.body_lexer_config?;
    let structure =
        crate::source_structure::SourceStructure::capture(source, Some(analysis), config)?;
    let mut selected: Option<SegmentedCommand> = None;
    let mut selected_width = u32::MAX;
    for command in structure.into_commands() {
        if cursor < command.span.start() {
            continue;
        }
        let (start, end) = walk.command_span_offsets(source, &command)?;
        if cursor < start || cursor > end {
            continue;
        }
        let width = end.checked_sub(start)?;
        if selected.is_none() || width < selected_width {
            selected = Some(command);
            selected_width = width;
        } else if width == selected_width
            && selected.as_ref().is_some_and(|previous| {
                previous.span != command.span || previous.all_tokens != command.all_tokens
            })
        {
            return None;
        }
    }
    selected
}
