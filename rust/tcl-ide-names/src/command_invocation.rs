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

//! The command head at the cursor: indirection, ensemble subcommands, recorded invocations and autoload requests.

//! Source positions of recorded command-name references.

use tcl_binding::signature_scan::types::SignatureCommandInvocation;
use tcl_diagnostics::analyser::AnalysisResult;

/// A positioned name reference, including names consumed by another command.
/// Its lookup point is retained independently of the editable name span.
#[must_use]
pub fn invocation_reference_at(
    analysis: &AnalysisResult,
    cursor_off: u32,
) -> Option<&SignatureCommandInvocation> {
    analysis
        .command_invocations
        .iter()
        .filter(|inv| inv.range.start() <= cursor_off && cursor_off < inv.range.end())
        .min_by_key(|inv| inv.range.end() - inv.range.start())
}
