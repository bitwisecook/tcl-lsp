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

use super::*;
use crate::analyser::types::Diagnostic;
use tcl_core_types::DiagCode;
use tcl_lexer::Span;

mod dataflow;
mod original_source_subjects;
mod pipeline;
mod usage;
mod validity;

fn diag(code: DiagCode, span: Span, msg: &str) -> Diagnostic {
    crate::analyser::types::Diagnostic::new(code, span, msg.to_string(), Severity::Warning)
}
