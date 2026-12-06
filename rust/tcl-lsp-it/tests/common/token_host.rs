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

use tcl_dialect::DialectProfile;
use tcl_ide_model::positions::LspRange;
use tcl_ide_tokens::SemanticTokens;
use tcl_ide_tokens::semantic_tokens::standalone_token_analysis;
use tcl_ide_tokens::semantic_tokens::{TokenAnalysis, TokenHighlighter};
use tcl_registry::facts::FactView;

pub fn full(
    source: &str,
    dialect: &'static DialectProfile,
    registry: FactView<'_>,
) -> SemanticTokens {
    let analysis = standalone_token_analysis(source, dialect, registry);
    TokenHighlighter::default().full(source, None, TokenAnalysis::Standalone(&analysis))
}

pub fn range(
    source: &str,
    dialect: &'static DialectProfile,
    range: LspRange,
    registry: FactView<'_>,
) -> SemanticTokens {
    let analysis = standalone_token_analysis(source, dialect, registry);
    TokenHighlighter::default().range(source, range, None, TokenAnalysis::Standalone(&analysis))
}
