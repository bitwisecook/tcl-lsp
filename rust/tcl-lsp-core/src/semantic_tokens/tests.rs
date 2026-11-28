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

use super::object_dispatch::object_handle_name;
use super::*;

mod command_identity;
mod command_tokens;
mod delta;
mod irules_document;
mod legend;
mod object_dispatch;

/// The plain-Tcl release these tests tokenise under. The lenient `tcl`
/// span abstains wherever its releases could differ, so a test of plain
/// Tcl names one. A named helper keeps the 140-odd call sites readable —
/// spelling the resolution out at each one buries the assertion it
/// belongs to.
fn tcl() -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()
}

/// Decode a `SemanticTokens` value directly into
/// `(line, col, len, kind, mods)` tuples.
pub(super) fn decode_semantic(st: &SemanticTokens) -> Vec<(u32, u32, u32, u32, u32)> {
    let mut line = 0u32;
    let mut col = 0u32;
    let mut out = Vec::new();
    for c in st.data.chunks(5) {
        let (dl, dc, len, kind, mods) = (c[0], c[1], c[2], c[3], c[4]);
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.push((line, col, len, kind, mods));
    }
    out
}

// range variant
