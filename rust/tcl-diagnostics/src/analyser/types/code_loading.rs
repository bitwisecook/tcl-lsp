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

//! The library files a script loads.

use tcl_core_types::Span;

/// A `load FILE ?PREFIX?` the analyser saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadTarget {
    /// The file word as reconstructed by the segmenter.
    pub raw_path: String,
    /// Source span of the file word.
    pub range: Span,
    /// `true` when the file word is a plain literal (no `$` or `[`).
    pub is_literal: bool,
    /// The initialisation prefix word, when one is written.
    pub prefix: Option<String>,
}
