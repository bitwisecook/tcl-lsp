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

//! Go-to-definition for an instance-method call.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::original_context::CurrentSourcePosition;
use tcl_ide_model::positions::{LspRange, span_to_range};
use tcl_ide_names::object_dispatch::declared_self_dispatch_at;
use tcl_ide_names::receiver_identity::method_at_cursor;
use tcl_lexer::LineIndex;

/// Go-to-definition for an instance-method call site (`$obj method` /
/// `[$obj method]` / `my method`).
///
/// `None` means the cursor isn't on an instance-method call at all — the
/// caller falls through to the remaining checks (proc / class / alias).
/// `Some` is definitive: once the receiver's per-object override or class
/// is resolved, the call reaches exactly what this returns (possibly an
/// empty vector for an unexported/undefined method), never a same-named proc.
#[must_use]
pub fn instance_method_definition(
    analysis: &AnalysisResult,
    source: &str,
    line_index: &LineIndex,
    line: u32,
    character: u32,
) -> Option<Vec<LspRange>> {
    let cursor = CurrentSourcePosition::capture(source, analysis, line, character)?.offset();
    if let Some(selected) = method_at_cursor(analysis, source, cursor) {
        return Some(vec![span_to_range(
            source,
            line_index,
            selected.method().name_span,
        )]);
    }
    if !analysis.allows_lexical_declaration_advice()
        && let Some((_, _, method)) = declared_self_dispatch_at(source, analysis, cursor)
    {
        return Some(vec![span_to_range(source, line_index, method.name_span)]);
    }
    None
}
